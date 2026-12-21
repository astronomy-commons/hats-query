//! The parser and the helpers shared by all parts of the grammar.

use super::tokens::Tokens;
use crate::adql::identifier::is_reserved_keyword;
use crate::adql::options::{AdqlOptions, FunctionPrefix};
use crate::adql::version::AdqlVersion;
use datafusion::sql::sqlparser::ast::{Ident, Query};
use datafusion::sql::sqlparser::keywords::Keyword;
use datafusion::sql::sqlparser::parser::ParserError;
use datafusion::sql::sqlparser::tokenizer::{Location, Token, Word};
use recursive::recursive;

/// Catalog, schema and table.
pub(super) const MAX_TABLE_NAME_PARTS: usize = 3;

/// The maximum total number of tables and operators joining expressions or queries in chains.
///
/// Chains like `a + b + c` or `a JOIN b JOIN c` are not nested in the query, but are nested in its
/// syntax tree and in its plan, so a too long one overflows the stack of the planner, or even of
/// the destructor of the tree. In release builds DataFusion overflows the 2 MiB stack of a Tokio
/// worker at some length between 1,000 and 2,000, the limit is far below that.
pub(super) const MAX_OPERATIONS: usize = 100;

pub(super) type Result<T> = std::result::Result<T, ParserError>;

/// Parses a single ADQL query.
///
/// `recursion_limit` is the maximum nesting of parentheses, including ones of subqueries and
/// functions.
///
/// TOP is returned as LIMIT, which has the same meaning, but is supported by DataFusion.
pub(in crate::adql) fn parse_adql(
    query: &str,
    options: AdqlOptions,
    recursion_limit: usize,
) -> Result<Query> {
    let mut parser = AdqlParser {
        tokens: Tokens::new(query)?,
        version: options.version,
        function_prefixes: options.function_prefixes,
        remaining_depth: recursion_limit,
        remaining_operations: MAX_OPERATIONS,
    };
    let query = parser.parse_query_specification()?;
    parser.expect_end()?;
    Ok(query)
}

/// A syntax error at the given place of the query.
pub(super) fn error_at(message: impl std::fmt::Display, location: Location) -> ParserError {
    // Location is printed with a leading space, or as an empty string if it is not known
    ParserError::ParserError(format!("{message}{location}"))
}

/// The unquoted word, which may be a keyword.
pub(super) fn unquoted_word(token: &Token) -> Option<&str> {
    match token {
        Token::Word(Word {
            value,
            quote_style: None,
            ..
        }) => Some(value),
        _ => None,
    }
}

pub(super) struct AdqlParser {
    pub(super) tokens: Tokens,
    pub(super) version: AdqlVersion,
    /// Prefixes of user defined functions
    pub(super) function_prefixes: &'static [FunctionPrefix],
    /// How many more levels of nesting are allowed
    pub(super) remaining_depth: usize,
    /// How many more tables and operators are allowed, see [`MAX_OPERATIONS`]
    remaining_operations: usize,
}

impl AdqlParser {
    /// Whether the query is written in this or a later version of ADQL.
    pub(super) fn since(&self, version: AdqlVersion) -> bool {
        self.version >= version
    }

    /// Returns an error if `feature`, which starts at the given `location`, requires a later
    /// version of ADQL than the query is written in.
    pub(super) fn require(
        &self,
        version: AdqlVersion,
        feature: &str,
        location: Location,
    ) -> Result<()> {
        if self.since(version) {
            return Ok(());
        }
        let message = format!(
            "{feature} requires {version}, but the query is in {}",
            self.version
        );
        Err(error_at(message, location))
    }

    /// Consumes the next token if it is the given keyword, returns whether it is.
    ///
    /// Returns an error if the keyword requires a later version of ADQL than the query is written
    /// in. Must be used only where nothing else is valid, since it may be not reserved there.
    pub(super) fn consume_keyword_since(
        &mut self,
        version: AdqlVersion,
        keyword: Keyword,
    ) -> Result<bool> {
        let location = self.tokens.location();
        let consumed = self.tokens.consume_keyword(keyword);
        if consumed {
            self.require(version, &keyword.to_string(), location)?;
        }
        Ok(consumed)
    }

    /// Runs `parse` one nesting level deeper, returns an error if it is too deep.
    ///
    /// Each recursion goes through parentheses, which call it, or must call it itself. It also
    /// grows the stack when needed, because the limit alone doesn't prevent a stack overflow in
    /// debug builds.
    #[recursive]
    pub(super) fn nested<T>(&mut self, parse: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.remaining_depth = self
            .remaining_depth
            .checked_sub(1)
            .ok_or(ParserError::RecursionLimitExceeded)?;
        let result = parse(self);
        self.remaining_depth += 1;
        result
    }

    /// `( ... )`
    pub(super) fn parenthesized<T>(
        &mut self,
        parse: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        self.tokens.expect(&Token::LParen)?;
        let result = self.nested(parse)?;
        self.tokens.expect(&Token::RParen)?;
        Ok(result)
    }

    /// Must be called for each link of a chain, see [`MAX_OPERATIONS`].
    pub(super) fn count_operation(&mut self) -> Result<()> {
        self.remaining_operations = self.remaining_operations.checked_sub(1).ok_or_else(|| {
            error_at(
                format!("The query has more than {MAX_OPERATIONS} operators and tables"),
                self.tokens.location(),
            )
        })?;
        Ok(())
    }

    /// One or more items separated by commas.
    pub(super) fn comma_separated<T>(
        &mut self,
        mut parse: impl FnMut(&mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        let mut items = vec![parse(self)?];
        while self.tokens.consume(&Token::Comma) {
            items.push(parse(self)?);
        }
        Ok(items)
    }

    /// `<identifier>`, `expected` describes it in error messages.
    pub(super) fn parse_identifier(&mut self, expected: &str) -> Result<Ident> {
        let next = self.tokens.peek();
        match &next.token {
            Token::Word(word) if self.is_identifier(word) => {
                let identifier = word.clone().into_ident(next.span);
                self.tokens.advance();
                Ok(identifier)
            }
            Token::Word(
                word @ Word {
                    quote_style: None, ..
                },
            ) => Err(error_at(
                format!(
                    "Expected: {expected}, found: {word}, which is a reserved word of {}, \
                     use \"{word}\" if it is a name",
                    self.version
                ),
                next.span.start,
            )),
            _ => self.tokens.unexpected(expected),
        }
    }

    /// Whether the next token is an `<identifier>`.
    pub(super) fn peek_identifier(&self) -> bool {
        matches!(&self.tokens.peek().token, Token::Word(word) if self.is_identifier(word))
    }

    /// Whether the word is an `<identifier>`: delimited or not reserved.
    pub(super) fn is_identifier(&self, word: &Word) -> bool {
        match word.quote_style {
            Some(_) => !word.value.is_empty(),
            None => !is_reserved_keyword(&word.value, self.version),
        }
    }

    /// Whether the next token starts `[ AS ] <identifier>`.
    pub(super) fn peek_alias(&self) -> bool {
        self.tokens.peek_keyword(Keyword::AS) || self.peek_identifier()
    }

    /// `[ AS ] <identifier>`, returns whether AS is given and the identifier.
    pub(super) fn parse_optional_alias(&mut self) -> Result<Option<(bool, Ident)>> {
        if !self.peek_alias() {
            return Ok(None);
        }
        let explicit = self.tokens.consume_keyword(Keyword::AS);
        Ok(Some((explicit, self.parse_identifier("an alias")?)))
    }

    /// Up to `max_parts` identifiers separated by periods.
    pub(super) fn parse_qualified_name(
        &mut self,
        expected: &str,
        max_parts: usize,
    ) -> Result<Vec<Ident>> {
        let location = self.tokens.location();
        let mut parts = vec![self.parse_identifier(expected)?];
        while self.tokens.consume(&Token::Period) {
            parts.push(self.parse_identifier("a name")?);
        }
        if parts.len() > max_parts {
            return Err(error_at(
                format!(
                    "Expected: {expected} of at most {max_parts} parts, found: {} parts",
                    parts.len()
                ),
                location,
            ));
        }
        Ok(parts)
    }

    /// `<unsigned_decimal>`, i.e. digits only.
    pub(super) fn parse_unsigned_decimal(&mut self) -> Result<u64> {
        let number = match &self.tokens.peek().token {
            Token::Number(number, _) if is_unsigned_decimal(number) => number.parse(),
            _ => return self.tokens.unexpected("an unsigned integer"),
        };
        match number {
            // DataFusion has no larger numbers of rows
            Ok(number) if i64::try_from(number).is_ok() => {
                self.tokens.advance();
                Ok(number)
            }
            _ => self
                .tokens
                .unexpected(&format!("an integer up to {}", i64::MAX)),
        }
    }

    /// End of the query, with an optional semicolon.
    pub(super) fn expect_end(&mut self) -> Result<()> {
        // LIMIT is not reserved, so it could be just parsed as an alias
        let previous = self.tokens.previous();
        let next = self.tokens.peek();
        for (token, argument) in [(previous, &next.token), (next, self.tokens.peek_nth(1))] {
            if unquoted_word(&token.token).is_some_and(|word| word.eq_ignore_ascii_case("LIMIT"))
                && matches!(argument, Token::Number(..))
            {
                return Err(error_at(
                    "ADQL has no LIMIT, use SELECT TOP n ... instead",
                    token.span.start,
                ));
            }
        }
        let expected = if self.tokens.consume(&Token::SemiColon) {
            "a single query"
        } else {
            "end of the query"
        };
        match self.tokens.peek().token {
            Token::EOF => Ok(()),
            _ => self.tokens.unexpected(expected),
        }
    }
}

/// Whether the numeric literal is an `<unsigned_decimal>`.
pub(super) fn is_unsigned_decimal(number: &str) -> bool {
    number.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
#[path = "adql_parser_tests.rs"]
mod tests;

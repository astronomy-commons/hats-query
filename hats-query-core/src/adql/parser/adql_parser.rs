//! The parser and the helpers shared by all parts of the grammar.

use crate::adql::features::{AdqlFeature, AdqlFeatures};
use crate::adql::keywords::is_reserved_keyword;
use crate::adql::keywords::{ReservedKeyword, keyword};
use crate::adql::options::{AdqlLimits, AdqlOptions, FunctionPrefix};
use crate::adql::parser::tokens::Tokens;
use crate::adql::version::AdqlVersion;
use datafusion::sql::sqlparser::ast::{Expr, Ident, Query, Value};
use datafusion::sql::sqlparser::parser::ParserError;
use datafusion::sql::sqlparser::tokenizer::{Location, Span, Token, Word};
use recursive::recursive;

/// Catalog, schema and table.
pub(super) const MAX_TABLE_NAME_PARTS: usize = 3;

pub(super) type Result<T> = std::result::Result<T, ParserError>;

/// Parses a single ADQL query.
///
/// TOP is returned as LIMIT, which has the same meaning, but is supported by DataFusion.
pub(in crate::adql) fn parse_adql(query: &str, options: AdqlOptions) -> Result<Query> {
    let max_length = options.limits.max_length;
    if query.len() > max_length {
        return Err(ParserError::ParserError(format!(
            "The query is longer than {max_length} bytes"
        )));
    }
    let mut parser = AdqlParser {
        tokens: Tokens::new(query, options.version)?,
        version: options.version,
        features: options.features,
        function_prefixes: options.function_prefixes,
        limits: options.limits,
        remaining_depth: options.limits.max_nesting,
        remaining_operations: options.limits.max_operations,
    };
    let query = parser.parse_query_specification()?;
    parser.expect_end()?;
    Ok(query)
}

/// A syntax error at the given place of the query.
pub(in crate::adql) fn error_at(
    message: impl std::fmt::Display,
    location: Location,
) -> ParserError {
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

/// `<unsigned_decimal>` and its place in the query.
#[derive(Debug, Clone, Copy)]
pub(super) struct UnsignedDecimal {
    pub(super) value: u64,
    pub(super) span: Span,
}

impl UnsignedDecimal {
    pub(super) fn into_expr(self) -> Expr {
        Expr::Value(Value::Number(self.value.to_string(), false).with_span(self.span))
    }
}

pub(super) struct AdqlParser {
    pub(super) tokens: Tokens,
    pub(super) version: AdqlVersion,
    features: AdqlFeatures,
    /// Prefixes of user defined functions
    pub(super) function_prefixes: &'static [FunctionPrefix],
    limits: AdqlLimits,
    /// How many more levels of nesting are allowed
    remaining_depth: usize,
    /// How many more tables and operators are allowed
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

    /// Returns an error if the optional feature, which starts at the given `location`, is not in
    /// the version of the query, or the service doesn't support it.
    pub(super) fn require_feature(&self, feature: AdqlFeature, location: Location) -> Result<()> {
        self.require(feature.since(), feature.name(), location)?;
        if self.features.contains(feature) {
            return Ok(());
        }
        let message = format!(
            "{} is an optional feature of ADQL, which is not supported",
            feature.name()
        );
        Err(error_at(message, location))
    }

    /// Consumes the next token if it is the keyword of the optional feature, returns whether it is.
    ///
    /// Returns an error if the feature is not allowed, see [`Self::require_feature`], or the
    /// keyword is not reserved in the version of the query. Must be used only where nothing else is
    /// valid, since the word may be a name in earlier versions.
    pub(super) fn consume_feature(
        &mut self,
        feature: AdqlFeature,
        keyword: ReservedKeyword,
    ) -> Result<bool> {
        let location = self.tokens.location();
        let consumed = self.tokens.consume_word_of(keyword);
        if consumed {
            self.require(keyword.since, feature.name(), location)?;
            self.require_feature(feature, location)?;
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
        self.remaining_depth = self.remaining_depth.checked_sub(1).ok_or_else(|| {
            error_at(
                format!(
                    "The query is nested too deep, the limit is {}",
                    self.limits.max_nesting
                ),
                self.tokens.location(),
            )
        })?;
        let result = parse(self);
        self.remaining_depth += 1;
        result
    }

    /// How many more levels of nesting are allowed.
    pub(super) fn remaining_depth(&self) -> usize {
        self.remaining_depth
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

    /// `<first> { <operator> <operand> }`, joined from the left by `combine`.
    ///
    /// `operator` consumes an operator if it is the next one. Every operator is counted, see
    /// [`AdqlLimits::max_operations`](crate::adql::AdqlLimits::max_operations), so chains must be
    /// parsed by this.
    pub(super) fn chain<T, Op>(
        &mut self,
        first: T,
        mut operator: impl FnMut(&mut Self) -> Result<Option<Op>>,
        mut operand: impl FnMut(&mut Self) -> Result<T>,
        mut combine: impl FnMut(T, Op, T) -> Result<T>,
    ) -> Result<T> {
        let mut left = first;
        while let Some(op) = operator(self)? {
            self.count_operation()?;
            let right = operand(self)?;
            left = combine(left, op, right)?;
        }
        Ok(left)
    }

    /// Consumes the next token if `operator` returns something for it.
    pub(super) fn consume_operator<Op>(
        &mut self,
        operator: impl FnOnce(&Token) -> Option<Op>,
    ) -> Option<Op> {
        let op = operator(&self.tokens.peek().token)?;
        self.tokens.advance();
        Some(op)
    }

    /// Must be called for each table, they are counted with operators.
    pub(super) fn count_table(&mut self) -> Result<()> {
        self.count_operation()
    }

    fn count_operation(&mut self) -> Result<()> {
        self.remaining_operations = self.remaining_operations.checked_sub(1).ok_or_else(|| {
            error_at(
                format!(
                    "The query has more than {} operators and tables",
                    self.limits.max_operations
                ),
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
        self.tokens.peek_keyword(keyword!(AS)) || self.peek_identifier()
    }

    /// `[ AS ] <identifier>`, returns whether AS is given and the identifier.
    pub(super) fn parse_optional_alias(&mut self) -> Result<Option<(bool, Ident)>> {
        if !self.peek_alias() {
            return Ok(None);
        }
        let explicit = self.tokens.consume_keyword(keyword!(AS));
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
    pub(super) fn parse_unsigned_decimal(&mut self) -> Result<UnsignedDecimal> {
        let next = self.tokens.peek();
        let value = match &next.token {
            Token::Number(number, _) if is_unsigned_decimal(number) => number.parse(),
            _ => return self.tokens.unexpected("an unsigned integer"),
        };
        let Ok(value) = value else {
            return self
                .tokens
                .unexpected(&format!("an integer up to {}", u64::MAX));
        };
        let span = next.span;
        self.tokens.advance();
        Ok(UnsignedDecimal { value, span })
    }

    /// End of the query, with an optional semicolon.
    pub(super) fn expect_end(&mut self) -> Result<()> {
        // LIMIT is not reserved, so it could be just parsed as an alias
        let next = self.tokens.peek();
        let previous = self
            .tokens
            .previous()
            .map(|previous| (previous, &next.token));
        for (token, argument) in previous
            .into_iter()
            .chain([(next, self.tokens.peek_nth(1))])
        {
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

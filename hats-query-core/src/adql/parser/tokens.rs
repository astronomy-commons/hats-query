//! Tokens of an ADQL query.

use crate::adql::dialect::AdqlDialect;
use crate::adql::keywords::ReservedKeyword;
use crate::adql::parser::adql_parser::{Result, error_at};
use crate::adql::version::AdqlVersion;
use datafusion::sql::sqlparser::tokenizer::{
    Location, Span, Token, TokenWithSpan, Tokenizer, Whitespace, Word,
};

/// Cursor over the tokens of a query, they follow the lexical rules of ADQL.
///
/// Keywords are matched in any letter case, but never with delimited identifiers, and only in the
/// versions of ADQL which reserve them. Whitespaces and comments are skipped.
pub(super) struct Tokens {
    /// Tokens without whitespaces, the last one is always [`Token::EOF`].
    tokens: Vec<TokenWithSpan>,
    /// Index of the next token, the cursor never goes past [`Token::EOF`].
    index: usize,
    version: AdqlVersion,
}

impl Tokens {
    /// Splits the query to tokens, checks the lexical rules which sqlparser doesn't follow.
    pub(super) fn new(query: &str, version: AdqlVersion) -> Result<Self> {
        let mut tokens = Tokenizer::new(&AdqlDialect, query).tokenize_with_location()?;
        for token in &tokens {
            check_token(token)?;
        }
        for [left, right] in tokens.array_windows() {
            check_separated(left, right)?;
        }
        tokens.retain(|token| !matches!(token.token, Token::Whitespace(_)));
        // The end has a place, so errors at the end of the query have it too
        let end = tokens
            .last()
            .map_or_else(|| Location::new(1, 1), |token| token.span.end);
        tokens.push(TokenWithSpan::new(Token::EOF, Span::new(end, end)));
        Ok(Self {
            tokens,
            index: 0,
            version,
        })
    }

    /// The next token.
    pub(super) fn peek(&self) -> &TokenWithSpan {
        &self.tokens[self.index]
    }

    /// The token after `n` next ones, [`Token::EOF`] after the end.
    pub(super) fn peek_nth(&self, n: usize) -> &Token {
        let last = self.tokens.len() - 1;
        &self.tokens[self.index.saturating_add(n).min(last)].token
    }

    /// The last consumed token, if any.
    pub(super) fn previous(&self) -> Option<&TokenWithSpan> {
        self.index.checked_sub(1).map(|index| &self.tokens[index])
    }

    /// Place of the next token.
    pub(super) fn location(&self) -> Location {
        self.peek().span.start
    }

    /// Consumes the next token, whatever it is, but not [`Token::EOF`].
    pub(super) fn advance(&mut self) {
        if self.index + 1 < self.tokens.len() {
            self.index += 1;
        }
    }

    /// Consumes the next token if it is the given one, returns whether it is.
    pub(super) fn consume(&mut self, token: &Token) -> bool {
        let consumed = self.peek().token == *token;
        if consumed {
            self.advance();
        }
        consumed
    }

    /// Consumes the given token, returns an error if it is not the next one.
    pub(super) fn expect(&mut self, token: &Token) -> Result<()> {
        if self.consume(token) {
            Ok(())
        } else {
            self.unexpected(&token.to_string())
        }
    }

    /// Whether the token is the keyword, which is reserved in the version of the query.
    fn is_keyword(&self, token: &Token, keyword: ReservedKeyword) -> bool {
        keyword.since <= self.version && Self::is_word_of(token, keyword)
    }

    /// Whether the token is the word of the keyword, whether it is reserved or not.
    fn is_word_of(token: &Token, keyword: ReservedKeyword) -> bool {
        matches!(token, Token::Word(word) if word.keyword == keyword.keyword)
    }

    pub(super) fn peek_keyword(&self, keyword: ReservedKeyword) -> bool {
        self.is_keyword(&self.peek().token, keyword)
    }

    /// Whether the token after `n` next ones is one of the given keywords.
    pub(super) fn peek_nth_any_keyword(&self, n: usize, keywords: &[ReservedKeyword]) -> bool {
        let token = self.peek_nth(n);
        keywords
            .iter()
            .any(|&keyword| self.is_keyword(token, keyword))
    }

    /// Consumes the next token if it is the given keyword, returns whether it is.
    pub(super) fn consume_keyword(&mut self, keyword: ReservedKeyword) -> bool {
        let consumed = self.peek_keyword(keyword);
        if consumed {
            self.advance();
        }
        consumed
    }

    /// Consumes the next token if it is the word of the keyword, even in versions of ADQL which
    /// don't reserve it, returns whether it is.
    ///
    /// It is for errors about keywords of later versions, which may be names in the query.
    pub(super) fn consume_word_of(&mut self, keyword: ReservedKeyword) -> bool {
        let consumed = Self::is_word_of(&self.peek().token, keyword);
        if consumed {
            self.advance();
        }
        consumed
    }

    /// Consumes the given keyword, returns an error if it is not the next token.
    pub(super) fn expect_keyword(&mut self, keyword: ReservedKeyword) -> Result<()> {
        if self.consume_keyword(keyword) {
            Ok(())
        } else {
            self.unexpected(&format!("{:?}", keyword.keyword))
        }
    }

    /// An error for the next token not being the `expected` one.
    pub(super) fn unexpected<T>(&self, expected: &str) -> Result<T> {
        let found = self.peek();
        Err(error_at(
            format!("Expected: {expected}, found: {found}"),
            found.span.start,
        ))
    }
}

/// Rejects tokens which are not in ADQL.
///
/// Only tokens of ADQL are allowed, so a new kind of token in sqlparser is rejected too.
fn check_token(token: &TokenWithSpan) -> Result<()> {
    let message = match &token.token {
        Token::EOF
        | Token::Number(_, false)
        | Token::SingleQuotedString(_)
        | Token::Comma
        | Token::Period
        | Token::SemiColon
        | Token::LParen
        | Token::RParen
        | Token::Plus
        | Token::Minus
        | Token::Mul
        | Token::Div
        | Token::StringConcat
        | Token::Eq
        // Both `<>` and `!=`
        | Token::Neq
        | Token::Lt
        | Token::Gt
        | Token::LtEq
        | Token::GtEq
        | Token::Whitespace(Whitespace::Space | Whitespace::Newline | Whitespace::Tab) => {
            return Ok(());
        }
        Token::Word(word) if matches!(word.quote_style, None | Some('"')) => return Ok(()),
        Token::Whitespace(Whitespace::SingleLineComment { prefix, .. }) if prefix == "--" => {
            return Ok(());
        }
        Token::Whitespace(Whitespace::MultiLineComment(_)) => {
            "ADQL has no /* */ comments, start each line of the comment with --".to_owned()
        }
        // sqlparser allows the "L" suffix
        Token::Number(..) => format!("Invalid number: {token}"),
        Token::Mod => "ADQL has no % operator, use MOD(x, y) instead".to_owned(),
        Token::Char(ch) => format!("Unexpected character: {ch}"),
        _ => format!("Unexpected token, it is not in ADQL: {token}"),
    };
    Err(error_at(message, token.span.start))
}

/// Rejects a number followed by a number or a word with nothing in between.
///
/// See SQL-92 Section 5.2 `<token> and <separator>`.
fn check_separated(left: &TokenWithSpan, right: &TokenWithSpan) -> Result<()> {
    match (&left.token, &right.token) {
        (
            Token::Number(..),
            Token::Number(..)
            | Token::Word(Word {
                quote_style: None, ..
            }),
        ) => Err(error_at(
            format!(
                "Expected: a whitespace or an operator after the number {left}, found: {right}"
            ),
            right.span.start,
        )),
        _ => Ok(()),
    }
}

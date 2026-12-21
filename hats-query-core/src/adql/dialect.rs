//! Lexical rules of ADQL.

use datafusion::sql::sqlparser::dialect::Dialect;

/// Lexical rules of ADQL for the sqlparser tokenizer.
///
/// It only defines how a query is split to tokens, the grammar is in [`crate::adql::parser`]. Every
/// method the tokenizer calls is overridden, so a change of a default in sqlparser can't change
/// ADQL. Tokens which are not in ADQL are rejected by the parser.
#[derive(Debug, Default)]
pub(super) struct AdqlDialect;

impl Dialect for AdqlDialect {
    /// ADQL 2.1 Section 2.1.6: delimited identifiers are enclosed in double quotes only
    fn is_delimited_identifier_start(&self, ch: char) -> bool {
        ch == '"'
    }

    fn is_identifier_start(&self, ch: char) -> bool {
        ch.is_ascii() && is_identifier_start(ch as u8)
    }

    fn is_identifier_part(&self, ch: char) -> bool {
        ch.is_ascii() && is_identifier_part(ch as u8)
    }

    /// ADQL has no user defined operators
    fn is_custom_operator_part(&self, _ch: char) -> bool {
        false
    }

    /// SQL-92 Section 5.2: `--` starts a comment, even if it is followed by more dashes
    fn requires_single_line_comment_whitespace(&self) -> bool {
        false
    }

    /// SQL-92 Section 5.2: `/*` is not a comment, such comments are rejected after the tokenizer
    fn supports_nested_comments(&self) -> bool {
        false
    }

    /// Otherwise `/*! */` would be split to tokens and not seen as a comment
    fn supports_multiline_comment_hints(&self) -> bool {
        false
    }

    /// ADQL 2.1 Section 2.2: the only character string literals are the ones in single quotes, a
    /// quote is escaped by doubling it
    fn supports_string_literal_backslash_escape(&self) -> bool {
        false
    }

    /// Matters only with backslash escapes, see [`Self::supports_string_literal_backslash_escape`]
    fn ignores_wildcard_escapes(&self) -> bool {
        false
    }

    /// `E'...'`, see [`Self::supports_string_literal_backslash_escape`]
    fn supports_string_escape_constant(&self) -> bool {
        false
    }

    /// `U&'...'`, see [`Self::supports_string_literal_backslash_escape`]
    fn supports_unicode_string_literal(&self) -> bool {
        false
    }

    /// `'''...'''`, see [`Self::supports_string_literal_backslash_escape`]
    fn supports_triple_quoted_string(&self) -> bool {
        false
    }

    /// `Q'{...}'`, see [`Self::supports_string_literal_backslash_escape`]
    fn supports_quote_delimited_string(&self) -> bool {
        false
    }

    /// ADQL 2.1 Section 2.3: numbers have only digits, a point and an exponent
    fn supports_numeric_literal_underscores(&self) -> bool {
        false
    }

    /// ADQL 2.1 Section 2.1.5: regular identifiers start with a letter
    fn supports_numeric_prefix(&self) -> bool {
        false
    }

    /// ADQL has no parameters
    fn supports_dollar_placeholder(&self) -> bool {
        false
    }

    /// ADQL has no money literals
    fn supports_dollar_as_money_prefix(&self) -> bool {
        false
    }

    /// ADQL geometries are functions, not operators
    fn supports_geometric_types(&self) -> bool {
        false
    }

    /// ADQL has no `|>`
    fn supports_pipe_operator(&self) -> bool {
        false
    }
}

/// ADQL 2.1 Section 2.1.5: regular identifiers start with a Latin letter
pub(super) const fn is_identifier_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic()
}

/// ADQL 2.1 Section 2.1.5: regular identifiers consist of Latin letters, digits and underscores
pub(super) const fn is_identifier_part(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

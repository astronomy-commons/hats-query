//! Lexical rules of ADQL.

use datafusion::sql::sqlparser::dialect::Dialect;

/// Lexical rules of ADQL for the sqlparser tokenizer.
///
/// It only defines how a query is split to tokens, the grammar is in [`super::parser`].
#[derive(Debug, Default)]
pub(super) struct AdqlDialect;

impl Dialect for AdqlDialect {
    /// ADQL 2.1 Section 2.1.6: delimited identifiers are enclosed in double quotes only
    fn is_delimited_identifier_start(&self, ch: char) -> bool {
        ch == '"'
    }

    fn is_identifier_start(&self, ch: char) -> bool {
        is_identifier_start(ch)
    }

    fn is_identifier_part(&self, ch: char) -> bool {
        is_identifier_part(ch)
    }
}

/// ADQL 2.1 Section 2.1.5: regular identifiers start with a Latin letter
pub(super) const fn is_identifier_start(ch: char) -> bool {
    ch.is_ascii_alphabetic()
}

/// ADQL 2.1 Section 2.1.5: regular identifiers consist of Latin letters, digits and underscores
pub(super) const fn is_identifier_part(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

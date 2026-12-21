//! The FROM clause: tables.

use super::adql_parser::{AdqlParser, MAX_TABLE_NAME_PARTS, Result};
use datafusion::sql::sqlparser::ast::{Ident, ObjectName, TableAlias, TableFactor, TableWithJoins};

impl AdqlParser {
    /// `<from_clause>` after FROM
    pub(super) fn parse_from(&mut self) -> Result<Vec<TableWithJoins>> {
        self.comma_separated(Self::parse_table_reference)
    }

    /// `<table_reference>`
    fn parse_table_reference(&mut self) -> Result<TableWithJoins> {
        self.count_operation()?;
        Ok(TableWithJoins {
            relation: self.parse_table()?,
            joins: vec![],
        })
    }

    /// `<table_name> [ <correlation_specification> ]`
    fn parse_table(&mut self) -> Result<TableFactor> {
        let name = self.parse_qualified_name("a table name", MAX_TABLE_NAME_PARTS)?;
        Ok(TableFactor::Table {
            name: ObjectName::from(name),
            alias: self.parse_optional_table_alias()?,
            args: None,
            with_hints: vec![],
            version: None,
            with_ordinality: false,
            partitions: vec![],
            json_path: None,
            sample: None,
            index_hints: vec![],
        })
    }

    /// `[ <correlation_specification> ]`
    fn parse_optional_table_alias(&mut self) -> Result<Option<TableAlias>> {
        let alias = self.parse_optional_alias()?;
        Ok(alias.map(|(explicit, name)| table_alias(explicit, name)))
    }
}

/// An alias without a list of columns.
pub(super) fn table_alias(explicit: bool, name: Ident) -> TableAlias {
    TableAlias {
        explicit,
        name,
        columns: vec![],
        at: None,
    }
}

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;

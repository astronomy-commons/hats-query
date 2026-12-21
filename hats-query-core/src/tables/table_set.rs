//! Served tables grouped by schema, like a VODataService tableset.

use crate::adql::schema_of;
use crate::tables::NamedTable;
use crate::tap::TapResult;
use crate::tap::error::UnqualifiedTableSnafu;
use snafu::OptionExt as _;
use std::collections::BTreeMap;

/// Tables grouped by DataFusion schema, e.g. "schema.table".
pub struct TableSet {
    /// Tables by schema name.
    schemas: BTreeMap<String, Vec<NamedTable>>,
}

impl TableSet {
    /// Groups the tables by schema, keeping the order of the tables within each schema.
    ///
    /// Returns an error if a table name has no schema part.
    pub fn new(tables: impl IntoIterator<Item = NamedTable>) -> TapResult<Self> {
        let mut schemas = BTreeMap::new();
        for table in tables {
            let schema =
                schema_of(table.name()).context(UnqualifiedTableSnafu { name: table.name() })?;
            schemas.entry(schema).or_insert_with(Vec::new).push(table);
        }
        Ok(Self { schemas })
    }

    /// (schema name, tables) pairs, sorted by schema name.
    pub fn schemas(&self) -> impl Iterator<Item = (&str, &[NamedTable])> {
        self.schemas
            .iter()
            .map(|(name, tables)| (name.as_str(), tables.as_slice()))
    }

    /// All tables, schema by schema.
    pub fn tables(&self) -> impl Iterator<Item = &NamedTable> {
        self.schemas.values().flatten()
    }
}

#[cfg(test)]
#[path = "table_set_tests.rs"]
mod tests;

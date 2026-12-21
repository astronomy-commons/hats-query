//! Unit tests of [`crate::tables::table_set`].

use super::*;
use crate::tables::{TableMetadata, TableSource};
use datafusion::arrow::datatypes::Schema;
use std::sync::Arc;

#[test]
fn grouped_by_schema() {
    let empty = Arc::new(TableMetadata::from_schema(&Schema::empty()).unwrap());
    let table_set = TableSet::new(
        ["b.x", "a.y", "b.z"]
            .map(|name| NamedTable::new(name.to_owned(), empty.clone(), TableSource::TapSchema)),
    )
    .unwrap();
    let schemas: Vec<_> = table_set
        .schemas()
        .map(|(name, tables)| {
            (
                name,
                tables.iter().map(NamedTable::name).collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(schemas, [("a", vec!["a.y"]), ("b", vec!["b.x", "b.z"])]);
    let tables: Vec<_> = table_set.tables().map(NamedTable::name).collect();
    assert_eq!(tables, ["a.y", "b.x", "b.z"]);
}

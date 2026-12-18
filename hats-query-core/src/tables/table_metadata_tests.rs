//! Unit tests of [`crate::tables::table_metadata`].

use super::*;
use datafusion::arrow::datatypes::{DataType, Field as ArrowField};

#[test]
fn from_schema() {
    let schema = Schema::new(vec![
        ArrowField::new("id", DataType::Int64, false),
        ArrowField::new("ra", DataType::Float64, false),
    ]);
    let metadata = TableMetadata::from_schema(&schema).unwrap();
    let names: Vec<_> = metadata
        .vo_columns()
        .map(|column| column.field.name.as_str())
        .collect();
    assert_eq!(names, ["id", "ra"]);
    assert!(
        metadata
            .vo_columns()
            .all(|column| !column.indexed && !column.principal)
    );
}

#[test]
fn unrepresentable() {
    let schema = Schema::new(vec![
        ArrowField::new("id", DataType::Int64, false),
        ArrowField::new("nothing", DataType::Null, true),
    ]);
    let metadata = TableMetadata::from_schema(&schema).unwrap();
    assert_eq!(*metadata.schema(), schema);
    let listed: Vec<_> = metadata
        .vo_columns()
        .map(|column| column.field.name.as_str())
        .collect();
    assert_eq!(listed, ["id"]);
}

//! Unit tests of [`crate::tap::error`].

use super::*;
use crate::tables::{NamedTable, TableMetadata, TableSet, TableSource};
use datafusion::arrow::datatypes::Schema;
use snafu::IntoError as _;
use std::sync::Arc;

#[test]
fn unqualified_table() {
    let metadata = Arc::new(TableMetadata::from_schema(&Schema::empty()).unwrap());
    let table = NamedTable::new("unqualified".to_owned(), metadata, TableSource::TapSchema);
    let Err(error) = TableSet::new([table]) else {
        panic!("expected an error");
    };
    assert_eq!(error.kind(), CoreErrorKind::InvalidData);
    assert_eq!(
        error.to_string(),
        "Table name 'unqualified' must be qualified with a schema, e.g. 'schema.table'"
    );
}

#[test]
fn load_table_keeps_kind() {
    let error = LoadTableSnafu { name: "a.x" }.into_error(
        crate::hats::error::MissingPropertiesFileSnafu {
            candidates: "'hats.properties'",
            url: "mount://x",
        }
        .build(),
    );
    assert_eq!(error.kind(), CoreErrorKind::NotFound);
    assert_eq!(
        CoreError::from(error).report().to_string(),
        "Cannot load table 'a.x': Missing 'hats.properties' in path 'mount://x'"
    );
}

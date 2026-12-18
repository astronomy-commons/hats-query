//! Unit tests of [`crate::arrow_votable::field`].

use super::*;
use datafusion::arrow::datatypes::{DataType as ArrowDataType, TimeUnit};

#[test]
fn attributes() {
    let field = ArrowField::new("t", ArrowDataType::Date32, true)
        .vo_field()
        .unwrap();
    assert_eq!(field.name, "t");
    assert_eq!(field.datatype.to_string(), "char");
    assert_eq!(
        field.arraysize.map(|size| size.to_string()).as_deref(),
        Some("*")
    );
    assert_eq!(field.xtype.as_deref(), Some("timestamp"));
}

#[test]
fn column_in_error() {
    let field = ArrowField::new("x", ArrowDataType::Time64(TimeUnit::Microsecond), true);
    let error = field.vo_field().unwrap_err();
    assert!(error.to_string().contains("Column 'x'"), "{error}");
}

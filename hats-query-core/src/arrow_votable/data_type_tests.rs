//! Unit tests of [`crate::arrow_votable::data_type`].

use super::*;
use datafusion::arrow::datatypes::{Fields, TimeUnit};

/// Maps an Arrow type, formatting the result as (datatype, arraysize, xtype).
fn strings(data_type: &ArrowDataType) -> (String, Option<String>, Option<String>) {
    let (datatype, arraysize) = data_type.vo_datatype().unwrap();
    (
        datatype.to_string(),
        arraysize.map(|size| size.to_string()),
        data_type.xtype().map(String::from),
    )
}

fn item(data_type: ArrowDataType) -> FieldRef {
    Arc::new(ArrowField::new_list_field(data_type, true))
}

fn dictionary(value: ArrowDataType) -> ArrowDataType {
    ArrowDataType::Dictionary(Box::new(ArrowDataType::Int32), Box::new(value))
}

#[test]
fn scalars() {
    for (data_type, expected) in [
        (ArrowDataType::Boolean, "boolean"),
        (ArrowDataType::UInt8, "unsignedByte"),
        (ArrowDataType::Int8, "short"),
        (ArrowDataType::Int16, "short"),
        (ArrowDataType::UInt16, "int"),
        (ArrowDataType::Int32, "int"),
        (ArrowDataType::UInt32, "long"),
        (ArrowDataType::Int64, "long"),
        (ArrowDataType::UInt64, "long"),
        (ArrowDataType::Float16, "float"),
        (ArrowDataType::Float32, "float"),
        (ArrowDataType::Float64, "double"),
        (ArrowDataType::Decimal32(6, 2), "float"),
        (ArrowDataType::Decimal128(6, 37), "float"),
        (ArrowDataType::Decimal128(6, -32), "float"),
        (ArrowDataType::Decimal64(7, 2), "double"),
        (ArrowDataType::Decimal128(15, 0), "double"),
        (ArrowDataType::Decimal256(15, 22), "double"),
        (dictionary(ArrowDataType::Float32), "float"),
    ] {
        assert_eq!(
            strings(&data_type),
            (expected.to_string(), None, None),
            "{data_type}"
        );
    }
}

#[test]
fn variable_arrays() {
    for (data_type, expected) in [
        (ArrowDataType::Utf8, "char"),
        (ArrowDataType::LargeUtf8, "char"),
        (ArrowDataType::Utf8View, "char"),
        (ArrowDataType::Binary, "unsignedByte"),
        (ArrowDataType::List(item(ArrowDataType::Float64)), "double"),
        (
            ArrowDataType::LargeList(item(ArrowDataType::Int16)),
            "short",
        ),
        (dictionary(ArrowDataType::Utf8), "char"),
    ] {
        assert_eq!(
            strings(&data_type),
            (expected.to_string(), Some("*".to_string()), None),
            "{data_type}"
        );
    }
}

#[test]
fn fixed_arrays() {
    assert_eq!(
        strings(&ArrowDataType::FixedSizeList(
            item(ArrowDataType::Float32),
            3
        )),
        ("float".to_string(), Some("3".to_string()), None)
    );
    assert_eq!(
        strings(&ArrowDataType::FixedSizeBinary(16)),
        ("unsignedByte".to_string(), Some("16".to_string()), None)
    );
}

#[test]
fn timestamps() {
    for data_type in [
        ArrowDataType::Date32,
        ArrowDataType::Date64,
        ArrowDataType::Timestamp(TimeUnit::Microsecond, None),
        ArrowDataType::Timestamp(TimeUnit::Nanosecond, Some("UTC".into())),
        dictionary(ArrowDataType::Date32),
    ] {
        assert_eq!(
            strings(&data_type),
            (
                "char".to_string(),
                Some("*".to_string()),
                Some("timestamp".to_string())
            ),
            "{data_type}"
        );
    }
}

#[test]
fn unrepresentable() {
    for data_type in [
        ArrowDataType::Null,
        ArrowDataType::Time64(TimeUnit::Microsecond),
        ArrowDataType::Struct(Fields::from(vec![ArrowField::new(
            "a",
            ArrowDataType::Int32,
            true,
        )])),
        ArrowDataType::List(item(ArrowDataType::Utf8)),
        ArrowDataType::List(item(ArrowDataType::List(item(ArrowDataType::Int32)))),
        ArrowDataType::List(item(ArrowDataType::Timestamp(TimeUnit::Second, None))),
        // Too many digits for float64
        ArrowDataType::Decimal128(16, 0),
        ArrowDataType::Decimal128(38, 10),
        // Scales making the Arrow cast to float64 inexact, too many digits for float32
        ArrowDataType::Decimal128(7, 23),
        ArrowDataType::Decimal128(7, -1),
        // Out of float32 range, scale making the Arrow cast to float64 inexact
        ArrowDataType::Decimal128(6, 38),
        ArrowDataType::Decimal128(6, -33),
    ] {
        assert!(data_type.vo_datatype().is_err(), "{data_type}");
    }
}

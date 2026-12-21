//! Unit tests of [`crate::arrow_votable::error`].

use super::*;
use datafusion::arrow::datatypes::TimeUnit;

fn message(kind: VoConversionErrorKind, column: &str) -> String {
    VoError::from(kind).with_column(column).to_string()
}

#[test]
fn messages() {
    assert_eq!(
        message(VoConversionErrorKind::UnsupportedType(DataType::Null), "n"),
        "Column 'n' has no type, for example it is a bare NULL. \
        CAST it to a type, e.g. CAST(NULL AS INTEGER)."
    );
    assert_eq!(
        message(
            VoConversionErrorKind::UnsupportedType(DataType::Time64(TimeUnit::Microsecond)),
            "Time"
        ),
        "Column 'Time' has type Time64(µs), which VOTable can't represent. \
        CAST it to VARCHAR to get the values as strings, e.g. CAST(\"Time\" AS VARCHAR)."
    );
    assert_eq!(
        message(
            VoConversionErrorKind::DecimalTooLong(DataType::Decimal128(38, 10)),
            "d"
        ),
        "Column 'd' has type Decimal128(38, 10), which VOTable float types can't hold \
        exactly: they hold decimals with up to 15 significant digits and a scale from 0 to \
        22, or with up to 6 digits. CAST it to DOUBLE PRECISION to accept rounding, or to \
        VARCHAR to get the exact values as strings."
    );
    assert_eq!(
        message(VoConversionErrorKind::LongOverflow(u64::MAX), "x"),
        "Column 'x' has value 18446744073709551615, above the maximum of VOTable long, \
        9223372036854775807. Replace such values with NULL, e.g. CASE WHEN x <= \
        9223372036854775807 THEN x END, exclude such rows, or CAST the column to DOUBLE \
        PRECISION to accept rounding or to VARCHAR to get the exact values as strings."
    );
    assert_eq!(
        message(
            VoConversionErrorKind::ArrayElementLongOverflow(u64::MAX),
            "a"
        ),
        "Column 'a' has an array element 18446744073709551615, above the maximum of VOTable \
        long, 9223372036854775807. Exclude such rows or the column from the query."
    );
    assert_eq!(
        message(
            VoConversionErrorKind::NullArrayElement(DataType::Float64),
            "v"
        ),
        "Column 'v' has an array with a null element, which VOTable can't represent for \
        Float64 elements. Exclude such rows or the column from the query."
    );
    assert_eq!(
        message(
            VoConversionErrorKind::YearOutOfRange("+10000-01-01".into()),
            "t"
        ),
        "Column 't' has value +10000-01-01 outside years 0000-9999, which DALI timestamps \
        can't represent. Replace such values with NULL using CASE, exclude such rows, or \
        CAST the column to VARCHAR to get the values as strings."
    );
}

#[test]
fn column_attached_once() {
    let error = VoError::from(VoConversionErrorKind::LongOverflow(1))
        .with_column("inner")
        .with_column("outer");
    assert!(error.to_string().contains("Column 'inner'"), "{error}");
    assert_eq!(error.kind(), CoreErrorKind::InvalidInput);
}

#[test]
fn other_errors_get_context() {
    let error = NegativeFixedSizeSnafu { size: -1 }.build().with_column("x");
    assert!(matches!(error, VoError::Column { .. }), "{error:?}");
    assert_eq!(
        CoreError::from(error).report().to_string(),
        "Column 'x': Negative fixed array size -1"
    );
}

#[test]
fn array_element_overflow() {
    let error = VoError::from(VoConversionErrorKind::LongOverflow(1)).in_array_element();
    assert!(
        error.to_string().contains("has an array element 1"),
        "{error}"
    );
}

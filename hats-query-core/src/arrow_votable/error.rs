//! Errors of the conversion of Arrow data to VOTable.

use crate::adql::delimit_if_needed;
use crate::{CoreError, CoreErrorKind};
use datafusion::arrow::datatypes::DataType;
use datafusion::arrow::error::ArrowError;
use datafusion::error::DataFusionError;
use snafu::Snafu;
use std::fmt;
use votable::error::VOTableError;

/// Result with [VoError] as the default error type.
pub type VoResult<T, E = VoError> = Result<T, E>;

/// Failure to convert Arrow data to VOTable, or to write the VOTable document.
#[derive(Debug, Snafu)]
#[snafu(visibility(pub(crate)))]
#[non_exhaustive]
pub enum VoError {
    /// Column which VOTable can't represent, transparent.
    #[snafu(transparent)]
    Conversion { source: VoConversionError },
    /// Error of converting a column, other than [VoError::Conversion].
    #[snafu(display("Column '{column}'"))]
    Column {
        column: String,
        source: Box<VoError>,
    },
    /// Arrow type which is expected to be a VOTable storage type, but isn't.
    #[snafu(display("Arrow type {data_type} is not a VOTable storage type"))]
    NotStorage {
        data_type: DataType,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Fixed-size array with a negative size.
    #[snafu(display("Negative fixed array size {size}"))]
    NegativeFixedSize {
        size: i32,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Value the array is expected to have, but doesn't.
    #[snafu(display("No value {value} in the array"))]
    MissingValue {
        value: String,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Failure to cast an array to its storage type.
    #[snafu(display("Cannot cast {from} to {to}"))]
    Cast {
        from: DataType,
        to: DataType,
        source: ArrowError,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Failure to assemble a storage array.
    #[snafu(display("Cannot build {data_type} storage array"))]
    BuildArray {
        data_type: DataType,
        source: ArrowError,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Failure to encode the table as BINARY2.
    #[snafu(display("Cannot encode the VOTable as BINARY2"))]
    Binary2 {
        #[snafu(source(from(VOTableError, Box::new)))]
        source: Box<VOTableError>,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Failure to write the VOTable document.
    #[snafu(display("Cannot write the VOTable document"))]
    Write {
        #[snafu(source(from(VOTableError, Box::new)))]
        source: Box<VOTableError>,
        #[snafu(implicit)]
        location: snafu::Location,
    },
}

impl VoError {
    /// Category of the error.
    pub fn kind(&self) -> CoreErrorKind {
        match self {
            Self::Conversion { .. } => CoreErrorKind::InvalidInput,
            Self::Column { source, .. } => source.kind(),
            Self::Write { .. } => CoreErrorKind::Io,
            Self::NotStorage { .. }
            | Self::NegativeFixedSize { .. }
            | Self::MissingValue { .. }
            | Self::Cast { .. }
            | Self::BuildArray { .. }
            | Self::Binary2 { .. } => CoreErrorKind::Internal,
        }
    }

    /// Attaches the column name to a [VoConversionError], or as a context to other errors.
    pub(super) fn with_column(self, column: &str) -> Self {
        match self {
            Self::Conversion { mut source } => {
                source.column.get_or_insert_with(|| column.to_owned());
                Self::Conversion { source }
            }
            error => Self::Column {
                column: column.to_owned(),
                source: Box::new(error),
            },
        }
    }

    /// Turns a [VoConversionErrorKind::LongOverflow] of array elements into
    /// [VoConversionErrorKind::ArrayElementLongOverflow], keeps other errors as they are.
    pub(super) fn in_array_element(mut self) -> Self {
        if let Self::Conversion { source } = &mut self
            && let VoConversionErrorKind::LongOverflow(value) = source.kind
        {
            source.kind = VoConversionErrorKind::ArrayElementLongOverflow(value);
        }
        self
    }
}

impl From<VoConversionErrorKind> for VoError {
    fn from(kind: VoConversionErrorKind) -> Self {
        Self::Conversion {
            source: VoConversionError { column: None, kind },
        }
    }
}

impl From<VoError> for DataFusionError {
    fn from(error: VoError) -> Self {
        CoreError::from(error).into()
    }
}

/// Failure to represent an Arrow column in VOTable, telling how to change the query to fix it.
#[derive(Debug)]
pub struct VoConversionError {
    /// Name of the column, [None] until it is attached with [VoError::with_column].
    column: Option<String>,
    kind: VoConversionErrorKind,
}

impl std::error::Error for VoConversionError {}

/// Reason why an Arrow column can't be represented in VOTable.
#[derive(Debug)]
pub(crate) enum VoConversionErrorKind {
    /// Type without VOTable counterpart.
    UnsupportedType(DataType),
    /// Decimal type with too many digits for VOTable float types to hold all its values exactly.
    DecimalTooLong(DataType),
    /// Unsigned 64-bit value above the maximum of VOTable long.
    LongOverflow(u64),
    /// Unsigned 64-bit array element above the maximum of VOTable long.
    ArrayElementLongOverflow(u64),
    /// Null element of a numeric array, which VOTable has no representation for.
    NullArrayElement(DataType),
    /// Formatted date or timestamp outside years 0000-9999 of DALI timestamps.
    YearOutOfRange(String),
}

impl fmt::Display for VoConversionError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        // Column as written in ADQL examples
        let identifier = self
            .column
            .as_deref()
            .map_or("<column>".into(), delimit_if_needed);
        match &self.column {
            Some(column) => write!(f, "Column '{column}' ")?,
            None => write!(f, "A column ")?,
        }
        match &self.kind {
            VoConversionErrorKind::UnsupportedType(DataType::Null) => write!(
                f,
                "has no type, for example it is a bare NULL. \
                CAST it to a type, e.g. CAST(NULL AS INTEGER)."
            ),
            VoConversionErrorKind::UnsupportedType(
                data_type @ (DataType::Time32(_)
                | DataType::Time64(_)
                | DataType::Duration(_)
                | DataType::Interval(_)),
            ) => write!(
                f,
                "has type {data_type}, which VOTable can't represent. \
                CAST it to VARCHAR to get the values as strings, \
                e.g. CAST({identifier} AS VARCHAR)."
            ),
            VoConversionErrorKind::UnsupportedType(data_type) => write!(
                f,
                "has type {data_type}, which VOTable can't represent. Exclude it from the query."
            ),
            VoConversionErrorKind::DecimalTooLong(data_type) => write!(
                f,
                "has type {data_type}, which VOTable float types can't hold exactly: they hold \
                decimals with up to 15 significant digits and a scale from 0 to 22, or with up \
                to 6 digits. CAST it to DOUBLE PRECISION to accept rounding, or to VARCHAR to \
                get the exact values as strings."
            ),
            VoConversionErrorKind::LongOverflow(value) => write!(
                f,
                "has value {value}, above the maximum of VOTable long, {max}. Replace such \
                values with NULL, e.g. CASE WHEN {identifier} <= {max} THEN {identifier} END, \
                exclude such rows, or CAST the column to DOUBLE PRECISION to accept rounding \
                or to VARCHAR to get the exact values as strings.",
                max = i64::MAX,
            ),
            VoConversionErrorKind::ArrayElementLongOverflow(value) => write!(
                f,
                "has an array element {value}, above the maximum of VOTable long, {max}. \
                Exclude such rows or the column from the query.",
                max = i64::MAX,
            ),
            VoConversionErrorKind::NullArrayElement(element_type) => write!(
                f,
                "has an array with a null element, which VOTable can't represent for \
                {element_type} elements. Exclude such rows or the column from the query."
            ),
            VoConversionErrorKind::YearOutOfRange(value) => write!(
                f,
                "has value {value} outside years 0000-9999, which DALI timestamps can't \
                represent. Replace such values with NULL using CASE, exclude such rows, or \
                CAST the column to VARCHAR to get the values as strings."
            ),
        }
    }
}

#[cfg(test)]
#[path = "error_tests.rs"]
mod tests;

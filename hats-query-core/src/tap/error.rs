//! Errors of the TAP tables: the served tables and TAP_SCHEMA.

use crate::hats::HatsError;
use crate::store::StoreError;
use crate::{CoreError, CoreErrorKind};
use datafusion::arrow::error::ArrowError;
use datafusion::error::DataFusionError;
use snafu::Snafu;

/// Result with [TapError] as the default error type.
pub type TapResult<T, E = TapError> = Result<T, E>;

/// Failure to set up the served tables or to build TAP_SCHEMA.
#[derive(Debug, Snafu)]
#[snafu(visibility(pub(crate)))]
#[non_exhaustive]
pub enum TapError {
    /// Table path outside of the storage.
    #[snafu(display("Cannot resolve table '{name}'"))]
    ResolveTable {
        name: String,
        source: StoreError,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Failure to load a table.
    #[snafu(display("Cannot load table '{name}'"))]
    LoadTable {
        name: String,
        #[snafu(source(from(HatsError, Box::new)))]
        source: Box<HatsError>,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Table name without a schema part.
    #[snafu(display("Table name '{name}' must be qualified with a schema, e.g. 'schema.table'"))]
    UnqualifiedTable {
        name: String,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Name which is expected to be of a TAP_SCHEMA table, but isn't.
    #[snafu(display("'{name}' is not a TAP_SCHEMA table"))]
    NotTapSchemaTable {
        name: String,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Failure to assemble the rows of a TAP_SCHEMA table.
    #[snafu(display("Cannot build {table}"))]
    BuildTapSchemaTable {
        table: &'static str,
        source: ArrowError,
        #[snafu(implicit)]
        location: snafu::Location,
    },
}

impl TapError {
    /// Category of the error.
    pub fn kind(&self) -> CoreErrorKind {
        match self {
            Self::ResolveTable { source, .. } => source.kind(),
            Self::LoadTable { source, .. } => source.kind(),
            Self::UnqualifiedTable { .. } => CoreErrorKind::InvalidData,
            Self::NotTapSchemaTable { .. } | Self::BuildTapSchemaTable { .. } => {
                CoreErrorKind::Internal
            }
        }
    }
}

impl From<TapError> for DataFusionError {
    fn from(error: TapError) -> Self {
        CoreError::from(error).into()
    }
}

#[cfg(test)]
#[path = "error_tests.rs"]
mod tests;

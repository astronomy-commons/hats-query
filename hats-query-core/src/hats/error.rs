//! Errors of HATS catalogs and collections.

use crate::store::StoreError;
use crate::{CoreError, CoreErrorKind};
use datafusion::error::DataFusionError;
use datafusion::parquet::errors::ParquetError;
use snafu::Snafu;
use std::num::ParseIntError;
use std::sync::Arc;

/// Result with [HatsError] as the default error type.
pub type HatsResult<T, E = HatsError> = Result<T, E>;

/// Failure to load a HATS catalog or collection: its properties, schema, or metadata.
#[derive(Debug, Snafu)]
#[snafu(visibility(pub(crate)))]
#[non_exhaustive]
pub enum HatsError {
    /// Path with neither a collection nor a catalog, with the error of loading it as a catalog.
    #[snafu(display("Path '{url}' is neither a HATS collection nor a catalog"))]
    NeitherCollectionNorCatalog {
        url: String,
        #[snafu(source(from(HatsError, Box::new)))]
        source: Box<HatsError>,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// None of the candidate properties files exists.
    #[snafu(display("Missing {candidates} in path '{url}'"))]
    MissingPropertiesFile {
        /// Quoted file names, e.g. "'hats.properties' or 'properties'".
        candidates: String,
        url: String,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Properties file with invalid contents.
    #[snafu(display("Invalid properties file '{url}'"))]
    PropertiesFile {
        url: String,
        #[snafu(source(from(HatsError, Box::new)))]
        source: Box<HatsError>,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Text which is not in java-properties format.
    #[snafu(display("Invalid java-properties syntax"))]
    PropertiesSyntax {
        source: java_properties::PropertiesError,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Absent required property.
    #[snafu(display("Missing '{key}'"))]
    MissingProperty {
        key: &'static str,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Property which is not an unsigned integer.
    #[snafu(display("Invalid '{key}' value '{value}', unsigned integer expected"))]
    PropertyNotUnsigned {
        key: &'static str,
        value: String,
        source: ParseIntError,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Space-separated "key1 value1 key2 value2" list with an odd number of items.
    #[snafu(display("Invalid '{key}' value '{value}', odd number of items in key-value list"))]
    PropertyOddList {
        key: &'static str,
        value: String,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Failure to read the schema file.
    #[snafu(display("Cannot read HATS catalog schema file"))]
    ReadSchema {
        source: StoreError,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Schema file which is not a valid parquet file.
    #[snafu(display("HATS catalog schema file '{url}' is not a valid parquet file"))]
    ParseSchema {
        url: String,
        source: ParquetError,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Schema without some columns named in the properties.
    #[snafu(display(
        "Columns {columns} from HATS properties are missing in the schema file '{url}'"
    ))]
    MissingSchemaColumns {
        /// Quoted column names, e.g. "'ra', 'dec'".
        columns: String,
        url: String,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Error of the storage system, transparent.
    #[snafu(transparent)]
    Store { source: StoreError },
    /// Error shared by concurrent callers of a cached initialization, transparent.
    #[snafu(transparent)]
    Shared { source: Arc<HatsError> },
    /// Error of other modules, transparent.
    #[snafu(transparent)]
    Core { source: Box<CoreError> },
}

impl HatsError {
    /// Category of the error.
    pub fn kind(&self) -> CoreErrorKind {
        match self {
            Self::NeitherCollectionNorCatalog { .. }
            | Self::PropertiesFile { .. }
            | Self::PropertiesSyntax { .. }
            | Self::MissingProperty { .. }
            | Self::PropertyNotUnsigned { .. }
            | Self::PropertyOddList { .. }
            | Self::ParseSchema { .. }
            | Self::MissingSchemaColumns { .. } => CoreErrorKind::InvalidData,
            Self::MissingPropertiesFile { .. } => CoreErrorKind::NotFound,
            Self::ReadSchema { source, .. } | Self::Store { source } => source.kind(),
            Self::Shared { source } => source.kind(),
            Self::Core { source } => source.kind(),
        }
    }
}

impl From<DataFusionError> for HatsError {
    #[track_caller]
    fn from(error: DataFusionError) -> Self {
        Self::Core {
            source: Box::new(error.into()),
        }
    }
}

impl From<HatsError> for DataFusionError {
    fn from(error: HatsError) -> Self {
        CoreError::from(error).into()
    }
}

#[cfg(test)]
#[path = "error_tests.rs"]
mod tests;

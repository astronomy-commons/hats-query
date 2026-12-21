//! Errors of the storage system.

use crate::{CoreError, CoreErrorKind};
use datafusion::error::DataFusionError;
use datafusion::object_store;
use datafusion::object_store::path::Path;
use snafu::Snafu;
use std::path::PathBuf;

/// Failure to mount a source or to read from it.
#[derive(Debug, Snafu)]
#[snafu(visibility(pub(crate)))]
#[non_exhaustive]
pub enum StoreError {
    /// Two mounts at the same path.
    #[snafu(display("Duplicate mount path '/{path}'"))]
    DuplicateMount {
        path: Path,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Local source path which is not valid UTF-8.
    #[snafu(display("Mount source '{}' is not valid UTF-8", path.display()))]
    NonUtf8Source {
        path: PathBuf,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Remote source, only local directories are supported for now.
    #[snafu(display("Mount source '{url}' is not supported yet, only local directories are"))]
    RemoteSource {
        url: String,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Failure to open the store of a source.
    #[snafu(display("Cannot open mount source '{root}'"))]
    OpenSource {
        root: String,
        // Boxed, like other large sources, to keep errors which hold StoreError small
        #[snafu(source(from(opendal::Error, Box::new)))]
        source: Box<opendal::Error>,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Store URL which DataFusion doesn't accept.
    #[snafu(display("Invalid store URL '{url}'"))]
    StoreUrl {
        url: String,
        #[snafu(source(from(DataFusionError, Box::new)))]
        source: Box<DataFusionError>,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Server path outside of all mounts.
    #[snafu(display("No mount found for path '{path}'"))]
    NoMount {
        path: Path,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Failure to read an object.
    #[snafu(display("Cannot read '{url}'"))]
    Read {
        url: String,
        #[snafu(source(from(object_store::Error, Box::new)))]
        source: Box<object_store::Error>,
        #[snafu(implicit)]
        location: snafu::Location,
    },
}

impl StoreError {
    /// Category of the error.
    pub fn kind(&self) -> CoreErrorKind {
        match self {
            Self::DuplicateMount { .. }
            | Self::NonUtf8Source { .. }
            | Self::OpenSource { .. }
            | Self::NoMount { .. } => CoreErrorKind::InvalidData,
            Self::RemoteSource { .. } => CoreErrorKind::NotSupported,
            Self::StoreUrl { .. } => CoreErrorKind::Internal,
            Self::Read { source, .. } => match source.as_ref() {
                object_store::Error::NotFound { .. } => CoreErrorKind::NotFound,
                _ => CoreErrorKind::Io,
            },
        }
    }
}

impl From<StoreError> for DataFusionError {
    fn from(error: StoreError) -> Self {
        CoreError::from(error).into()
    }
}

#[cfg(test)]
#[path = "error_tests.rs"]
mod tests;

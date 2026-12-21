//! Errors of the Python bindings, and their Python exceptions.

use datafusion::arrow::error::ArrowError;
use datafusion::error::DataFusionError;
use hats_query_core::arrow_votable::VoError;
use hats_query_core::{CoreError, CoreErrorKind};
use pyo3::PyErr;
use pyo3::exceptions::{
    PyFileNotFoundError, PyMemoryError, PyNotImplementedError, PyOSError, PyRuntimeError,
    PyValueError,
};
use snafu::Snafu;

/// Result with [PythonError] as the default error type.
pub(crate) type PythonResult<T, E = PythonError> = Result<T, E>;

/// Error of the Python bindings, raised as the closest Python exception.
#[derive(Debug, Snafu)]
#[snafu(visibility(pub(crate)))]
pub(crate) enum PythonError {
    /// Error of the core library, transparent.
    #[snafu(transparent)]
    Core { source: CoreError },
    /// Invalid argument, e.g. a mount or a table.
    #[snafu(display("Invalid {argument} '{name}': {message}"))]
    InvalidArgument {
        argument: &'static str,
        name: String,
        message: String,
    },
    /// Output format other than the supported ones.
    #[snafu(display("Unknown format '{format}', expected 'arrow' or 'votable'"))]
    UnknownFormat { format: String },
}

impl From<DataFusionError> for PythonError {
    #[track_caller]
    fn from(error: DataFusionError) -> Self {
        CoreError::from(error).into()
    }
}

impl From<VoError> for PythonError {
    fn from(error: VoError) -> Self {
        CoreError::from(error).into()
    }
}

impl From<ArrowError> for PythonError {
    #[track_caller]
    fn from(error: ArrowError) -> Self {
        DataFusionError::from(error).into()
    }
}

impl From<PythonError> for PyErr {
    /// The closest Python exception, with the message of the error and all its causes.
    fn from(error: PythonError) -> Self {
        match error {
            PythonError::Core { source } => {
                let message = source.report().to_string();
                match source.kind() {
                    CoreErrorKind::InvalidInput | CoreErrorKind::InvalidData => {
                        PyValueError::new_err(message)
                    }
                    CoreErrorKind::NotSupported => PyNotImplementedError::new_err(message),
                    CoreErrorKind::NotFound => PyFileNotFoundError::new_err(message),
                    CoreErrorKind::Io => PyOSError::new_err(message),
                    CoreErrorKind::ResourcesExhausted => PyMemoryError::new_err(message),
                    _ => PyRuntimeError::new_err(message),
                }
            }
            error @ (PythonError::InvalidArgument { .. } | PythonError::UnknownFormat { .. }) => {
                PyValueError::new_err(error.to_string())
            }
        }
    }
}

//! Errors of the crate: [CoreError], what its public API returns, and [CoreErrorKind], their
//! category.

use crate::EngineError;
use crate::arrow_votable::VoError;
use crate::hats::HatsError;
use crate::store::StoreError;
use crate::tap::TapError;
use datafusion::arrow::error::ArrowError;
use datafusion::error::DataFusionError;
use datafusion::object_store;
use snafu::{GenerateImplicitData, Location};
use std::fmt;
use std::sync::Arc;

/// Result with [CoreError] as the default error type.
pub type CoreResult<T, E = CoreError> = Result<T, E>;

/// Error of the crate: a chain of contexts ending with the error of a module or of DataFusion.
///
/// Each error in the chain shows only its own message, show the whole chain with
/// [CoreError::report].
///
/// It converts to and from [DataFusionError]: it travels through DataFusion as
/// [DataFusionError::External], and comes back as itself.
#[derive(Debug)]
#[non_exhaustive]
pub enum CoreError {
    /// Description of what failed, given by DataFusion as [DataFusionError::Context].
    Context {
        /// What failed.
        message: String,
        /// Why it failed.
        source: Box<CoreError>,
        /// Where it became a [CoreError].
        location: Location,
    },
    /// Error of DataFusion, or of a third-party code running inside it, without its wrappers.
    ///
    /// It shows the message DataFusion gives, which includes the message of its source, so it
    /// ends the chain.
    DataFusion {
        /// Error as DataFusion gives it.
        source: DataFusionError,
        /// Where it became a [CoreError].
        location: Location,
    },
    /// Error of the storage system, transparent.
    Store {
        /// The error itself.
        source: StoreError,
    },
    /// Error of HATS catalogs and collections, transparent.
    Hats {
        /// The error itself.
        source: HatsError,
    },
    /// Error of the conversion to VOTable, transparent.
    Vo {
        /// The error itself.
        source: VoError,
    },
    /// Error of the TAP tables, transparent.
    Tap {
        /// The error itself.
        source: TapError,
    },
    /// Error of the engine setting up its session, transparent.
    Engine {
        /// The error itself.
        source: EngineError,
    },
}

impl CoreError {
    /// Category of the error, the same for all its contexts.
    pub fn kind(&self) -> CoreErrorKind {
        match self {
            Self::Context { source, .. } => source.kind(),
            Self::DataFusion { source, .. } => datafusion_kind(source),
            Self::Store { source } => source.kind(),
            Self::Hats { source } => source.kind(),
            Self::Vo { source } => source.kind(),
            Self::Tap { source } => source.kind(),
            Self::Engine { source } => source.kind(),
        }
    }

    /// Message of the error with all its causes, for users and logs, see [CoreErrorReport].
    pub fn report(&self) -> CoreErrorReport<'_> {
        CoreErrorReport(self)
    }

    /// Error of `error`, unwrapping its contexts and errors of the crate it carries.
    fn from_datafusion(error: DataFusionError, location: Location) -> Self {
        let source = match error {
            DataFusionError::Context(message, inner) => {
                return Self::Context {
                    message,
                    source: Box::new(Self::from_datafusion(*inner, location)),
                    location,
                };
            }
            // Diagnostic shows the message of its error, it adds details for SQL editors
            DataFusionError::Diagnostic(_, inner) => {
                return Self::from_datafusion(*inner, location);
            }
            DataFusionError::Shared(inner) => match Arc::try_unwrap(inner) {
                Ok(inner) => return Self::from_datafusion(inner, location),
                Err(inner) => DataFusionError::Shared(inner),
            },
            DataFusionError::External(external) => match external.downcast::<Self>() {
                Ok(error) => return *error,
                Err(external) => DataFusionError::External(external),
            },
            error => error,
        };
        Self::DataFusion { source, location }
    }
}

/// Single-line message of a [CoreError], or an error wrapping it, and its causes,
/// "outer: inner: root".
///
/// A message ending with the message of its cause, as some third-party errors give, is shown
/// without it, so no message repeats.
pub struct CoreErrorReport<'a>(&'a (dyn std::error::Error + 'static));

impl<'a> CoreErrorReport<'a> {
    /// Report of `error`, e.g. of an error of another crate with a [CoreError] source.
    pub fn new(error: &'a (dyn std::error::Error + 'static)) -> Self {
        Self(error)
    }
}

impl fmt::Display for CoreErrorReport<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let messages: Vec<String> = std::iter::successors(Some(self.0), |error| error.source())
            .map(|error| error.to_string())
            .collect();
        let own_messages = messages.iter().enumerate().filter_map(|(i, message)| {
            let own = match messages.get(i + 1) {
                Some(cause) => message
                    .strip_suffix(cause.as_str())
                    .map_or(message.as_str(), |own| own.trim_end_matches([':', ' '])),
                None => message.as_str(),
            };
            (!own.is_empty()).then_some(own)
        });
        for (i, message) in own_messages.enumerate() {
            if i > 0 {
                f.write_str(": ")?;
            }
            f.write_str(message)?;
        }
        Ok(())
    }
}

/// Category of a [CoreError], telling what went wrong rather than where.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CoreErrorKind {
    /// Invalid user input: a query, parameters, or a value the query computes, like division by
    /// zero.
    InvalidInput,
    /// Valid user input, which is not supported.
    NotSupported,
    /// Missing file or object.
    NotFound,
    /// Invalid catalog data or configuration.
    InvalidData,
    /// Failure to read or write data, other than [CoreErrorKind::NotFound].
    Io,
    /// Exhausted memory or another resource limit.
    ResourcesExhausted,
    /// Bug or another unexpected failure.
    Internal,
}

/// Category of a DataFusion error, looking through its wrappers.
fn datafusion_kind(error: &DataFusionError) -> CoreErrorKind {
    match error {
        DataFusionError::Context(_, inner) | DataFusionError::Diagnostic(_, inner) => {
            datafusion_kind(inner)
        }
        DataFusionError::Shared(inner) => datafusion_kind(inner),
        // Collection shows the message of its first error
        DataFusionError::Collection(errors) => errors
            .first()
            .map_or(CoreErrorKind::Internal, datafusion_kind),
        DataFusionError::External(error) => external_kind(error.as_ref()),
        DataFusionError::SQL(..) | DataFusionError::Plan(_) | DataFusionError::SchemaError(..) => {
            CoreErrorKind::InvalidInput
        }
        DataFusionError::ArrowError(error, _) => arrow_kind(error),
        DataFusionError::NotImplemented(_) => CoreErrorKind::NotSupported,
        DataFusionError::Configuration(_) | DataFusionError::ParquetError(_) => {
            CoreErrorKind::InvalidData
        }
        DataFusionError::ObjectStore(error) => match error.as_ref() {
            object_store::Error::NotFound { .. } => CoreErrorKind::NotFound,
            _ => CoreErrorKind::Io,
        },
        DataFusionError::IoError(error) => io_kind(error),
        DataFusionError::ResourcesExhausted(_) => CoreErrorKind::ResourcesExhausted,
        _ => CoreErrorKind::Internal,
    }
}

/// Category of an Arrow error, most of them come from computing the query values.
fn arrow_kind(error: &ArrowError) -> CoreErrorKind {
    match error {
        ArrowError::CastError(_)
        | ArrowError::ParseError(_)
        | ArrowError::SchemaError(_)
        | ArrowError::ComputeError(_)
        | ArrowError::DivideByZero
        | ArrowError::ArithmeticOverflow(_)
        | ArrowError::InvalidArgumentError(_) => CoreErrorKind::InvalidInput,
        ArrowError::NotYetImplemented(_) => CoreErrorKind::NotSupported,
        ArrowError::CsvError(_)
        | ArrowError::JsonError(_)
        | ArrowError::AvroError(_)
        | ArrowError::IpcError(_)
        | ArrowError::ParquetError(_) => CoreErrorKind::InvalidData,
        ArrowError::IoError(_, error) => io_kind(error),
        ArrowError::MemoryError(_) => CoreErrorKind::ResourcesExhausted,
        ArrowError::ExternalError(error) => external_kind(error.as_ref()),
        _ => CoreErrorKind::Internal,
    }
}

/// Category of a boxed error, [CoreErrorKind::Internal] unless it is a [CoreError] or a DataFusion
/// error.
fn external_kind(error: &(dyn std::error::Error + Send + Sync + 'static)) -> CoreErrorKind {
    if let Some(error) = error.downcast_ref::<CoreError>() {
        error.kind()
    } else if let Some(error) = error.downcast_ref::<DataFusionError>() {
        datafusion_kind(error)
    } else {
        CoreErrorKind::Internal
    }
}

/// Category of an I/O error.
fn io_kind(error: &std::io::Error) -> CoreErrorKind {
    match error.kind() {
        std::io::ErrorKind::NotFound => CoreErrorKind::NotFound,
        _ => CoreErrorKind::Io,
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Context { message, .. } => f.write_str(message),
            Self::DataFusion { source, .. } => source.fmt(f),
            Self::Store { source } => source.fmt(f),
            Self::Hats { source } => source.fmt(f),
            Self::Vo { source } => source.fmt(f),
            Self::Tap { source } => source.fmt(f),
            Self::Engine { source } => source.fmt(f),
        }
    }
}

impl std::error::Error for CoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Context { source, .. } => Some(source.as_ref()),
            Self::DataFusion { .. } => None,
            Self::Store { source } => source.source(),
            Self::Hats { source } => source.source(),
            Self::Vo { source } => source.source(),
            Self::Tap { source } => source.source(),
            Self::Engine { source } => source.source(),
        }
    }
}

impl From<EngineError> for CoreError {
    fn from(source: EngineError) -> Self {
        Self::Engine { source }
    }
}

impl From<VoError> for CoreError {
    fn from(source: VoError) -> Self {
        Self::Vo { source }
    }
}

impl From<TapError> for CoreError {
    fn from(source: TapError) -> Self {
        Self::Tap { source }
    }
}

impl From<StoreError> for CoreError {
    fn from(source: StoreError) -> Self {
        Self::Store { source }
    }
}

impl From<HatsError> for CoreError {
    fn from(source: HatsError) -> Self {
        Self::Hats { source }
    }
}

impl From<DataFusionError> for CoreError {
    /// Unwraps contexts and errors of the crate carried by DataFusion, recording the caller
    /// location, e.g. of `?`.
    #[track_caller]
    fn from(error: DataFusionError) -> Self {
        Self::from_datafusion(error, Location::generate())
    }
}

impl From<CoreError> for DataFusionError {
    /// Turns contexts to [DataFusionError::Context], unwraps DataFusion errors, wraps others as
    /// [DataFusionError::External].
    fn from(error: CoreError) -> Self {
        match error {
            CoreError::Context {
                message, source, ..
            } => DataFusionError::Context(message, Box::new((*source).into())),
            CoreError::DataFusion { source, .. } => source,
            error => DataFusionError::External(Box::new(error)),
        }
    }
}

#[cfg(test)]
#[path = "error_tests.rs"]
mod tests;

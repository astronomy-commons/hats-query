//! Conversion of Arrow data to VOTable.

mod array;
mod conversion;
mod data_type;
mod error;
mod field;
mod record_batch;

pub use conversion::write_votable;
pub use error::{VoConversionError, VoError};
pub(crate) use field::ArrowFieldVoExt;

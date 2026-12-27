mod catalog;
pub(crate) mod error;
mod properties;
mod table_provider;

pub use catalog::Hats;
pub use error::HatsError;
pub use table_provider::HatsTableProvider;

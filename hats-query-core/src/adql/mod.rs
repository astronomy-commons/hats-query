//! Tools for ADQL support.

mod common;
mod context;
mod dialect;
mod identifier;
mod math;
mod register;
mod renamed;
mod top;
mod version;

use common::ADQL_UDF_PREFIX;
pub use context::AdqlContext;
pub(crate) use identifier::{delimit_if_needed, is_regular_identifier, schema_of};
pub use register::register_adql;
pub use version::AdqlVersion;

//! Tools for ADQL support.

mod common;
mod context;
mod dialect;
mod features;
mod functions;
mod identifier;
mod keywords;
mod lower;
mod math;
mod options;
mod parser;
mod register;
mod renamed;
#[cfg(test)]
mod test_utils;
mod version;

use common::ADQL_UDF_PREFIX;
pub use context::AdqlContext;
pub use features::{AdqlFeature, AdqlFeatures};
pub(crate) use identifier::{
    delimit_if_needed, fold_regular_identifier, is_regular_identifier, schema_of,
};
pub use options::{AdqlLimits, AdqlOptions, FunctionPrefix};
pub use register::register_adql;
pub use version::AdqlVersion;

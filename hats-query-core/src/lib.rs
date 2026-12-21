//! Common code of the hats-query server and its Python bindings.

pub mod adql;
pub mod arrow_votable;
mod common;
pub mod configuration;
pub mod dali;
mod engine;
mod error;
pub mod hats;
pub mod store;
pub mod tables;
pub mod tap;
#[cfg(test)]
mod tests;

pub use engine::{Engine, EngineError};
pub use error::{CoreError, CoreErrorKind, CoreErrorReport, CoreResult};

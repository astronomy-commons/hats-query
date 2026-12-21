//! Options of ADQL parsing.

use super::version::AdqlVersion;

/// What is allowed in ADQL queries.
#[derive(Debug, Clone, Copy, Default)]
pub struct AdqlOptions {
    pub version: AdqlVersion,
}

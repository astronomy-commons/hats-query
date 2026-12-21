//! Versions of the ADQL standard.

use std::fmt;

/// Version of the ADQL standard, which defines the grammar and the reserved words of a query.
///
/// Versions are ordered, so a feature is available if `version >= AdqlVersion::V2_1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum AdqlVersion {
    /// [ADQL 2.0](https://www.ivoa.net/documents/cover/ADQL-20081030.html) with its errata, as
    /// listed in ADQL 2.1 Appendix C.1
    V2_0,
    /// [ADQL 2.1](https://www.ivoa.net/Documents/ADQL/20231215/index.html)
    #[default]
    V2_1,
}

impl fmt::Display for AdqlVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::V2_0 => "ADQL 2.0",
            Self::V2_1 => "ADQL 2.1",
        })
    }
}

//! Versions of the ADQL standard.

use std::fmt;

/// Defines [`AdqlVersion`] with [`AdqlVersion::ALL`], so the list can't miss a version.
macro_rules! adql_versions {
    ($($(#[$attr:meta])* $version:ident => $name:literal,)+) => {
        /// Version of the ADQL standard, which defines the grammar and the reserved words of a
        /// query.
        ///
        /// Versions are ordered, so a feature is available if `version >= AdqlVersion::V2_1`.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum AdqlVersion {
            $($(#[$attr])* $version,)+
        }

        impl AdqlVersion {
            /// All versions from the oldest one.
            pub const ALL: &[Self] = &[$(Self::$version),+];

            /// The name of the version, like "ADQL 2.1".
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$version => $name,)+
                }
            }
        }
    };
}

adql_versions! {
    /// [ADQL 2.0](https://www.ivoa.net/documents/cover/ADQL-20081030.html) with its errata, as
    /// listed in ADQL 2.1 Appendix C.1
    V2_0 => "ADQL 2.0",
    /// [ADQL 2.1](https://www.ivoa.net/Documents/ADQL/20231215/index.html)
    V2_1 => "ADQL 2.1",
}

impl fmt::Display for AdqlVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

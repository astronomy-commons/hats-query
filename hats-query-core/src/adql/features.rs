//! Optional features of ADQL, see ADQL 2.1 Section 4.
//!
//! A service declares the features it supports in its capabilities, and the parser rejects queries
//! with other ones.

use crate::adql::keywords::reserved_since;
use crate::adql::version::AdqlVersion;

/// Defines [`AdqlFeature`], so its names, types and the list of all features can't diverge.
macro_rules! adql_features {
    ($($feature:ident => $type:ident $name:literal since $since:ident,)+) => {
        /// An optional feature of ADQL.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum AdqlFeature {
            $($feature,)+
        }

        impl AdqlFeature {
            pub const ALL: &[Self] = &[$(Self::$feature),+];

            /// The name of the feature in the service capabilities.
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$feature => $name,)+
                }
            }

            /// The IVOID of the type of the feature in the service capabilities, see ADQL 2.1
            /// Section 4.1.
            pub const fn type_ivoid(self) -> &'static str {
                match self {
                    $(Self::$feature => FeatureType::$type.ivoid(),)+
                }
            }

            /// The first version of ADQL which has the feature.
            pub const fn since(self) -> AdqlVersion {
                match self {
                    $(Self::$feature => AdqlVersion::$since,)+
                }
            }
        }
    };
}

adql_features! {
    // ADQL 2.1 Section 4.2, TAPRegExt declares them for ADQL 2.0 too, see ADQL 2.1 Section 4.2.2
    Area => Geometry "AREA" since V2_0,
    Box => Geometry "BOX" since V2_0,
    Centroid => Geometry "CENTROID" since V2_0,
    Circle => Geometry "CIRCLE" since V2_0,
    Contains => Geometry "CONTAINS" since V2_0,
    Coord1 => Geometry "COORD1" since V2_0,
    Coord2 => Geometry "COORD2" since V2_0,
    Coordsys => Geometry "COORDSYS" since V2_0,
    Distance => Geometry "DISTANCE" since V2_0,
    Intersects => Geometry "INTERSECTS" since V2_0,
    Point => Geometry "POINT" since V2_0,
    Polygon => Geometry "POLYGON" since V2_0,
    Region => Geometry "REGION" since V2_0,
    // ADQL 2.1 Section 4.4
    Lower => String "LOWER" since V2_1,
    Upper => String "UPPER" since V2_1,
    Ilike => String "ILIKE" since V2_1,
    // ADQL 2.1 Section 4.5
    With => CommonTable "WITH" since V2_1,
    // ADQL 2.1 Section 4.6
    Union => Sets "UNION" since V2_1,
    Except => Sets "EXCEPT" since V2_1,
    Intersect => Sets "INTERSECT" since V2_1,
    // ADQL 2.1 Section 4.7
    Cast => Type "CAST" since V2_1,
    // ADQL 2.1 Section 4.8
    Coalesce => Conditional "COALESCE" since V2_1,
    // ADQL 2.1 Section 4.9
    InUnit => Unit "IN_UNIT" since V2_1,
    // ADQL 2.1 Section 4.10
    Offset => Cardinality "OFFSET" since V2_1,
}

/// A group of features with the same type in the service capabilities.
#[derive(Clone, Copy)]
enum FeatureType {
    Geometry,
    String,
    CommonTable,
    Sets,
    Type,
    Conditional,
    Unit,
    Cardinality,
}

impl FeatureType {
    /// IVOIDs are in lower case, as ADQL 2.1 Section 4.1 requires.
    const fn ivoid(self) -> &'static str {
        match self {
            // Without the hyphen, see ADQL 2.1 Section 4.2.2
            Self::Geometry => "ivo://ivoa.net/std/tapregext#features-adqlgeo",
            Self::String => "ivo://ivoa.net/std/tapregext#features-adql-string",
            Self::CommonTable => "ivo://ivoa.net/std/tapregext#features-adql-common-table",
            Self::Sets => "ivo://ivoa.net/std/tapregext#features-adql-sets",
            Self::Type => "ivo://ivoa.net/std/tapregext#features-adql-type",
            Self::Conditional => "ivo://ivoa.net/std/tapregext#features-adql-conditional",
            Self::Unit => "ivo://ivoa.net/std/tapregext#features-adql-unit",
            Self::Cardinality => "ivo://ivoa.net/std/tapregext#features-adql-offset",
        }
    }
}

// Names of features are reserved, so they are never names in queries of their versions, which
// lets the parser find the features which are keywords by their names
const _: () = {
    let mut i = 0;
    while i < AdqlFeature::ALL.len() {
        let feature = AdqlFeature::ALL[i];
        match reserved_since(feature.name()) {
            Some(since) => assert!(since as u8 <= feature.since() as u8),
            None => panic!("the name of the feature is not reserved"),
        }
        i += 1;
    }
};

/// A set of optional features.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct AdqlFeatures(u32);

/// Names of the features in the set.
impl std::fmt::Debug for AdqlFeatures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let features = AdqlFeature::ALL
            .iter()
            .filter(|&&feature| self.contains(feature));
        f.debug_set()
            .entries(features.map(|feature| feature.name()))
            .finish()
    }
}

const _: () = assert!(AdqlFeature::ALL.len() <= u32::BITS as usize);

impl AdqlFeatures {
    pub const NONE: Self = Self(0);
    pub const ALL: Self = Self::of(AdqlFeature::ALL);

    pub const fn of(features: &[AdqlFeature]) -> Self {
        let mut set = Self::NONE;
        let mut i = 0;
        while i < features.len() {
            set = set.with(features[i]);
            i += 1;
        }
        set
    }

    pub const fn with(self, feature: AdqlFeature) -> Self {
        Self(self.0 | Self::bit(feature))
    }

    pub const fn without(self, feature: AdqlFeature) -> Self {
        Self(self.0 & !Self::bit(feature))
    }

    pub const fn contains(self, feature: AdqlFeature) -> bool {
        self.0 & Self::bit(feature) != 0
    }

    const fn bit(feature: AdqlFeature) -> u32 {
        1 << feature as u32
    }
}

#[cfg(test)]
#[path = "features_tests.rs"]
mod tests;

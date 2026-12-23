//! Functions defined by the ADQL standard, which are called as usual functions.
//!
//! The parser checks their arguments and [`register_adql`](crate::adql::register_adql) registers their
//! implementations, both match on [`StandardFunction`], so a new function can't be missed by any of
//! them. COUNT, the other set functions and CAST have their own syntax and are not here.

use crate::adql::features::AdqlFeature;
use crate::adql::keywords::reserved_since;
use crate::adql::version::AdqlVersion;

/// Defines [`StandardFunction`], so its name, version and the list of all functions can't diverge.
macro_rules! standard_functions {
    ($($function:ident => $name:literal since $since:ident,)+) => {
        /// A function defined by the standard.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(super) enum StandardFunction {
            $($function,)+
        }

        impl StandardFunction {
            pub(super) const ALL: &[Self] = &[$(Self::$function),+];

            /// The name in upper case.
            pub(super) const fn name(self) -> &'static str {
                match self {
                    $(Self::$function => $name,)+
                }
            }

            /// The first version of ADQL which has the function.
            pub(super) const fn since(self) -> AdqlVersion {
                match self {
                    $(Self::$function => AdqlVersion::$since,)+
                }
            }

            /// Finds the function by its name in upper case.
            pub(super) fn find(name: &str) -> Option<Self> {
                match name {
                    $($name => Some(Self::$function),)+
                    _ => None,
                }
            }
        }
    };
}

standard_functions! {
    // Mathematical functions, ADQL 2.1 Section 2.3
    Abs => "ABS" since V2_0,
    Acos => "ACOS" since V2_0,
    Asin => "ASIN" since V2_0,
    Atan => "ATAN" since V2_0,
    Atan2 => "ATAN2" since V2_0,
    Ceiling => "CEILING" since V2_0,
    Cos => "COS" since V2_0,
    Cot => "COT" since V2_0,
    Degrees => "DEGREES" since V2_0,
    Exp => "EXP" since V2_0,
    Floor => "FLOOR" since V2_0,
    Log => "LOG" since V2_0,
    Log10 => "LOG10" since V2_0,
    Mod => "MOD" since V2_0,
    Pi => "PI" since V2_0,
    Power => "POWER" since V2_0,
    Radians => "RADIANS" since V2_0,
    Rand => "RAND" since V2_0,
    Round => "ROUND" since V2_0,
    Sin => "SIN" since V2_0,
    Sqrt => "SQRT" since V2_0,
    Tan => "TAN" since V2_0,
    Truncate => "TRUNCATE" since V2_0,
    // Geometrical functions, ADQL 2.1 Section 4.2
    Area => "AREA" since V2_0,
    Box => "BOX" since V2_0,
    Centroid => "CENTROID" since V2_0,
    Circle => "CIRCLE" since V2_0,
    Contains => "CONTAINS" since V2_0,
    Coord1 => "COORD1" since V2_0,
    Coord2 => "COORD2" since V2_0,
    Coordsys => "COORDSYS" since V2_0,
    Distance => "DISTANCE" since V2_0,
    Intersects => "INTERSECTS" since V2_0,
    Point => "POINT" since V2_0,
    Polygon => "POLYGON" since V2_0,
    Region => "REGION" since V2_0,
    // Conditional functions, ADQL 2.1 Section 4.8
    Coalesce => "COALESCE" since V2_1,
    // Unit operations, ADQL 2.1 Section 4.9
    InUnit => "IN_UNIT" since V2_1,
    // String functions, ADQL 2.1 Section 4.4
    Lower => "LOWER" since V2_1,
    Upper => "UPPER" since V2_1,
}

impl StandardFunction {
    /// The optional feature of the function, `None` if every service has it.
    pub(super) const fn feature(self) -> Option<AdqlFeature> {
        use AdqlFeature as A;
        use StandardFunction as F;

        Some(match self {
            F::Abs
            | F::Acos
            | F::Asin
            | F::Atan
            | F::Atan2
            | F::Ceiling
            | F::Cos
            | F::Cot
            | F::Degrees
            | F::Exp
            | F::Floor
            | F::Log
            | F::Log10
            | F::Mod
            | F::Pi
            | F::Power
            | F::Radians
            | F::Rand
            | F::Round
            | F::Sin
            | F::Sqrt
            | F::Tan
            | F::Truncate => return None,
            F::Area => A::Area,
            F::Box => A::Box,
            F::Centroid => A::Centroid,
            F::Circle => A::Circle,
            F::Contains => A::Contains,
            F::Coord1 => A::Coord1,
            F::Coord2 => A::Coord2,
            F::Coordsys => A::Coordsys,
            F::Distance => A::Distance,
            F::Intersects => A::Intersects,
            F::Point => A::Point,
            F::Polygon => A::Polygon,
            F::Region => A::Region,
            F::Coalesce => A::Coalesce,
            F::InUnit => A::InUnit,
            F::Lower => A::Lower,
            F::Upper => A::Upper,
        })
    }
}

// Names of the functions are reserved in the versions of ADQL which have them, so they are never
// names of anything else there, but ADQL 2.0 has COT without reserving it. A function of an
// optional feature has the name and the version of the feature.
const _: () = {
    let mut i = 0;
    while i < StandardFunction::ALL.len() {
        let function = StandardFunction::ALL[i];
        match reserved_since(function.name()) {
            Some(since) => assert!(
                since as u8 <= function.since() as u8 || matches!(function, StandardFunction::Cot)
            ),
            None => panic!("the name of the function is not reserved"),
        }
        if let Some(feature) = function.feature() {
            assert!(function.name().eq_ignore_ascii_case(feature.name()));
            assert!(function.since() as u8 == feature.since() as u8);
        }
        i += 1;
    }
};

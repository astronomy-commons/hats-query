//! Implementations of ADQL functions in DataFusion.

use crate::adql::features::AdqlFeatures;
use crate::adql::functions::StandardFunction;
use crate::adql::identifier::fold_regular_identifier;
use crate::adql::math;
use crate::adql::renamed::Renamed;
use datafusion::functions::math as datafusion_math;
use datafusion::logical_expr::ScalarUDF;
use datafusion::prelude::*;
use std::sync::Arc;

/// How a function of the standard is implemented.
enum Implementation {
    /// DataFusion's function of the same name, which does what the standard says
    BuiltIn,
    /// A function registered under the name of the standard one
    Udf(fn() -> Arc<ScalarUDF>),
    /// Not implemented, so a query with it can't be planned
    Missing,
}

impl Implementation {
    const fn of(function: StandardFunction) -> Self {
        use Implementation::{BuiltIn, Missing, Udf};
        use StandardFunction as F;

        match function {
            F::Abs
            | F::Acos
            | F::Asin
            | F::Atan
            | F::Atan2
            | F::Cos
            | F::Cot
            | F::Degrees
            | F::Exp
            | F::Floor
            | F::Log10
            | F::Pi
            | F::Power
            | F::Radians
            | F::Round
            | F::Sin
            | F::Sqrt
            | F::Tan
            | F::Coalesce
            | F::Lower
            | F::Upper => BuiltIn,
            F::Ceiling => Udf(datafusion_math::ceil),
            F::Log => Udf(datafusion_math::ln),
            F::Mod => Udf(math::modulo),
            F::Rand => Udf(math::rand),
            F::Truncate => Udf(datafusion_math::round),
            F::Area
            | F::Box
            | F::Centroid
            | F::Circle
            | F::Contains
            | F::Coord1
            | F::Coord2
            | F::Coordsys
            | F::Distance
            | F::Intersects
            | F::Point
            | F::Polygon
            | F::Region
            | F::InUnit => Missing,
        }
    }
}

/// Optional features of ADQL which [`register_adql`] implements, all but functions which are
/// missing. DataFusion implements the syntax of the other features.
pub const IMPLEMENTED_FEATURES: AdqlFeatures = {
    let mut features = AdqlFeatures::ALL;
    let mut i = 0;
    while i < StandardFunction::ALL.len() {
        let function = StandardFunction::ALL[i];
        if let (Some(feature), Implementation::Missing) =
            (function.feature(), Implementation::of(function))
        {
            features = features.without(feature);
        }
        i += 1;
    }
    features
};

/// Registers the implementations of ADQL functions in the session context.
///
/// Names of functions are regular identifiers, so they are registered in lower case, as DataFusion
/// looks for them. A function which is not implemented is deregistered, so a DataFusion's function
/// of the same name, like CONTAINS for strings, can't be called instead.
pub fn register_adql(ctx: &SessionContext) {
    // ADQL has none of them, the parser rejects them anyway
    for udf in datafusion_math::functions() {
        if StandardFunction::find(&udf.name().to_ascii_uppercase()).is_none() {
            ctx.deregister_udf(udf.name());
        }
    }
    for &function in StandardFunction::ALL {
        let name = fold_regular_identifier(function.name());
        match Implementation::of(function) {
            Implementation::BuiltIn => {}
            Implementation::Udf(udf) => {
                ctx.register_udf(Renamed::new(name, udf()).into());
            }
            Implementation::Missing => {
                ctx.deregister_udf(&name);
            }
        }
    }
}

#[cfg(test)]
#[path = "register_tests.rs"]
mod tests;

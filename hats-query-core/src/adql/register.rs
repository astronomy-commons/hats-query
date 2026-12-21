//! Implementations of ADQL functions in DataFusion.

use crate::adql::features::AdqlFeatures;
use crate::adql::functions::StandardFunction;
use crate::adql::identifier::fold_regular_identifier;
use crate::adql::math;
use crate::adql::renamed::Renamed;
use datafusion::common::types::{NativeType, logical_float64, logical_int32};
use datafusion::functions::math as datafusion_math;
use datafusion::logical_expr::{
    Coercion, ScalarUDF, Signature, TypeSignature, TypeSignatureClass, Volatility,
};
use datafusion::prelude::*;
use std::sync::Arc;

/// How a function of the standard is implemented.
enum Implementation {
    /// DataFusion's function of the same name, which does what the standard says
    BuiltIn,
    /// A function registered under the name of the standard one
    Udf(fn() -> Arc<ScalarUDF>, Arguments),
    /// Not implemented, so a query with it can't be planned
    Missing,
}

/// Types of arguments of a function, which are converted to them.
#[derive(Clone, Copy)]
enum Arguments {
    /// Ones of the implementation
    Any,
    /// Doubles, as mathematical functions of ADQL 2.1 Section 2.3 have
    Doubles(usize),
    /// A double and an optional integer, the number of decimal places
    Rounding,
}

impl Arguments {
    /// The signature of a function with these arguments, `None` for [`Self::Any`].
    ///
    /// Any number is converted to a double and any integer to the 32-bit integer of DataFusion's
    /// `round`.
    fn signature(self, volatility: Volatility) -> Option<Signature> {
        let double = Coercion::new_implicit(
            TypeSignatureClass::Native(logical_float64()),
            vec![TypeSignatureClass::Numeric],
            NativeType::Float64,
        );
        let integer = Coercion::new_implicit(
            TypeSignatureClass::Native(logical_int32()),
            vec![TypeSignatureClass::Integer],
            NativeType::Int32,
        );
        match self {
            Self::Any => None,
            Self::Doubles(0) => Some(Signature::nullary(volatility)),
            Self::Doubles(n) => Some(Signature::coercible(vec![double; n], volatility)),
            Self::Rounding => Some(Signature::one_of(
                vec![
                    TypeSignature::Coercible(vec![double.clone()]),
                    TypeSignature::Coercible(vec![double, integer]),
                ],
                volatility,
            )),
        }
    }
}

impl Implementation {
    const fn of(function: StandardFunction) -> Self {
        use Arguments::{Any, Doubles, Rounding};
        use Implementation::{BuiltIn, Missing, Udf};
        use StandardFunction as F;
        use datafusion_math as df;

        match function {
            F::Abs => Udf(df::abs, Doubles(1)),
            F::Acos => Udf(df::acos, Doubles(1)),
            F::Asin => Udf(df::asin, Doubles(1)),
            F::Atan => Udf(df::atan, Doubles(1)),
            F::Atan2 => Udf(df::atan2, Doubles(2)),
            F::Ceiling => Udf(df::ceil, Doubles(1)),
            F::Cos => Udf(df::cos, Doubles(1)),
            F::Cot => Udf(df::cot, Doubles(1)),
            F::Degrees => Udf(df::degrees, Doubles(1)),
            F::Exp => Udf(df::exp, Doubles(1)),
            F::Floor => Udf(df::floor, Doubles(1)),
            F::Log => Udf(df::ln, Doubles(1)),
            F::Log10 => Udf(df::log10, Doubles(1)),
            F::Mod => Udf(math::modulo, Doubles(2)),
            F::Pi => Udf(df::pi, Doubles(0)),
            F::Power => Udf(df::power, Doubles(2)),
            F::Radians => Udf(df::radians, Doubles(1)),
            F::Rand => Udf(math::rand, Any),
            F::Round => Udf(df::round, Rounding),
            F::Sin => Udf(df::sin, Doubles(1)),
            F::Sqrt => Udf(df::sqrt, Doubles(1)),
            F::Tan => Udf(df::tan, Doubles(1)),
            F::Truncate => Udf(df::round, Rounding),
            F::Coalesce | F::Lower | F::Upper => BuiltIn,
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
            Implementation::Udf(udf, arguments) => {
                let udf = udf();
                let mut renamed = Renamed::new(name, Arc::clone(&udf));
                if let Some(signature) = arguments.signature(udf.signature().volatility) {
                    renamed = renamed.with_signature(signature);
                }
                ctx.register_udf(renamed.into());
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

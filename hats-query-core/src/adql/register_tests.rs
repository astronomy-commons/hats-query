//! Unit tests of [`crate::adql::register`].

use super::*;

/// Functions are registered unless they are not implemented, so DataFusion's functions of the same
/// names can't be called instead.
#[test]
fn implemented_functions_are_registered() {
    let ctx = SessionContext::new();
    register_adql(&ctx);
    let state = ctx.state();
    for &function in StandardFunction::ALL {
        let name = function.name().to_ascii_lowercase();
        let implemented = !matches!(Implementation::of(function), Implementation::Missing);
        assert_eq!(
            state.scalar_functions().contains_key(&name),
            implemented,
            "{name}"
        );
    }
}

/// Functions of the standard are planned if and only if they are implemented, and only optional
/// features which are implemented are allowed.
#[tokio::test]
async fn implemented_functions_are_planned() {
    use crate::adql::test_utils::options;
    use crate::adql::{AdqlContext, AdqlOptions, AdqlVersion};
    use StandardFunction as F;

    let ctx = SessionContext::new();
    register_adql(&ctx);
    ctx.sql("CREATE TABLE t (x DOUBLE, s VARCHAR)")
        .await
        .unwrap();
    for &function in StandardFunction::ALL {
        let call = match function {
            F::Abs => "ABS(x)",
            F::Acos => "ACOS(x)",
            F::Asin => "ASIN(x)",
            F::Atan => "ATAN(x)",
            F::Atan2 => "ATAN2(x, x)",
            F::Ceiling => "CEILING(x)",
            F::Cos => "COS(x)",
            F::Cot => "COT(x)",
            F::Degrees => "DEGREES(x)",
            F::Exp => "EXP(x)",
            F::Floor => "FLOOR(x)",
            F::Log => "LOG(x)",
            F::Log10 => "LOG10(x)",
            F::Mod => "MOD(x, x)",
            F::Pi => "PI()",
            F::Power => "POWER(x, x)",
            F::Radians => "RADIANS(x)",
            F::Rand => "RAND(1)",
            F::Round => "ROUND(x, 1)",
            F::Sin => "SIN(x)",
            F::Sqrt => "SQRT(x)",
            F::Tan => "TAN(x)",
            F::Truncate => "TRUNCATE(x, 1)",
            F::Area => "AREA(CIRCLE(x, x, x))",
            F::Box => "BOX(x, x, x, x)",
            F::Centroid => "CENTROID(CIRCLE(x, x, x))",
            F::Circle => "CIRCLE(x, x, x)",
            F::Contains => "CONTAINS(POINT(x, x), CIRCLE(x, x, x))",
            F::Coord1 => "COORD1(POINT(x, x))",
            F::Coord2 => "COORD2(POINT(x, x))",
            F::Coordsys => "COORDSYS(POINT(x, x))",
            F::Distance => "DISTANCE(x, x, x, x)",
            F::Intersects => "INTERSECTS(CIRCLE(x, x, x), CIRCLE(x, x, x))",
            F::Point => "POINT(x, x)",
            F::Polygon => "POLYGON(x, x, x, x, x, x)",
            F::Region => "REGION('CIRCLE 1 2 3')",
            F::Coalesce => "COALESCE(x, 1)",
            F::InUnit => "IN_UNIT(x, 'deg')",
            F::Lower => "LOWER(s)",
            F::Upper => "UPPER(s)",
        };
        let query = format!("SELECT {call} FROM t");
        let with_all = ctx.adql(&query, options(AdqlVersion::V2_1)).await;
        let implemented = AdqlOptions {
            features: IMPLEMENTED_FEATURES,
            ..options(AdqlVersion::V2_1)
        };
        let with_implemented = ctx.adql(&query, implemented).await;
        if matches!(Implementation::of(function), Implementation::Missing) {
            let err = with_all.unwrap_err().to_string();
            assert!(err.contains("Invalid function"), "{query}: {err}");
            let err = with_implemented.unwrap_err().to_string();
            assert!(err.contains("not supported"), "{query}: {err}");
        } else {
            assert!(with_all.is_ok(), "{query}: {with_all:?}");
            assert!(with_implemented.is_ok(), "{query}: {with_implemented:?}");
        }
    }
}

/// Mathematical functions of ADQL 2.1 Section 2.3 return doubles, whatever the numeric types of
/// their arguments are. They are executed, since DataFusion checks some types only then.
#[tokio::test]
async fn mathematical_functions_return_doubles() {
    use crate::adql::test_utils::options;
    use crate::adql::{AdqlContext, AdqlVersion};
    use datafusion::arrow::datatypes::DataType;
    use datafusion::error::DataFusionError;

    let ctx = SessionContext::new();
    register_adql(&ctx);
    ctx.sql("CREATE TABLE t (i SMALLINT, j INTEGER, k BIGINT, r REAL)")
        .await
        .unwrap();
    ctx.sql("INSERT INTO t VALUES (1, 1, 1, 1)")
        .await
        .unwrap()
        .collect()
        .await
        .unwrap();
    let calls = [
        "ABS({})",
        "ACOS({})",
        "ASIN({})",
        "ATAN({})",
        "ATAN2({}, {})",
        "CEILING({})",
        "COS({})",
        "COT({})",
        "DEGREES({})",
        "EXP({})",
        "FLOOR({})",
        "LOG({})",
        "LOG10({})",
        "MOD({}, {})",
        "POWER({}, {})",
        "RADIANS({})",
        "ROUND({})",
        "ROUND({}, 1)",
        "SIN({})",
        "SQRT({})",
        "TAN({})",
        "TRUNCATE({})",
        "TRUNCATE({}, 1)",
    ];
    let arguments = ["i", "j", "k", "r", "1", "1.5"];
    let queries = calls
        .iter()
        .flat_map(|call| arguments.map(|argument| call.replace("{}", argument)))
        .chain(["PI()", "RAND()", "RAND(1)"].map(str::to_owned))
        .map(|call| format!("SELECT {call} FROM t"));
    let mut wrong = vec![];
    for query in queries {
        let result = async {
            let batches = ctx
                .adql(&query, options(AdqlVersion::V2_1))
                .await?
                .collect()
                .await?;
            Ok::<_, DataFusionError>(batches[0].column(0).data_type().clone())
        }
        .await;
        if !matches!(result, Ok(DataType::Float64)) {
            wrong.push(format!("{query}: {result:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

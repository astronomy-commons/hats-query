//! Unit tests of [`crate::adql::math`].

use datafusion::arrow::array::AsArray;
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::{DataType, Float64Type};
use datafusion::common::Result as DFResult;
use datafusion::execution::context::SessionContext;

/// Runs a single-value query and returns the value as f64
async fn query_f64(ctx: &SessionContext, query: &str) -> DFResult<f64> {
    let batches = ctx.sql(query).await?.collect().await?;
    let column = cast(batches[0].column(0), &DataType::Float64)?;
    Ok(column.as_primitive::<Float64Type>().value(0))
}

async fn check_function_no_args(ctx: &SessionContext, func: &str) -> DFResult<f64> {
    query_f64(ctx, &format!("SELECT {func}()")).await
}

async fn check_function_one_arg(ctx: &SessionContext, func: &str) -> DFResult<f64> {
    query_f64(ctx, &format!("SELECT {func}(2.0)")).await
}

async fn check_function_two_args(ctx: &SessionContext, func: &str) -> DFResult<f64> {
    // TRUNCATE's second argument is an integer, so we use 2 instead of 2.0
    query_f64(ctx, &format!("SELECT {func}(1.0, 2)")).await
}

#[tokio::test]
async fn check_function_exists() {
    let ctx = SessionContext::new();
    crate::adql::register_adql(&ctx);

    let functions_no_args = ["PI", "RAND"];
    for func in functions_no_args {
        assert!(
            check_function_no_args(&ctx, func).await.is_ok(),
            "Function {func} should exist"
        );
    }

    let functions_one_arg = [
        "ABS", "ACOS", "ASIN", "ATAN", "CEILING", "COS", "COT", "DEGREES", "EXP", "FLOOR", "LOG",
        "LOG10", "RADIANS", "RAND", "ROUND", "SIN", "SQRT", "TAN",
    ];
    for func in functions_one_arg {
        assert!(
            check_function_one_arg(&ctx, func).await.is_ok(),
            "Function {func} should exist"
        );
    }

    let functions_two_args = ["ATAN2", "MOD", "POWER", "TRUNCATE"];
    for func in functions_two_args {
        assert!(
            check_function_two_args(&ctx, func).await.is_ok(),
            "Function {func} should exist"
        );
    }
}

#[tokio::test]
async fn check_log_is_natural_log() {
    let ctx = SessionContext::new();
    crate::adql::register_adql(&ctx);

    let log_2_actual = check_function_one_arg(&ctx, "LOG").await.unwrap();
    let ln_2_expected = 2.0f64.ln();
    approx::assert_relative_eq!(log_2_actual, ln_2_expected);
}

//! Mathematical functions of ADQL 2.1 Section 2.3, which DataFusion doesn't have.

use datafusion::arrow::compute::kernels::numeric::rem;
use datafusion::arrow::datatypes::DataType;
use datafusion::common::Result as DFResult;
use datafusion::functions::math;
use datafusion::logical_expr::{
    ColumnarValue, ScalarFunctionArgs, ScalarUDF, ScalarUDFImpl, Signature, TypeSignature,
    Volatility,
};
use datafusion::prelude::*;
use std::sync::Arc;

/// ADQL MOD(x, y): remainder of x / y, defined for doubles only
pub(super) fn modulo() -> Arc<ScalarUDF> {
    Arc::new(create_udf(
        "mod",
        vec![DataType::Float64, DataType::Float64],
        DataType::Float64,
        Volatility::Immutable,
        Arc::new(|args: &[ColumnarValue]| {
            let arrays = ColumnarValue::values_to_arrays(args)?;
            Ok(ColumnarValue::Array(rem(&arrays[0], &arrays[1])?))
        }),
    ))
}

/// ADQL RAND(seed), the seed is ignored
pub(super) fn rand() -> Arc<ScalarUDF> {
    Arc::new(ScalarUDF::from(Rand::new()))
}

#[derive(Debug, PartialEq, Eq, Hash)]
struct Rand {
    signature: Signature,
}

impl Rand {
    fn new() -> Self {
        Self {
            signature: Signature::one_of(
                vec![TypeSignature::Nullary, TypeSignature::Any(1)],
                Volatility::Volatile,
            ),
        }
    }
}

impl ScalarUDFImpl for Rand {
    fn name(&self) -> &str {
        "rand"
    }
    fn signature(&self) -> &Signature {
        &self.signature
    }
    fn return_type(&self, _arg_types: &[DataType]) -> DFResult<DataType> {
        Ok(DataType::Float64)
    }
    fn invoke_with_args(&self, args: ScalarFunctionArgs) -> DFResult<ColumnarValue> {
        math::random().invoke_with_args(ScalarFunctionArgs {
            args: vec![],
            arg_fields: vec![],
            ..args
        })
    }
}

#[cfg(test)]
#[path = "math_tests.rs"]
mod tests;

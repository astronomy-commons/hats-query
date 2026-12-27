use crate::arrow_votable::array::ArrowArrayVoExt as _;
use crate::arrow_votable::error::{NotStorageSnafu, VoConversionErrorKind, VoResult};
use datafusion::arrow::array::{Array, AsArray};
use datafusion::arrow::datatypes::{
    DataType, Float32Type, Float64Type, Int16Type, Int32Type, Int64Type, UInt8Type,
};
use datafusion::arrow::record_batch::RecordBatch;
use votable::impls::VOTableValue;

/// VOTable representation of an Arrow record batch.
pub(super) trait ArrowRecordBatchVoExt {
    /// Returns the rows of this batch as VOTable values, matching the FIELDs of
    /// [crate::arrow_votable::field::ArrowFieldVoExt::vo_field] for the batch schema.
    fn vo_rows(&self) -> VoResult<Vec<Vec<VOTableValue>>>;
}

impl ArrowRecordBatchVoExt for RecordBatch {
    fn vo_rows(&self) -> VoResult<Vec<Vec<VOTableValue>>> {
        let schema = self.schema();
        let names: Vec<_> = schema.fields().iter().map(|field| field.name()).collect();
        let arrays = self
            .columns()
            .iter()
            .zip(&names)
            .map(|(column, name)| column.storage_array().map_err(|e| e.with_column(name)))
            .collect::<VoResult<Vec<_>>>()?;
        (0..self.num_rows())
            .map(|row| {
                arrays
                    .iter()
                    .zip(&names)
                    .map(|(array, name)| {
                        value(array.as_ref(), row).map_err(|e| e.with_column(name))
                    })
                    .collect()
            })
            .collect()
    }
}

/// Converts the value at `i` of a storage array.
fn value(array: &dyn Array, i: usize) -> VoResult<VOTableValue> {
    if array.is_null(i) {
        return Ok(VOTableValue::Null);
    }
    let value = match array.data_type() {
        DataType::Boolean => VOTableValue::Bool(array.as_boolean().value(i)),
        DataType::UInt8 => VOTableValue::Byte(array.as_primitive::<UInt8Type>().value(i)),
        DataType::Int16 => VOTableValue::Short(array.as_primitive::<Int16Type>().value(i)),
        DataType::Int32 => VOTableValue::Int(array.as_primitive::<Int32Type>().value(i)),
        DataType::Int64 => VOTableValue::Long(array.as_primitive::<Int64Type>().value(i)),
        DataType::Float32 => VOTableValue::Float(array.as_primitive::<Float32Type>().value(i)),
        DataType::Float64 => VOTableValue::Double(array.as_primitive::<Float64Type>().value(i)),
        DataType::Utf8 => VOTableValue::String(array.as_string::<i32>().value(i).to_owned()),
        DataType::Binary => VOTableValue::ByteArray(array.as_binary::<i32>().value(i).to_vec()),
        DataType::FixedSizeBinary(_) => {
            VOTableValue::ByteArray(array.as_fixed_size_binary().value(i).to_vec())
        }
        DataType::List(_) => elements(array.as_list::<i32>().value(i).as_ref())?,
        DataType::LargeList(_) => elements(array.as_list::<i64>().value(i).as_ref())?,
        DataType::FixedSizeList(..) => elements(array.as_fixed_size_list().value(i).as_ref())?,
        data_type => {
            return NotStorageSnafu {
                data_type: data_type.clone(),
            }
            .fail();
        }
    };
    Ok(value)
}

/// Converts the elements of an array value, a numeric or boolean storage array.
///
/// Null elements are representable for logical arrays only.
fn elements(array: &dyn Array) -> VoResult<VOTableValue> {
    if let DataType::Boolean = array.data_type() {
        return Ok(VOTableValue::BooleanArray(
            array.as_boolean().iter().collect(),
        ));
    }
    if array.null_count() > 0 {
        return Err(VoConversionErrorKind::NullArrayElement(array.data_type().clone()).into());
    }
    let value = match array.data_type() {
        DataType::UInt8 => {
            VOTableValue::ByteArray(array.as_primitive::<UInt8Type>().values().to_vec())
        }
        DataType::Int16 => {
            VOTableValue::ShortArray(array.as_primitive::<Int16Type>().values().to_vec())
        }
        DataType::Int32 => {
            VOTableValue::IntArray(array.as_primitive::<Int32Type>().values().to_vec())
        }
        DataType::Int64 => {
            VOTableValue::LongArray(array.as_primitive::<Int64Type>().values().to_vec())
        }
        DataType::Float32 => {
            VOTableValue::FloatArray(array.as_primitive::<Float32Type>().values().to_vec())
        }
        DataType::Float64 => {
            VOTableValue::DoubleArray(array.as_primitive::<Float64Type>().values().to_vec())
        }
        data_type => {
            return NotStorageSnafu {
                data_type: data_type.clone(),
            }
            .fail();
        }
    };
    Ok(value)
}

#[cfg(test)]
#[path = "record_batch_tests.rs"]
mod tests;

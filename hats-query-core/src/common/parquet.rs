use bytes::Bytes;
use datafusion::arrow::datatypes::SchemaRef;
use datafusion::parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use datafusion::parquet::errors::ParquetError;

/// Reads arrow schema from parquet file bytes, e.g. a footer-only "_common_metadata" file.
pub(crate) fn parquet_schema_from_bytes(bytes: Bytes) -> Result<SchemaRef, ParquetError> {
    let builder = ParquetRecordBatchReaderBuilder::try_new(bytes)?;
    Ok(builder.schema().clone())
}

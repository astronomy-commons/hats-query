use crate::arrow_votable::error::{Binary2Snafu, VoResult, WriteSnafu};
use crate::arrow_votable::field::ArrowFieldVoExt as _;
use crate::arrow_votable::record_batch::ArrowRecordBatchVoExt as _;
use datafusion::arrow::datatypes::Schema;
use datafusion::arrow::record_batch::RecordBatch;
use itertools::Itertools as _;
use snafu::ResultExt as _;
use std::io::Write;
use votable::data::Data;
use votable::impls::mem::InMemTableDataRows;
use votable::info::Info;
use votable::resource::Resource;
use votable::table::Table;
use votable::votable::{VOTable, Version};

/// VOTable document of query results with a BINARY2 table.
///
/// The document follows DALI 1.1, Section 4.4, and TAP 1.1, Section 4.9. It is VOTable 1.5,
/// with strings stored as UTF-8 `char` arrays, which is a VOTable 1.6 feature.
pub(crate) fn record_batches_to_votable(
    schema: &Schema,
    batches: &[RecordBatch],
) -> VoResult<VOTable<InMemTableDataRows>> {
    let mut table = Table::new();
    for field in schema.fields() {
        table = table.push_field(field.vo_field()?);
    }
    let values = batches
        .iter()
        .map(|batch| batch.vo_rows())
        .flatten_ok()
        .collect::<VoResult<_>>()?;
    let data = Data::new_empty()
        .set_tabledata(InMemTableDataRows::new(values))
        .to_binary2()
        .context(Binary2Snafu)?;
    let resource = Resource::new()
        .set_type("results")
        .push_info(Info::new("QUERY_STATUS", "OK"))
        .push_table(table.set_data(data));
    Ok(VOTable::new(Version::V1_5, resource))
}

/// Writes record batches as a VOTable XML document of query results with a BINARY2 table.
///
/// Serializing and writing are synchronous and CPU-heavy, async code should run it with
/// `tokio::task::spawn_blocking`.
pub fn write_votable(schema: &Schema, batches: &[RecordBatch], writer: impl Write) -> VoResult<()> {
    record_batches_to_votable(schema, batches)?
        .wrap()
        .to_ivoa_xml_writer(writer)
        .context(WriteSnafu)
}

#[cfg(test)]
#[path = "conversion_tests.rs"]
mod tests;

//! Unit tests of [`crate::tap::tap_schema`].

use super::*;
use datafusion::arrow::array::AsArray;
use datafusion::arrow::datatypes::{Int32Type, TimeUnit};

fn metadata(fields: Vec<Field>) -> Arc<TableMetadata> {
    Arc::new(TableMetadata::from_schema(&Schema::new(fields)).unwrap())
}

fn table_set(tables: &[(&str, Arc<TableMetadata>)]) -> TableSet {
    TableSet::new(tables.iter().map(|(name, metadata)| {
        NamedTable::new(name.to_string(), metadata.clone(), TableSource::TapSchema)
    }))
    .unwrap()
}

fn strings<'b>(batch: &'b RecordBatch, column: &str) -> Vec<Option<&'b str>> {
    batch
        .column_by_name(column)
        .unwrap()
        .as_string::<i32>()
        .iter()
        .collect()
}

fn ints(batch: &RecordBatch, column: &str) -> Vec<Option<i32>> {
    batch
        .column_by_name(column)
        .unwrap()
        .as_primitive::<Int32Type>()
        .iter()
        .collect()
}

#[test]
fn schemas() {
    let empty = metadata(vec![]);
    let batch = schemas_table(&table_set(&[
        ("b.x", empty.clone()),
        ("a.y", empty.clone()),
        ("b.z", empty),
    ]))
    .unwrap();
    assert_eq!(strings(&batch, "schema_name"), [Some("a"), Some("b")]);
    assert_eq!(ints(&batch, "schema_index"), [Some(0), Some(1)]);
}

#[test]
fn tables() {
    let empty = metadata(vec![]);
    let batch = tables_table(&table_set(&[("b.x", empty.clone()), ("a.y", empty)])).unwrap();
    assert_eq!(strings(&batch, "table_name"), [Some("a.y"), Some("b.x")]);
    assert_eq!(strings(&batch, "schema_name"), [Some("a"), Some("b")]);
    assert_eq!(ints(&batch, "table_index"), [Some(0), Some(1)]);
}

#[test]
fn columns() {
    let known = metadata(vec![
        Field::new("ra", DataType::Float64, false),
        Field::new(
            "obs_time",
            DataType::Timestamp(TimeUnit::Microsecond, None),
            true,
        ),
        Field::new("_healpix_29", DataType::Int64, false),
    ]);
    let standard = metadata(vec![
        Field::new("name", DataType::Utf8, false),
        Field::new("size", DataType::Int32, true),
    ]);
    // "TAP_SCHEMA" sorts before "a"
    let batch = columns_table(&table_set(&[("TAP_SCHEMA.t", standard), ("a.x", known)])).unwrap();
    assert_eq!(
        strings(&batch, "table_name"),
        [
            Some("TAP_SCHEMA.t"),
            Some("TAP_SCHEMA.t"),
            Some("a.x"),
            Some("a.x"),
            Some("a.x")
        ]
    );
    assert_eq!(
        strings(&batch, "column_name"),
        [
            Some("name"),
            Some(r#""size""#),
            Some("ra"),
            Some("obs_time"),
            Some(r#""_healpix_29""#)
        ]
    );
    assert_eq!(
        strings(&batch, "datatype"),
        [
            Some("char"),
            Some("int"),
            Some("double"),
            Some("char"),
            Some("long")
        ]
    );
    assert_eq!(
        strings(&batch, "arraysize"),
        [Some("*"), None, None, Some("*"), None]
    );
    assert_eq!(
        strings(&batch, "xtype"),
        [None, None, None, Some("timestamp"), None]
    );
    assert_eq!(
        ints(&batch, "std"),
        [Some(1), Some(1), Some(0), Some(0), Some(0)]
    );
    assert_eq!(
        ints(&batch, "column_index"),
        [Some(0), Some(1), Some(0), Some(1), Some(2)]
    );
}

#[test]
fn columns_flags_and_annotations() {
    let mut known = TableMetadata::from_schema(&Schema::new(vec![
        Field::new("_healpix_29", DataType::Int64, false),
        Field::new("id", DataType::Int64, false),
        Field::new("ra", DataType::Float64, false),
    ]))
    .unwrap();
    let [healpix, id, ra] = known.columns.as_mut_slice() else {
        panic!("Expected three columns");
    };
    let [healpix, id, ra] = [healpix, id, ra].map(|column| column.vo.as_mut().unwrap());
    healpix.indexed = true;
    id.indexed = true;
    ra.principal = true;
    let ra = &mut ra.field;
    ra.unit = Some("deg".to_string());
    ra.ucd = Some("pos.eq.ra".to_string());
    ra.utype = Some("stc:AstroCoords.Position2D.Value2.C1".to_string());
    ra.description = Some("Right ascension".into());

    let batch = columns_table(&table_set(&[("a.x", Arc::new(known))])).unwrap();
    assert_eq!(ints(&batch, "indexed"), [Some(1), Some(1), Some(0)]);
    assert_eq!(ints(&batch, "principal"), [Some(0), Some(0), Some(1)]);
    assert_eq!(strings(&batch, "unit"), [None, None, Some("deg")]);
    assert_eq!(strings(&batch, "ucd"), [None, None, Some("pos.eq.ra")]);
    assert_eq!(
        strings(&batch, "utype"),
        [None, None, Some("stc:AstroCoords.Position2D.Value2.C1")]
    );
    assert_eq!(
        strings(&batch, "description"),
        [None, None, Some("Right ascension")]
    );
}

#[test]
fn columns_without_votable_type() {
    let item = Field::new("mjd", DataType::Float64, true);
    let known = metadata(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("lc", DataType::Struct(vec![item].into()), true),
    ]);
    let batch = columns_table(&table_set(&[("a.x", known)])).unwrap();
    assert_eq!(strings(&batch, "column_name"), [Some("id")]);
}

#[test]
fn tap_schema_describes_itself() {
    let known = metadata(vec![Field::new("ra", DataType::Float64, false)]);
    let tables = TableSet::new(
        std::iter::once(NamedTable::new(
            "a.x".to_owned(),
            known,
            TableSource::TapSchema,
        ))
        .chain(tap_schema_tables()),
    )
    .unwrap();
    let tap_schema = TapSchema::new(&tables).unwrap();
    assert_eq!(
        strings(&tap_schema.schemas, "schema_name"),
        [Some(TAP_SCHEMA), Some("a")]
    );
    assert_eq!(
        strings(&tap_schema.tables, "table_name"),
        [
            Some(SCHEMAS),
            Some(TABLES),
            Some(COLUMNS),
            Some(KEYS),
            Some(KEY_COLUMNS),
            Some("a.x"),
        ]
    );
    let described_columns: usize = TAP_SCHEMA_TABLES
        .iter()
        .map(|(_name, metadata)| metadata.columns.len())
        .sum();
    assert_eq!(tap_schema.columns.num_rows(), 1 + described_columns);
    // TAP_SCHEMA columns are all principal, the known table column isn't
    let principal = ints(&tap_schema.columns, "principal");
    let (known_principal, tap_schema_principal) = principal.split_last().unwrap();
    assert_eq!(*known_principal, Some(0));
    assert!(tap_schema_principal.iter().all(|p| *p == Some(1)));
}

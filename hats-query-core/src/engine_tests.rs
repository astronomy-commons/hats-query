//! Unit tests of [`crate::engine`].

use super::*;
use crate::tests::util::{WORKSPACE_ROOT, test_data_path};
use datafusion::arrow::array::{AsArray, RecordBatch};
use futures_util::TryStreamExt;

/// Engine serving test data directories as tables, given as (table name, directory) pairs.
fn engine(tables: &[(&str, &str)]) -> Engine {
    let mount = MountConfig::new("/", WORKSPACE_ROOT.to_owned(), std::path::Path::new("")).unwrap();
    let configs = tables
        .iter()
        .map(|(name, dir)| {
            TapTableConfig::new(name.to_string(), &format!("/{}", test_data_path(dir))).unwrap()
        })
        .collect();
    Engine::new(vec![mount], configs).unwrap()
}

/// Runs the ADQL query, returns all its results.
async fn query(engine: &Engine, adql: &str) -> Vec<RecordBatch> {
    engine
        .query(adql)
        .await
        .unwrap()
        .try_collect()
        .await
        .unwrap()
}

fn num_rows(batches: &[RecordBatch]) -> usize {
    batches.iter().map(RecordBatch::num_rows).sum()
}

#[tokio::test]
async fn hats_tables_queryable() {
    let engine = engine(&[("a.x", "small_sky")]);
    let batches = query(&engine, "SELECT id, ra, dec FROM a.x").await;
    // hats_nrows of small_sky
    assert_eq!(num_rows(&batches), 131);
}

#[tokio::test]
async fn tap_schema_queryable() {
    let engine = engine(&[("a.x", "small_sky"), ("b.y", "small_sky_source")]);

    let batches = query(&engine, "SELECT table_name FROM TAP_SCHEMA.tables").await;
    assert_eq!(num_rows(&batches), 2 + 5);

    for table in ["schemas", "columns", "keys", "key_columns"] {
        query(&engine, &format!("SELECT * FROM TAP_SCHEMA.{table}")).await;
    }

    let batches = query(
        &engine,
        "SELECT column_name FROM TAP_SCHEMA.columns WHERE table_name = 'a.x'",
    )
    .await;
    let column_names: Vec<_> = batches
        .iter()
        .flat_map(|batch| batch.column(0).as_string::<i32>().iter().flatten())
        .collect();
    for column in ["id", "ra", "dec", r#""_healpix_29""#] {
        assert!(
            column_names.contains(&column),
            "{column} not in {column_names:?}"
        );
    }
}

/// Column names listed in TAP_SCHEMA.columns can be used in ADQL queries as they are.
#[tokio::test]
async fn listed_column_names_are_queryable() {
    let engine = engine(&[]);

    let batches = query(
        &engine,
        r#"SELECT column_name FROM TAP_SCHEMA.columns
        WHERE table_name = 'TAP_SCHEMA.columns' AND column_name = '"size"'"#,
    )
    .await;
    assert_eq!(num_rows(&batches), 1);

    query(&engine, r#"SELECT "size" FROM TAP_SCHEMA.columns"#).await;
}

#[tokio::test]
async fn unknown_table_is_invalid_input() {
    let engine = engine(&[("a.x", "small_sky")]);
    let Err(error) = engine.query("SELECT * FROM a.missing").await else {
        panic!("expected an error");
    };
    assert_eq!(error.kind(), CoreErrorKind::InvalidInput, "{error:?}");
}

#[tokio::test]
async fn missing_catalog_reports_table() {
    let engine = engine(&[("a.x", "does_not_exist")]);
    let Err(error) = engine.query("SELECT 1").await else {
        panic!("expected an error");
    };
    assert_eq!(error.kind(), CoreErrorKind::InvalidData, "{error:?}");
    let report = error.report().to_string();
    assert!(
        report.starts_with("Cannot load table 'a.x': Path "),
        "{report}"
    );
}

//! Unit tests of [`crate::hats::catalog`].

use super::*;
use crate::CoreError;
use crate::hats::HatsError;
use crate::tables::VoColumnMetadata;
use crate::tests::util::{WORKSPACE_ROOT, test_data_location, test_data_path};
use datafusion::execution::object_store::ObjectStoreUrl;
use datafusion::object_store::path::Path;
use datafusion::prelude::{ParquetReadOptions, SessionContext};
use opendal::services;

fn field_names(schema: &SchemaRef) -> Vec<&str> {
    schema.fields().iter().map(|f| f.name().as_str()).collect()
}

/// The location of a local directory, in a store rooted at it.
fn local_dir_location(dir: &std::path::Path) -> StorePath {
    let operator =
        opendal::Operator::new(services::Fs::default().root(dir.to_str().unwrap())).unwrap();
    let store_url = ObjectStoreUrl::parse("mount://temp").unwrap();
    StorePath::new(operator, store_url, Path::from(""))
}

/// A temporary catalog directory, with the given "hats.properties" contents and the schema
/// file copied from the `schema_from` test catalog.
fn temp_catalog(properties: &str, schema_from: &str) -> (tempfile::TempDir, StorePath) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("hats.properties"), properties).unwrap();
    let dataset_dir = dir.path().join(DATASET_DIR);
    std::fs::create_dir(&dataset_dir).unwrap();
    let schema_file = std::path::Path::new(WORKSPACE_ROOT)
        .join(test_data_path(schema_from).as_ref())
        .join(DATASET_DIR)
        .join(SCHEMA_FILE);
    std::fs::copy(schema_file, dataset_dir.join(SCHEMA_FILE)).unwrap();
    let location = local_dir_location(dir.path());
    (dir, location)
}

/// Names of the TAP columns matching the predicate.
fn column_names(
    metadata: &TableMetadata,
    predicate: impl Fn(&VoColumnMetadata) -> bool,
) -> Vec<&str> {
    metadata
        .vo_columns()
        .filter(|column| predicate(column))
        .map(|column| column.field.name.as_str())
        .collect()
}

fn column<'a>(metadata: &'a TableMetadata, name: &str) -> &'a VoColumnMetadata {
    metadata
        .vo_columns()
        .find(|column| column.field.name == name)
        .unwrap()
}

#[tokio::test]
async fn discover_catalog() {
    let hats = Hats::new(test_data_location("small_sky"));
    let inner = hats.get_inner().await.unwrap();
    assert!(inner.collection.is_none());
    assert_eq!(inner.catalog.location.path(), &test_data_path("small_sky"));

    let metadata = hats.metadata().await.unwrap();
    let names = column_names(&metadata, |_| true);
    for column in ["id", "ra", "dec", "_healpix_29"] {
        assert!(names.contains(&column), "{column} not in {names:?}");
    }
    assert_eq!(column_names(&metadata, |c| c.indexed), ["_healpix_29"]);
    // Only the coordinates are principal
    assert_eq!(column_names(&metadata, |c| c.principal), ["ra", "dec"]);

    let ra = &column(&metadata, "ra").field;
    assert_eq!(
        (ra.unit.as_deref(), ra.ucd.as_deref()),
        (Some("deg"), Some("pos.eq.ra;meta.main"))
    );
    let dec = &column(&metadata, "dec").field;
    assert_eq!(
        (dec.unit.as_deref(), dec.ucd.as_deref()),
        (Some("deg"), Some("pos.eq.dec;meta.main"))
    );
    let healpix = &column(&metadata, "_healpix_29").field;
    assert_eq!(healpix.ucd.as_deref(), Some("pos.healpix"));
    assert_eq!(
        healpix.description.as_ref().map(ToString::to_string),
        Some("Nested HEALPix index at order 29".to_string())
    );
    let id = &column(&metadata, "id").field;
    assert_eq!((id.unit.as_deref(), id.ucd.as_deref()), (None, None));
}

#[tokio::test]
async fn discover_collection() {
    let hats = Hats::new(test_data_location("small_sky_o1_collection"));
    let inner = hats.get_inner().await.unwrap();
    let Some(collection) = &inner.collection else {
        panic!("small_sky_o1_collection should be discovered as a collection");
    };
    assert_eq!(
        collection.indexes().await.unwrap().collect::<Vec<_>>(),
        ["id"]
    );
    assert_eq!(
        inner.catalog.location.path(),
        &test_data_path("small_sky_o1_collection/small_sky_order1")
    );

    let metadata = hats.metadata().await.unwrap();
    let schema = inner.catalog.schema().await.unwrap();
    assert_eq!(column_names(&metadata, |_| true), field_names(&schema));
    assert_eq!(
        column_names(&metadata, |c| c.indexed),
        ["_healpix_29", "id"]
    );
}

#[tokio::test]
async fn discover_neither() {
    let hats = Hats::new(test_data_location("does_not_exist"));
    let Err(HatsError::Shared { source }) = hats.get_inner().await else {
        panic!("expected an error");
    };
    assert!(matches!(
        source.as_ref(),
        HatsError::NeitherCollectionNorCatalog { .. }
    ));
}

#[tokio::test]
async fn discover_empty_collection_properties() {
    let dir = tempfile::tempdir().unwrap();
    // Create an empty collection.properties file to simulate an invalid file and therefore
    // invalid collection.
    std::fs::write(dir.path().join("collection.properties"), "").unwrap();
    match HatsInner::try_from_discovery_location(&local_dir_location(dir.path())).await {
        Ok(_) => panic!("expected an error"),
        Err(err) => {
            let report = CoreError::from(err).report().to_string();
            assert!(
                report.contains("Missing 'hats_primary_table_url'"),
                "{report}"
            );
        }
    }
}

#[tokio::test]
async fn index_catalog_schema() {
    let location = test_data_location("small_sky_o1_collection/small_sky_order1_id_index");
    let catalog = IndexCatalog::try_from_dir(&location).await.unwrap();
    let properties = catalog.properties().await.unwrap();
    assert_eq!(properties.hats_index_column, "id");

    let schema = catalog.schema().await.unwrap();
    let names = field_names(&schema);
    assert!(names.contains(&"id"), "id not in {names:?}");
}

#[tokio::test]
async fn index_catalog_schema_missing_file() {
    let catalog = IndexCatalog::new(test_data_location("does_not_exist"), None);
    let err = catalog.schema().await.unwrap_err();
    assert!(
        err.to_string()
            .contains("Cannot read HATS catalog schema file"),
        "{err}"
    );
}

/// Number of rows in `file` inside `location`, read by URL through a session with the
/// location's store registered.
async fn count_rows_by_url(location: &StorePath, file: &str) -> usize {
    let url = format!("{}/{file}", location.url());
    let ctx = SessionContext::new();
    ctx.register_object_store(location.store_url().as_ref(), location.object_store());
    ctx.read_parquet(url, ParquetReadOptions::default())
        .await
        .unwrap()
        .count()
        .await
        .unwrap()
}

/// Number of rows in the test data file at `path`, read directly from the local filesystem.
async fn count_rows_locally(path: &str) -> usize {
    let path = format!("{WORKSPACE_ROOT}/{}", test_data_path(path));
    SessionContext::new()
        .read_parquet(path, ParquetReadOptions::default())
        .await
        .unwrap()
        .count()
        .await
        .unwrap()
}

#[tokio::test]
async fn catalog_location() {
    let hats = Hats::new(test_data_location("small_sky_o1_collection"));
    let location = hats.catalog_location().await.unwrap();
    assert_eq!(
        location.path(),
        &test_data_path("small_sky_o1_collection/small_sky_order1")
    );

    let file = "dataset/Norder=1/Dir=0/Npix=44.parquet";
    assert_eq!(
        count_rows_by_url(&location, file).await,
        count_rows_locally(&format!("small_sky_o1_collection/small_sky_order1/{file}")).await
    );
}

#[tokio::test]
async fn index_location() {
    let hats = Hats::new(test_data_location("small_sky_o1_collection"));
    let location = hats.index_location("id").await.unwrap().unwrap();
    assert_eq!(
        location.path(),
        &test_data_path("small_sky_o1_collection/small_sky_order1_id_index")
    );

    let file = "dataset/index/part.0.parquet";
    assert_eq!(
        count_rows_by_url(&location, file).await,
        count_rows_locally(&format!(
            "small_sky_o1_collection/small_sky_order1_id_index/{file}"
        ))
        .await
    );
}

#[tokio::test]
async fn index_location_unknown_column() {
    let hats = Hats::new(test_data_location("small_sky_o1_collection"));
    assert!(hats.index_location("ra").await.unwrap().is_none());
}

#[tokio::test]
async fn index_location_of_catalog() {
    let hats = Hats::new(test_data_location("small_sky"));
    assert!(hats.index_location("id").await.unwrap().is_none());
}

#[tokio::test]
async fn schema_missing_file() {
    let catalog = HatsCatalog::new(test_data_location("does_not_exist"), None);
    let err = catalog.schema().await.unwrap_err();
    assert!(
        err.to_string()
            .contains("Cannot read HATS catalog schema file"),
        "{err}"
    );
}

#[tokio::test]
async fn hats_catalog_schema_missing_columns() {
    let (_dir, location) = temp_catalog(
        "hats_col_ra=missing_ra\n\
         hats_col_dec=missing_dec\n",
        "small_sky",
    );
    let catalog = HatsCatalog::new(location, None);
    let err = catalog.schema().await.unwrap_err();
    assert!(
        err.to_string()
            .contains("Columns 'missing_dec', 'missing_ra' from HATS properties"),
        "{err}"
    );
}

#[tokio::test]
async fn index_catalog_schema_missing_column() {
    let (_dir, location) = temp_catalog(
        "hats_primary_table_url=x\n\
         hats_index_column=missing\n",
        "small_sky_o1_collection/small_sky_order1_id_index",
    );
    let catalog = IndexCatalog::new(location, None);
    let err = catalog.schema().await.unwrap_err();
    assert!(
        err.to_string()
            .contains("Columns 'missing' from HATS properties"),
        "{err}"
    );
}

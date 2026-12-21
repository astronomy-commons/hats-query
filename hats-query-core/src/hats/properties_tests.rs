//! Unit tests of [`crate::hats::properties`].

use super::*;
use crate::tests::util::test_data_location;

#[tokio::test]
async fn collection_properties_from_dir() {
    let dir = test_data_location("small_sky_o1_collection");
    let properties = CollectionProperties::from_dir(&dir).await.unwrap();
    assert_eq!(properties.hats_primary_table_url, "small_sky_order1");
    assert_eq!(
        properties.all_indexes,
        BTreeMap::from([("id".to_string(), "small_sky_order1_id_index".to_string())])
    );
}

#[tokio::test]
async fn collection_properties_missing_file() {
    let dir = test_data_location("small_sky");
    assert!(CollectionProperties::from_dir(&dir).await.is_err());
}

#[tokio::test]
async fn hats_properties_from_dir() {
    let dir = test_data_location("small_sky");
    let properties = HatsProperties::from_dir(&dir).await.unwrap();
    assert_eq!(properties.nrows, Some(131));
    assert_eq!(properties.col_ra, "ra");
    assert_eq!(properties.col_dec, "dec");
    assert_eq!(properties.cols_default, None);
    assert_eq!(properties.col_healpix, "_healpix_29");
    assert_eq!(properties.col_healpix_order, 29);
    assert_eq!(properties.npix_suffix, ".parquet");
}

#[tokio::test]
async fn index_properties_from_dir() {
    let dir = test_data_location("small_sky_o1_collection/small_sky_order1_id_index");
    let properties = IndexProperties::from_dir(&dir).await.unwrap();
    assert_eq!(
        properties.hats_primary_table_url,
        "small_sky_o1_collection/small_sky_order1"
    );
    assert_eq!(properties.hats_index_column, "id");
    assert_eq!(properties.hats_npix_suffix, ".parquet");
}

#[tokio::test]
async fn hats_properties_missing_file() {
    let dir = test_data_location("small_sky_o1_collection");
    match HatsProperties::from_dir(&dir).await {
        Ok(_) => panic!("expected an error"),
        Err(err) => assert!(
            matches!(
                err.find_root(),
                DataFusionError::ObjectStore(e)
                    if matches!(**e, object_store::Error::NotFound { .. })
            ),
            "{err}"
        ),
    }
}

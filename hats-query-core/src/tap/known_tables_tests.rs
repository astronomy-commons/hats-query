//! Unit tests of [`crate::tap::known_tables`].

use super::*;
use crate::tests::util::{storage, test_data_path};

/// The location of a test data directory, resolved through `storage()`.
fn test_data_location(name: &str) -> crate::store::StorePath {
    storage()
        .resolve(&Location::Mounted(test_data_path(name)))
        .unwrap()
}

#[tokio::test]
async fn named_tables_missing_catalog() {
    let known_tables = KnownTables {
        tables: BTreeMap::from([(
            "a.x".to_string(),
            Hats::new(test_data_location("does_not_exist")),
        )]),
    };
    match known_tables.named_tables().await {
        Ok(_) => panic!("expected an error"),
        Err(err) => assert!(err.to_string().contains("Cannot load table 'a.x'"), "{err}"),
    }
}

#[test]
fn from_tap_table_configs() {
    let configs = vec![
        TapTableConfig::new(
            "a.x".to_string(),
            &format!("/{}", test_data_path("small_sky")),
        )
        .unwrap(),
    ];
    let known_tables = KnownTables::from_tap_table_configs(&storage(), configs).unwrap();
    assert_eq!(known_tables.tables.keys().collect::<Vec<_>>(), ["a.x"]);
}

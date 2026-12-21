//! Unit tests of [`crate::hats::error`].

use super::*;
use crate::hats::Hats;
use crate::tests::util::test_data_location;

#[tokio::test]
async fn neither_collection_nor_catalog() {
    let location = test_data_location("does_not_exist");
    let Err(error) = Hats::new(location.clone()).metadata().await else {
        panic!("expected an error");
    };
    assert_eq!(error.kind(), CoreErrorKind::InvalidData);
    assert_eq!(
        CoreError::from(error).report().to_string(),
        format!(
            "Path '{url}' is neither a HATS collection nor a catalog: \
            Missing 'hats.properties' or 'properties' in path '{url}'",
            url = location.url()
        )
    );
}

#[test]
fn shared_is_transparent() {
    let error = HatsError::from(Arc::new(MissingPropertySnafu { key: "x" }.build()));
    assert_eq!(error.to_string(), "Missing 'x'");
    assert_eq!(error.kind(), CoreErrorKind::InvalidData);
}

#[test]
fn travels_through_datafusion() {
    let error = DataFusionError::from(MissingPropertySnafu { key: "x" }.build());
    assert!(matches!(
        CoreError::from(error),
        CoreError::Hats {
            source: HatsError::MissingProperty { .. }
        }
    ));
}

#[test]
fn unwraps_other_modules() {
    let error = HatsError::from(DataFusionError::Plan("x".to_owned()));
    assert!(matches!(
        CoreError::from(error),
        CoreError::DataFusion { .. }
    ));
}

//! Unit tests of [`crate::store::error`].

use super::*;
use crate::store::Storage;
use crate::tests::util::test_data_location;

#[test]
fn no_mount() {
    let error = Storage::from_mount_configs(vec![])
        .unwrap()
        .resolve(&crate::store::Location::Mounted(Path::from("x")))
        .unwrap_err();
    assert_eq!(error.to_string(), "No mount found for path 'x'");
    assert_eq!(error.kind(), CoreErrorKind::InvalidData);
}

#[tokio::test]
async fn read_missing() {
    let location = test_data_location("missing");
    let error = location.read_bytes().await.unwrap_err();
    assert_eq!(error.kind(), CoreErrorKind::NotFound);
    let report = CoreError::from(error).report().to_string();
    let prefix = format!("Cannot read '{}': Object at location ", location.url());
    assert!(report.starts_with(&prefix), "{report}");
}

#[test]
fn travels_through_datafusion() {
    let error = RemoteSourceSnafu {
        url: Url::parse("s3://bucket").unwrap(),
    }
    .build();
    let error = CoreError::from(DataFusionError::from(error).context("Mounting"));
    assert_eq!(error.kind(), CoreErrorKind::NotSupported);
    assert_eq!(
        error.report().to_string(),
        "Mounting: Mount source 's3://bucket' is not supported yet, only local directories are"
    );
}

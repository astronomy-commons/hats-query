//! Unit tests of [`crate::store::storage`].

use super::*;
use datafusion::object_store::path::Path;

/// A storage with the crate directory mounted at "/data".
fn storage() -> Storage {
    let mount = MountConfig::new(
        "/data",
        env!("CARGO_MANIFEST_DIR").to_owned(),
        std::path::Path::new(""),
    )
    .unwrap();
    Storage::from_mount_configs(vec![mount]).unwrap()
}

#[test]
fn resolve_mounted() {
    let store_path = storage()
        .resolve(&Location::Mounted(Path::from("data/x/y")))
        .unwrap();
    assert_eq!(store_path.url().as_str(), "mount://0.data/x/y");
}

#[test]
fn resolve_mounted_outside_of_mounts() {
    assert!(
        storage()
            .resolve(&Location::Mounted(Path::from("other")))
            .is_err()
    );
}

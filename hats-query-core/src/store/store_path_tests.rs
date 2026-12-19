//! Unit tests of [`crate::store::store_path`].

use super::*;
use opendal::services;

#[test]
fn join() {
    let operator =
        opendal::Operator::new(services::Fs::default().root(env!("CARGO_MANIFEST_DIR"))).unwrap();
    let store_url = ObjectStoreUrl::parse("mount://test").unwrap();
    let parent = StorePath::new(operator, store_url.clone(), Path::from("a/b"));
    let child = parent.join("c");
    assert_eq!(child.store_url(), &store_url);
    assert_eq!(child.url().as_str(), "mount://test/a/b/c");
}

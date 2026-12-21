use crate::store::StoreError;
use crate::store::error::ReadSnafu;
use bytes::Bytes;
use datafusion::execution::object_store::ObjectStoreUrl;
use datafusion::object_store::path::{Path, PathPart};
use datafusion::object_store::{ObjectStore, ObjectStoreExt};
use object_store_opendal::OpendalStore;
use snafu::ResultExt as _;
use std::sync::Arc;
use url::Url;

/// A location inside an object store: the store's OpenDAL operator, the URL the store is
/// registered under in a session, and the path inside the store.
#[derive(Clone, Debug)]
pub struct StorePath {
    opendal_operator: opendal::Operator,
    store_url: ObjectStoreUrl,
    path: Path,
}

impl StorePath {
    pub fn new(opendal_operator: opendal::Operator, store_url: ObjectStoreUrl, path: Path) -> Self {
        Self {
            opendal_operator,
            store_url,
            path,
        }
    }

    /// The URL the store is registered under in a session.
    pub fn store_url(&self) -> &ObjectStoreUrl {
        &self.store_url
    }

    /// The path inside the store.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The location of `child` inside this location, in the same store.
    ///
    /// `child` is a single path segment, see `Path::join`.
    pub fn join<'a>(&self, child: impl Into<PathPart<'a>>) -> Self {
        Self {
            opendal_operator: self.opendal_operator.clone(),
            store_url: self.store_url.clone(),
            path: self.path.clone().join(child),
        }
    }

    /// The store as an object store.
    pub fn object_store(&self) -> Arc<dyn ObjectStore> {
        Arc::new(OpendalStore::new(self.opendal_operator.clone()))
    }

    /// The full URL of the location, readable by a session with the store registered.
    pub fn url(&self) -> Url {
        let mut url = AsRef::<Url>::as_ref(&self.store_url).clone();
        // The path is already percent-encoded, so it is kept as is
        url.set_path(&format!("/{}", self.path));
        url
    }

    /// Reads the whole object at the location.
    pub async fn read_bytes(&self) -> Result<Bytes, StoreError> {
        async { self.object_store().get(&self.path).await?.bytes().await }
            .await
            .context(ReadSnafu { url: self.url() })
    }
}

#[cfg(test)]
#[path = "store_path_tests.rs"]
mod tests;

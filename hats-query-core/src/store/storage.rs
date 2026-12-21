use crate::configuration::MountConfig;
use crate::store::mount_tree::MountTree;
use crate::store::{Location, StorePath};
use datafusion::common::Result as DFResult;
use datafusion::prelude::SessionContext;

/// The storage system, which resolves locations and registers stores with DataFusion sessions.
pub(crate) struct Storage {
    mounts: MountTree,
    // User-provided stores, e.g.
    // external: Cache<something>,
}

impl Storage {
    pub(crate) fn from_mount_configs(mount_configs: Vec<MountConfig>) -> DFResult<Self> {
        Ok(Self {
            mounts: MountTree::from_mount_configs(mount_configs)?,
        })
    }

    /// Registers the stores known upfront, i.e. the mounts, in the session.
    pub(crate) fn register_object_stores(&self, ctx: &SessionContext) {
        self.mounts.register_object_stores(ctx);
    }

    /// Finds the store containing `location`, returns the store and the path inside it.
    pub(crate) fn resolve(&self, location: &Location) -> DFResult<StorePath> {
        match location {
            Location::Mounted(path) => self.mounts.resolve(path),
        }
    }
}

#[cfg(test)]
#[path = "storage_tests.rs"]
mod tests;

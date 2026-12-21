use crate::configuration::{MountConfig, MountSource};
use crate::store::StorePath;
use crate::store::error::{
    DuplicateMountSnafu, NoMountSnafu, NonUtf8SourceSnafu, OpenSourceSnafu, RemoteSourceSnafu,
    StoreError, StoreUrlSnafu,
};
use datafusion::execution::object_store::ObjectStoreUrl;
use datafusion::object_store::path::Path;
use datafusion::prelude::SessionContext;
use opendal::services;
use snafu::{OptionExt as _, ResultExt as _};
use std::collections::BTreeMap;

/// URL scheme of the mount stores, see `mount_host` for the host.
const MOUNT_SCHEME: &str = "mount";

/// The virtual file system, assembled from mounted sources.
pub(crate) struct MountTree {
    /// The `/` directory.
    root: MountNode,
}

impl MountTree {
    /// Builds the virtual file system from mount points.
    ///
    /// Returns an error if two mount points share a path or a source is unsupported.
    pub(crate) fn from_mount_configs(mount_configs: Vec<MountConfig>) -> Result<Self, StoreError> {
        let mut root = MountNode {
            mount: None,
            children: BTreeMap::new(),
        };

        let n_mounts = mount_configs.len();
        for (index, mount_config) in mount_configs.into_iter().enumerate() {
            // "/" has no segments, so it folds to the root itself
            let node = mount_config.path.parts().fold(&mut root, |node, segment| {
                node.children
                    .entry(segment.as_ref().to_owned())
                    .or_insert_with(|| MountNode {
                        mount: None,
                        children: BTreeMap::new(),
                    })
            });
            snafu::ensure!(
                node.mount.is_none(),
                DuplicateMountSnafu {
                    path: mount_config.path
                }
            );
            let host = mount_host(index, n_mounts, mount_config.path.as_ref());
            node.mount = Some(Mount::new(&host, &mount_config.source)?);
        }

        Ok(Self { root })
    }

    /// Registers the store of every mount in the session under the mount's URL.
    pub(crate) fn register_object_stores(&self, ctx: &SessionContext) {
        for mount in self.root.mounts() {
            let root = mount.store_path(Path::default());
            ctx.register_object_store(root.store_url().as_ref(), root.object_store());
        }
    }

    /// Finds the deepest mount containing `path`, returns its store and the path inside it.
    pub(crate) fn resolve(&self, path: &Path) -> Result<StorePath, StoreError> {
        // The deepest mount on the path, and the number of segments in its mount path
        let (mount, depth) = path
            .into_iter()
            // Walk down the tree until a segment has no node
            .scan(&self.root, |node, segment| {
                *node = node.children.get(segment.as_ref())?;
                Some(*node)
            })
            // Count the depth
            .zip(1..)
            // Skip nodes without a mount and get the last one
            .filter_map(|(node, depth)| node.mount.as_ref().map(|mount| (mount, depth)))
            .last()
            // Get "/" if no deeper mount was found
            .or_else(|| self.root.mount.as_ref().map(|mount| (mount, 0)))
            // If "/" has no mount either, return an error
            .context(NoMountSnafu { path: path.clone() })?;
        let rest = Path::from_iter(path.into_iter().skip(depth));
        Ok(mount.store_path(rest))
    }
}

/// Host of a mount's store URL, e.g. "03.surveys.ztf_dr24" for the mount #3 at "/surveys/ztf_dr24".
///
/// The zero-padded index makes it unique, the mount path is added for readability.
fn mount_host(index: usize, n_mounts: usize, mount_path: &str) -> String {
    // Padded to the digits of the largest index, so the hosts sort in the configuration order
    let width = n_mounts.saturating_sub(1).checked_ilog10().unwrap_or(0) as usize + 1;
    let readable = mount_host_safe_path(mount_path);
    if readable.is_empty() {
        format!("{index:0width$}")
    } else {
        format!("{index:0width$}.{readable}")
    }
}

/// Lossy conversion of a path to URL host characters: "/a b/c" -> "a_b.c".
fn mount_host_safe_path(path: &str) -> String {
    path.split('/')
        .filter(|segment| !segment.is_empty())
        .map(|segment| {
            segment
                .chars()
                .map(|c| match c {
                    'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' => c,
                    _ => '_',
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// A directory of the virtual file system.
struct MountNode {
    /// The source mounted here, if this directory is a mount point.
    mount: Option<Mount>,
    /// Subdirectories, by name.
    children: BTreeMap<String, MountNode>,
}

impl MountNode {
    /// Mounts of this node and all its descendants.
    fn mounts(&self) -> Box<dyn Iterator<Item = &Mount> + '_> {
        Box::new(
            self.mount
                .iter()
                .chain(self.children.values().flat_map(MountNode::mounts)),
        )
    }
}

/// A source mounted into the virtual file system.
struct Mount {
    /// URL the store is registered under in a session.
    url: ObjectStoreUrl,
    /// The store itself, e.g. a local directory or an S3 bucket.
    opendal_operator: opendal::Operator,
}

impl Mount {
    /// Opens the object store for `source`, a local directory, with the URL "mount://{host}".
    fn new(host: &str, source: &MountSource) -> Result<Self, StoreError> {
        let root = match source {
            MountSource::Local(path) => path.to_str().context(NonUtf8SourceSnafu { path })?,
            MountSource::Remote(url) => return RemoteSourceSnafu { url: url.clone() }.fail(),
        };
        let opendal_operator = opendal::Operator::new(services::Fs::default().root(root))
            .context(OpenSourceSnafu { root })?;
        let url = format!("{MOUNT_SCHEME}://{host}");
        Ok(Self {
            url: ObjectStoreUrl::parse(&url).context(StoreUrlSnafu { url })?,
            opendal_operator,
        })
    }

    /// The location of `path` inside the mount.
    fn store_path(&self, path: Path) -> StorePath {
        StorePath::new(self.opendal_operator.clone(), self.url.clone(), path)
    }
}

#[cfg(test)]
#[path = "mount_tree_tests.rs"]
mod tests;

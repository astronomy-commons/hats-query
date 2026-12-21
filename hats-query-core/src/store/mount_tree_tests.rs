//! Unit tests of [`crate::store::mount_tree`].

use super::*;
use std::path::PathBuf;
use url::Url;

/// A mount of the crate directory: opendal's fs service would create a missing one.
fn mount_config(path: &str) -> MountConfig {
    MountConfig {
        path: Path::parse(path).unwrap(),
        source: MountSource::Local(PathBuf::from(env!("CARGO_MANIFEST_DIR"))),
    }
}

fn child_names(node: &MountNode) -> Vec<&str> {
    node.children.keys().map(String::as_str).collect()
}

/// Checks this tree, where `*` marks a node with a mount and `?` is `root_mounted`:
///
/// ```text
/// / ?
/// ├── top1
/// │   └── middle1 *
/// └── top2 *
///     └── middle2
///         └── bottom1 *
/// ```
fn assert_nested_tree(tree: &MountTree, root_mounted: bool) {
    let root = &tree.root;
    assert_eq!(root.mount.is_some(), root_mounted);
    assert_eq!(child_names(root), ["top1", "top2"]);

    let top1 = &root.children["top1"];
    assert!(top1.mount.is_none());
    assert_eq!(child_names(top1), ["middle1"]);
    let middle1 = &top1.children["middle1"];
    assert!(middle1.mount.is_some());
    assert!(middle1.children.is_empty());

    let top2 = &root.children["top2"];
    assert!(top2.mount.is_some());
    assert_eq!(child_names(top2), ["middle2"]);
    let middle2 = &top2.children["middle2"];
    assert!(middle2.mount.is_none());
    assert_eq!(child_names(middle2), ["bottom1"]);
    let bottom1 = &middle2.children["bottom1"];
    assert!(bottom1.mount.is_some());
    assert!(bottom1.children.is_empty());
}

#[test]
fn nested_mounts_with_root() {
    let tree = MountTree::from_mount_configs(vec![
        mount_config("/"),
        mount_config("/top1/middle1"),
        mount_config("/top2"),
        mount_config("/top2/middle2/bottom1"),
    ])
    .unwrap();
    assert_nested_tree(&tree, true);
}

/// No mount on "/", and children come before their parents, so the parents' nodes already exist.
#[test]
fn nested_mounts_without_root() {
    let tree = MountTree::from_mount_configs(vec![
        mount_config("/top2/middle2/bottom1"),
        mount_config("/top2"),
        mount_config("/top1/middle1"),
    ])
    .unwrap();
    assert_nested_tree(&tree, false);
}

/// Resolves into the deepest mount, keeping every segment below it, see `assert_nested_tree`.
#[test]
fn resolve_nested() {
    let tree = MountTree::from_mount_configs(vec![
        mount_config("/"),
        mount_config("/top1/middle1"),
        mount_config("/top2"),
        mount_config("/top2/middle2/bottom1"),
    ])
    .unwrap();

    for (path, mount_segments, rest, url) in [
        ("/", &[][..], "", "mount://0/"),
        ("/top1/other", &[][..], "top1/other", "mount://0/top1/other"),
        (
            "/top1/middle1",
            &["top1", "middle1"][..],
            "",
            "mount://1.top1.middle1/",
        ),
        (
            "/top2/cat/x",
            &["top2"][..],
            "cat/x",
            "mount://2.top2/cat/x",
        ),
        (
            "/top2/middle2/x",
            &["top2"][..],
            "middle2/x",
            "mount://2.top2/middle2/x",
        ),
        (
            "/top2/middle2/bottom1/cat/x",
            &["top2", "middle2", "bottom1"][..],
            "cat/x",
            "mount://3.top2.middle2.bottom1/cat/x",
        ),
    ] {
        let resolved = tree.resolve(&path.into()).unwrap();
        assert_eq!(resolved.path().as_ref(), rest, "{path}");
        let node = mount_segments
            .iter()
            .fold(&tree.root, |node, segment| &node.children[*segment]);
        let mounted = &node.mount.as_ref().unwrap().url;
        assert_eq!(resolved.store_url(), mounted, "{path}");
        assert_eq!(resolved.url().as_str(), url, "{path}");
    }
}

#[test]
fn mount_hosts() {
    for (index, n_mounts, mount_path, host) in [
        (0, 1, "/", "0"),
        (3, 12, "/surveys/ztf_dr24", "03.surveys.ztf_dr24"),
        (4, 7, "/Hats/v2-final", "4.Hats.v2-final"),
        (5, 7, "/with space/ёжик", "5.with_space.____"),
        (6, 7, "/a:b@c", "6.a_b_c"),
        (9, 10, "/x", "9.x"),
        (10, 11, "/x", "10.x"),
        (7, 101, "/x", "007.x"),
    ] {
        assert_eq!(mount_host(index, n_mounts, mount_path), host);
    }
}

/// Hosts are kept as written: not lowercased and not parsed as an IP address.
#[test]
fn mount_urls_keep_hosts() {
    let tree =
        MountTree::from_mount_configs(vec![mount_config("/Hats"), mount_config("/2/3/4")]).unwrap();
    for (path, url) in [
        ("/Hats/x", "mount://0.Hats/x"),
        ("/2/3/4/x", "mount://1.2.3.4/x"),
    ] {
        assert_eq!(tree.resolve(&path.into()).unwrap().url().as_str(), url);
    }
}

/// Indexes are padded to the width of the largest one.
#[test]
fn mount_index_padding() {
    let configs = (0..11).map(|i| mount_config(&format!("/m{i}"))).collect();
    let tree = MountTree::from_mount_configs(configs).unwrap();
    for (path, store_url) in [("/m0/x", "mount://00.m0/"), ("/m10/x", "mount://10.m10/")] {
        let resolved = tree.resolve(&path.into()).unwrap();
        assert_eq!(resolved.store_url().as_str(), store_url);
    }
}

#[test]
fn register_object_stores() {
    let tree = MountTree::from_mount_configs(vec![
        mount_config("/"),
        mount_config("/top1/middle1"),
        mount_config("/top2"),
    ])
    .unwrap();
    let ctx = SessionContext::new();
    tree.register_object_stores(&ctx);
    for path in ["/x", "/top1/middle1/x", "/top2/x"] {
        let resolved = tree.resolve(&path.into()).unwrap();
        let registered = ctx.runtime_env().object_store(resolved.store_url());
        assert!(registered.is_ok(), "{path}");
    }
    let unregistered = ObjectStoreUrl::parse("mount://9.other").unwrap();
    assert!(ctx.runtime_env().object_store(&unregistered).is_err());
}

#[test]
fn resolve_without_mount() {
    let tree = MountTree::from_mount_configs(vec![mount_config("/top")]).unwrap();
    for path in ["/", "/other", "/other/top"] {
        let result = tree.resolve(&path.into());
        assert!(
            matches!(result, Err(DataFusionError::Configuration(_))),
            "{path}"
        );
    }
}

/// `Path` escapes "..", so it is a literal segment and can't escape the mount.
#[test]
fn resolve_keeps_dot_dot_inside_mount() {
    let tree = MountTree::from_mount_configs(vec![mount_config("/top")]).unwrap();
    let resolved = tree.resolve(&"/top/../x".into()).unwrap();
    assert_eq!(resolved.path().as_ref(), "%2E%2E/x");
}

#[test]
fn duplicate_mount_path() {
    for path in ["/", "/top"] {
        let result = MountTree::from_mount_configs(vec![mount_config(path), mount_config(path)]);
        assert!(matches!(result, Err(DataFusionError::Configuration(_))));
    }
}

#[test]
fn remote_source_unsupported() {
    let config = MountConfig {
        path: Path::parse("/hats").unwrap(),
        source: MountSource::Remote(Url::parse("s3://bucket/prefix").unwrap()),
    };
    let result = MountTree::from_mount_configs(vec![config]);
    assert!(matches!(result, Err(DataFusionError::Configuration(_))));
}

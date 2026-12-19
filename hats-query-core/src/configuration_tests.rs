//! Unit tests of [`crate::configuration`].

use super::*;
use crate::tests::util::WORKSPACE_ROOT;

fn from_toml(text: &str) -> Result<Configuration, ConfigError> {
    let config = Config::builder()
        .add_source(File::from_str(text, FileFormat::Toml))
        .build()?;
    Configuration::from_config(config, std::path::Path::new(WORKSPACE_ROOT))
}

const MINIMAL_TAP: &str = r#"
    [[tap.table]]
    name = "s.t"
    path = "/hats/t"
"#;

/// A config with a single table `name` at `path`.
fn table(name: &str, path: &str) -> Result<Configuration, ConfigError> {
    from_toml(&format!(
        r#"
        [[tap.table]]
        name = "{name}"
        path = "{path}"
        "#
    ))
}

/// A config with a single table at `path`.
fn table_at(path: &str) -> Result<Configuration, ConfigError> {
    table("s.t", path)
}

#[test]
fn example_config() {
    let config =
        Configuration::load(std::path::Path::new(WORKSPACE_ROOT).join("hats-query.example.toml"))
            .unwrap();
    let expected_source = std::path::Path::new(WORKSPACE_ROOT)
        .join("test-data/git-submodules/hats/tests/data")
        .canonicalize()
        .unwrap();
    assert_eq!(config.mounts.len(), 1);
    assert_eq!(config.mounts[0].path.as_ref(), "hats");
    assert_eq!(config.mounts[0].source, MountSource::Local(expected_source));
    assert_eq!(config.log.level, tracing::Level::INFO);
    assert_eq!(config.tap.tables.len(), 3);
    assert_eq!(config.tap.examples.len(), 2);
}

#[test]
fn defaults() {
    let config = from_toml(MINIMAL_TAP).unwrap();
    assert_eq!(config.server, ServerConfig::default());
    assert_eq!(config.log, LogConfig::default());
    assert!(config.mounts.is_empty());
    assert!(config.tap.examples.is_empty());
}

#[test]
fn unknown_key_rejected() {
    let text = format!(
        r#"
        [server]
        bogus = 1
        {MINIMAL_TAP}
        "#
    );
    let err = from_toml(&text).unwrap_err().to_string();
    assert!(err.contains("bogus"), "{err}");
}

#[test]
fn invalid_address_rejected() {
    let text = format!(
        r#"
        [server]
        address = "localhost"
        {MINIMAL_TAP}
        "#
    );
    let err = from_toml(&text).unwrap_err().to_string();
    assert!(err.contains("address"), "{err}");
}

#[test]
fn unknown_log_level_rejected() {
    let text = format!(
        r#"
        [log]
        level = "loud"
        {MINIMAL_TAP}
        "#
    );
    let err = from_toml(&text).unwrap_err().to_string();
    assert!(err.contains("loud"), "{err}");
}

#[test]
fn missing_tap_rejected() {
    let text = r#"
        [server]
        port = 8000
    "#;
    let err = from_toml(text).unwrap_err().to_string();
    assert!(err.contains("tap"), "{err}");
}

#[test]
fn empty_tables_rejected() {
    let text = r#"
        [tap]
        table = []
    "#;
    let err = from_toml(text).unwrap_err().to_string();
    assert!(err.contains("at least one"), "{err}");
}

#[test]
fn unqualified_table_name_rejected() {
    let err = table("t", "/hats/t").unwrap_err().to_string();
    assert!(err.contains("must be qualified with a schema"), "{err}");
}

#[test]
fn reserved_schema_rejected() {
    for name in ["TAP_SCHEMA.x", "tap_schema.x"] {
        let err = table(name, "/hats/t").unwrap_err().to_string();
        assert!(err.contains("is reserved for TAP_SCHEMA"), "{err}");
    }
}

#[test]
fn example_with_unknown_table_rejected() {
    let text = format!(
        r#"
        {MINIMAL_TAP}
        [[tap.example]]
        name = "e"
        query = "SELECT 1"
        tables = ["s.t", "s.u"]
        "#
    );
    let err = from_toml(&text).unwrap_err().to_string();
    assert!(err.contains("unknown tables: s.u"), "{err}");
}

#[test]
fn server_path_parsed() {
    for (path, expected) in [
        ("/", ""),
        ("/hats", "hats"),
        ("/hats/", "hats"),
        ("/hats/x", "hats/x"),
    ] {
        let config = table_at(path).unwrap();
        assert_eq!(config.tap.tables[0].path.as_ref(), expected, "{path}");
    }
}

#[test]
fn server_path_rejected() {
    for path in ["hats", "/hats/../x", "/hats/./x", "//hats", "/hats//x"] {
        assert!(table_at(path).is_err(), "{path}");
    }
}

#[test]
fn mount_local_source_resolved() {
    let mut source = MountSource::try_from("test-data".to_owned()).unwrap();
    source
        .resolve(std::path::Path::new(WORKSPACE_ROOT))
        .unwrap();
    let expected = std::path::Path::new(WORKSPACE_ROOT)
        .join("test-data")
        .canonicalize()
        .unwrap();
    assert_eq!(source, MountSource::Local(expected));
}

#[test]
fn mount_local_source_missing() {
    let mut source = MountSource::try_from("missing".to_owned()).unwrap();
    assert!(
        source
            .resolve(std::path::Path::new(WORKSPACE_ROOT))
            .is_err()
    );
}

#[test]
fn mount_local_source_not_a_directory() {
    let mut source = MountSource::try_from("Cargo.toml".to_owned()).unwrap();
    assert!(
        source
            .resolve(std::path::Path::new(WORKSPACE_ROOT))
            .is_err()
    );
}

#[test]
fn mount_file_url_rejected() {
    assert!(MountSource::try_from("file:///tmp".to_owned()).is_err());
}

#[test]
fn mount_remote_source_kept() {
    let mut source = MountSource::try_from("s3://bucket/prefix".to_owned()).unwrap();
    source
        .resolve(std::path::Path::new(WORKSPACE_ROOT))
        .unwrap();
    assert_eq!(
        source,
        MountSource::Remote(Url::parse("s3://bucket/prefix").unwrap())
    );
}

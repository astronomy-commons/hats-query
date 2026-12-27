//! Server configuration, see hats-query.example.toml.

use crate::adql::schema_of;
use crate::tap::{TAP_SCHEMA, is_tap_schema};
use config::{Config, ConfigError, File, FileFormat};
use datafusion::object_store;
use serde::{Deserialize, Deserializer, de};
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Component, PathBuf};
use url::Url;

/// The whole configuration.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Configuration {
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub log: LogConfig,
    /// The `[[mount]]` entries.
    #[serde(default, rename = "mount")]
    pub mounts: Vec<MountConfig>,
    pub tap: TapConfig,
}

impl Configuration {
    /// Read a TOML config file.
    ///
    /// A relative local mount source is resolved against the file's directory.
    pub fn load(path: impl AsRef<std::path::Path>) -> Result<Self, ConfigError> {
        let path = path.as_ref();
        let config = Config::builder()
            .add_source(File::from(path).format(FileFormat::Toml))
            .build()?;
        Self::from_config(config, path.parent().unwrap_or(std::path::Path::new("")))
    }

    /// Deserialize `config` and validate the result, resolving relative local mount sources
    /// against `base_dir`.
    fn from_config(config: Config, base_dir: &std::path::Path) -> Result<Self, ConfigError> {
        let mut config: Self = config.try_deserialize()?;
        for mount in &mut config.mounts {
            mount
                .source
                .resolve(base_dir)
                .map_err(|err| ConfigError::Message(format!("mount /{}: {err}", mount.path)))?;
        }
        config.tap.validate().map_err(ConfigError::Message)?;
        Ok(config)
    }
}

/// The `[server]` section.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ServerConfig {
    /// IPv4 or IPv6 address to listen on.
    pub address: IpAddr,
    pub port: u16,
    /// Reload on code changes and return tracebacks in error responses.
    pub developer_mode: bool,
    /// Who runs this deployment.
    pub contact: Option<String>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            address: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            port: 80,
            developer_mode: false,
            contact: None,
        }
    }
}

/// The `[log]` section.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct LogConfig {
    #[serde(deserialize_with = "tracing_level")]
    pub level: tracing::Level,
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            level: tracing::Level::INFO,
        }
    }
}

/// Deserialize a tracing level: "error", "warn", "info", "debug" or "trace".
fn tracing_level<'de, D: Deserializer<'de>>(deserializer: D) -> Result<tracing::Level, D::Error> {
    let value = String::deserialize(deserializer)?;
    value
        .parse()
        .map_err(|err| de::Error::custom(format!("{value}: {err}")))
}

/// A `[[mount]]`: the directory `source` served under the url prefix `path`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MountConfig {
    #[serde(deserialize_with = "server_path")]
    pub path: object_store::path::Path,
    pub source: MountSource,
}

impl MountConfig {
    /// The directory `source` served under the server path `path`, e.g. "/hats".
    ///
    /// A relative local `source` is resolved against `base_dir`, see `MountSource`.
    pub fn new(path: &str, source: String, base_dir: &std::path::Path) -> Result<Self, String> {
        let mut source = MountSource::try_from(source)?;
        source.resolve(base_dir)?;
        Ok(Self {
            path: parse_server_path(path)?,
            source,
        })
    }
}

/// Where a mount's data lives.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(try_from = "String")]
pub enum MountSource {
    /// A local directory, given as a plain path.
    ///
    /// `Configuration::load` turns it into an absolute path to an existing directory.
    Local(PathBuf),
    /// A remote directory, given as a `scheme://` URL.
    Remote(Url),
}

impl MountSource {
    /// Turn a local source into an absolute path to an existing directory, resolving a relative
    /// one against `base_dir`, keep a remote one as is.
    fn resolve(&mut self, base_dir: &std::path::Path) -> Result<(), String> {
        if let Self::Local(path) = self {
            let resolved = base_dir
                .join(&*path)
                .canonicalize()
                .map_err(|err| format!("{}: {err}", path.display()))?;
            if !resolved.is_dir() {
                return Err(format!("{} is not a directory", resolved.display()));
            }
            *path = resolved;
        }
        Ok(())
    }
}

impl TryFrom<String> for MountSource {
    type Error = String;

    fn try_from(source: String) -> Result<Self, Self::Error> {
        // A Windows drive letter parses as a one-letter URL scheme
        let is_drive = matches!(
            std::path::Path::new(&source).components().next(),
            Some(Component::Prefix(_))
        );
        match Url::parse(&source) {
            Ok(url) if url.scheme() == "file" => Err(format!(
                "{source}: give a local source as a plain path, not a file: URL"
            )),
            Ok(url) if !is_drive => Ok(Self::Remote(url)),
            _ => Ok(Self::Local(PathBuf::from(source))),
        }
    }
}

/// The `[tap]` section.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TapConfig {
    /// The `[[tap.table]]` entries, at least one.
    #[serde(rename = "table")]
    pub tables: Vec<TapTableConfig>,
    /// The `[[tap.example]]` entries.
    #[serde(default, rename = "example")]
    pub examples: Vec<TapExampleConfig>,
}

impl TapConfig {
    /// Require at least one table, "schema.table" table names, and examples to name known
    /// tables only.
    fn validate(&self) -> Result<(), String> {
        if self.tables.is_empty() {
            return Err("tap: at least one [[tap.table]] is required".to_owned());
        }
        for table in &self.tables {
            table.validate()?;
        }
        let known: HashSet<&str> = self.tables.iter().map(|t| t.name.as_str()).collect();
        for example in &self.examples {
            let unknown: Vec<&str> = example
                .tables
                .iter()
                .map(String::as_str)
                .filter(|table| !known.contains(table))
                .collect();
            if !unknown.is_empty() {
                return Err(format!(
                    "example {:?} names unknown tables: {}",
                    example.name,
                    unknown.join(", ")
                ));
            }
        }
        Ok(())
    }
}

/// A `[[tap.table]]`: the HATS catalog at `path` published as the table `name`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TapTableConfig {
    pub name: String,
    #[serde(deserialize_with = "server_path")]
    pub path: object_store::path::Path,
}

impl TapTableConfig {
    /// The HATS catalog at the server path `path`, e.g. "/hats/x", published as the table `name`,
    /// e.g. "schema.table".
    pub fn new(name: String, path: &str) -> Result<Self, String> {
        let table = Self {
            name,
            path: parse_server_path(path)?,
        };
        table.validate()?;
        Ok(table)
    }

    /// Require a "schema.table" name, with a schema other than the reserved TAP_SCHEMA.
    fn validate(&self) -> Result<(), String> {
        let schema = schema_of(&self.name).ok_or_else(|| {
            format!(
                "Table name '{}' must be qualified with a schema, e.g. 'schema.table'",
                self.name
            )
        })?;
        if is_tap_schema(&schema) {
            return Err(format!("Schema '{schema}' is reserved for {TAP_SCHEMA}"));
        }
        Ok(())
    }
}

/// A `[[tap.example]]`: a query offered at /tap/examples.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TapExampleConfig {
    pub name: String,
    pub query: String,
    /// Tables the query is about, out of the `[[tap.table]]` names.
    #[serde(default)]
    pub tables: Vec<String>,
}

/// Deserialize a server path, see `parse_server_path`.
fn server_path<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<object_store::path::Path, D::Error> {
    let value = String::deserialize(deserializer)?;
    parse_server_path(&value).map_err(de::Error::custom)
}

/// Parse a server path, resolved through the mount tree, e.g. "/hats/x".
///
/// It must start with '/', which the returned path drops, and must not have empty, `.` or `..`
/// segments.
fn parse_server_path(value: &str) -> Result<object_store::path::Path, String> {
    // Technically, it doesn't matter for object_store::path::Path to start with "/" or not,
    // but we want it to look like a server path.
    if !value.starts_with('/') {
        return Err(format!("{value} must start with '/'"));
    }
    object_store::path::Path::parse(value).map_err(|err| err.to_string())
}

#[cfg(test)]
#[path = "configuration_tests.rs"]
mod tests;

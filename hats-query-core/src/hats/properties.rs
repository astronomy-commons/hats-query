use crate::CoreErrorKind;
use crate::hats::HatsError;
use crate::hats::error::{
    MissingPropertiesFileSnafu, MissingPropertySnafu, PropertiesFileSnafu, PropertiesSyntaxSnafu,
    PropertyNotUnsignedSnafu, PropertyOddListSnafu,
};
use crate::store::StorePath;
use itertools::Itertools;
use snafu::{OptionExt as _, ResultExt as _};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;

const COLLECTION_PROPERTIES_FILE: &str = "collection.properties";
const HATS_PROPERTIES_FILE: &str = "hats.properties";
const HATS_PROPERTIES_FILE_DEPRECATED: &str = "properties";

/// A HATS properties file in java-properties format.
pub(super) trait Properties: Sized {
    /// Candidate file names, the first existing one is used.
    const FILE_NAMES: &'static [&'static str];

    fn from_map(map: HashMap<String, String>) -> Result<Self, HatsError>;

    fn from_reader(reader: impl Read) -> Result<Self, HatsError> {
        let map = java_properties::read(reader).context(PropertiesSyntaxSnafu)?;
        Self::from_map(map)
    }

    /// Loads the first existing candidate file, if none exists the error is of the
    /// [CoreErrorKind::NotFound] kind, so callers can tell it apart from read and parse errors.
    async fn from_dir(dir: &StorePath) -> Result<Self, HatsError> {
        for file_name in Self::FILE_NAMES {
            let file = dir.join(*file_name);
            match file.read_bytes().await {
                Ok(bytes) => {
                    return Self::from_reader(bytes.as_ref())
                        .context(PropertiesFileSnafu { url: file.url() });
                }
                Err(err) if err.kind() == CoreErrorKind::NotFound => {}
                Err(err) => return Err(err.into()),
            }
        }
        MissingPropertiesFileSnafu {
            candidates: Self::FILE_NAMES
                .iter()
                .map(|f| format!("'{f}'"))
                .join(" or "),
            url: dir.url(),
        }
        .fail()
    }
}

/// Representation of the properties of a HATS collection, as read from "collection.properties" file.
/// New fields can be added later.
pub(super) struct CollectionProperties {
    pub hats_primary_table_url: String,
    pub all_indexes: BTreeMap<String, String>,
}

impl Properties for CollectionProperties {
    const FILE_NAMES: &'static [&'static str] = &[COLLECTION_PROPERTIES_FILE];

    fn from_map(map: HashMap<String, String>) -> Result<Self, HatsError> {
        let hats_primary_table_url = required(&map, "hats_primary_table_url")?;
        let all_indexes = map
            .get("all_indexes")
            .map(|s| {
                space_separated_list_to_map(s).context(PropertyOddListSnafu {
                    key: "all_indexes",
                    value: s,
                })
            })
            .transpose()?
            .unwrap_or_default();
        Ok(Self {
            hats_primary_table_url,
            all_indexes,
        })
    }
}

/// "hats.properties" with fallback to the deprecated "properties" file.
const CATALOG_PROPERTIES_FILES: &[&str] = &[HATS_PROPERTIES_FILE, HATS_PROPERTIES_FILE_DEPRECATED];

const DEFAULT_COL_HEALPIX: &str = "_healpix_29";
const DEFAULT_COL_HEALPIX_ORDER: u8 = 29;
const DEFAULT_NPIX_SUFFIX: &str = ".parquet";

pub(super) struct HatsProperties {
    #[allow(dead_code)] // remove when the code is used
    pub nrows: Option<u64>,
    pub col_ra: String,
    pub col_dec: String,
    #[allow(dead_code)]
    pub cols_default: Option<Vec<String>>,
    pub col_healpix: String,
    pub col_healpix_order: u8,
    #[allow(dead_code)] // remove when the code is used
    pub npix_suffix: String,
}

impl Properties for HatsProperties {
    const FILE_NAMES: &'static [&'static str] = CATALOG_PROPERTIES_FILES;

    fn from_map(map: HashMap<String, String>) -> Result<Self, HatsError> {
        let nrows = unsigned(&map, "hats_nrows")?;
        let col_ra = required(&map, "hats_col_ra")?;
        let col_dec = required(&map, "hats_col_dec")?;
        let cols_default = map
            .get("hats_cols_default")
            .map(|s| space_separated_list_to_vec(s));
        let col_healpix = map
            .get("hats_col_healpix")
            .cloned()
            .unwrap_or_else(|| DEFAULT_COL_HEALPIX.to_string());
        let col_healpix_order =
            unsigned(&map, "hats_col_healpix_order")?.unwrap_or(DEFAULT_COL_HEALPIX_ORDER);
        let npix_suffix = map
            .get("hats_npix_suffix")
            .cloned()
            .unwrap_or_else(|| DEFAULT_NPIX_SUFFIX.to_string());
        Ok(Self {
            nrows,
            col_ra,
            col_dec,
            cols_default,
            col_healpix,
            col_healpix_order,
            npix_suffix,
        })
    }
}

pub(super) struct IndexProperties {
    #[allow(dead_code)] // remove when the code is used
    pub hats_primary_table_url: String,
    #[allow(dead_code)] // remove when the code is used
    pub hats_index_column: String,
    #[allow(dead_code)] // remove when the code is used
    pub hats_npix_suffix: String,
}

impl Properties for IndexProperties {
    const FILE_NAMES: &'static [&'static str] = CATALOG_PROPERTIES_FILES;

    fn from_map(map: HashMap<String, String>) -> Result<Self, HatsError> {
        let hats_primary_table_url = required(&map, "hats_primary_table_url")?;
        let hats_index_column = required(&map, "hats_index_column")?;
        let hats_npix_suffix = map
            .get("hats_npix_suffix")
            .cloned()
            .unwrap_or_else(|| DEFAULT_NPIX_SUFFIX.to_string());
        Ok(Self {
            hats_primary_table_url,
            hats_index_column,
            hats_npix_suffix,
        })
    }
}

/// Value of the required property `key`.
fn required(map: &HashMap<String, String>, key: &'static str) -> Result<String, HatsError> {
    map.get(key).cloned().context(MissingPropertySnafu { key })
}

/// Value of the optional unsigned integer property `key`.
fn unsigned<T: std::str::FromStr<Err = std::num::ParseIntError>>(
    map: &HashMap<String, String>,
    key: &'static str,
) -> Result<Option<T>, HatsError> {
    map.get(key)
        .map(|value| {
            value
                .parse()
                .context(PropertyNotUnsignedSnafu { key, value })
        })
        .transpose()
}

fn space_separated_list_to_vec(input: &str) -> Vec<String> {
    input.split_whitespace().map(|s| s.to_string()).collect()
}

/// HATS standard uses a space-separated "key1 value1 key2 value2" list for some fields.
///
/// [None] if the list has an odd number of items.
fn space_separated_list_to_map(input: &str) -> Option<BTreeMap<String, String>> {
    let mut tuples = input.split_whitespace().tuples();
    let result = tuples
        .by_ref()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    (tuples.into_buffer().len() == 0).then_some(result)
}

#[cfg(test)]
#[path = "properties_tests.rs"]
mod tests;

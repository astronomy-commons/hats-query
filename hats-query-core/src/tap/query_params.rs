//! Parameters of TAP queries, see TAP 1.1 section 2.7 and DALI 1.1 section 3.

use crate::CoreErrorKind;
use crate::adql::is_regular_identifier;
use mime::Mime;
use snafu::{OptionExt as _, Snafu, ensure};
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::str::FromStr;
use url::Url;

/// Checked parameters of a TAP query, the same for sync and async jobs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TapQueryParams {
    /// Language of the query text.
    lang: QueryLanguage,
    /// Query text, not blank.
    query: String,
    /// Requested output format.
    response_format: ResponseFormat,
    /// Row limit requested by the client, 0 asks for the metadata only.
    maxrec: Option<u64>,
    /// Client's label of the job, to be returned with the results.
    runid: Option<String>,
    /// Tables uploaded by the client, keyed by their lower-case names.
    uploads: BTreeMap<String, Upload>,
}

impl TapQueryParams {
    /// Parses the request parameters `pairs`, given as (name, value).
    ///
    /// Parameter names are case-insensitive, values are case-sensitive. Unknown parameters are
    /// ignored, including REQUEST and VERSION removed in TAP 1.1. Returns an error if a required
    /// parameter is missing, a single-valued parameter is given more than once, or a value is
    /// invalid.
    pub fn from_pairs<K, V>(
        pairs: impl IntoIterator<Item = (K, V)>,
    ) -> Result<Self, TapQueryParamsError>
    where
        K: AsRef<str>,
        V: AsRef<str>,
    {
        let mut builder = TapQueryParamsBuilder::default();
        for (name, value) in pairs {
            builder.param(name.as_ref(), value.as_ref())?;
        }
        builder.build()
    }

    /// Language of the query text.
    pub fn lang(&self) -> QueryLanguage {
        self.lang
    }

    /// Query text.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Requested output format.
    pub fn response_format(&self) -> ResponseFormat {
        self.response_format
    }

    /// Row limit requested by the client, 0 asks for the metadata only, [None] if not given.
    pub fn maxrec(&self) -> Option<u64> {
        self.maxrec
    }

    /// Client's label of the job, [None] if not given.
    pub fn runid(&self) -> Option<&str> {
        self.runid.as_deref()
    }

    /// Tables uploaded by the client, ordered by their lower-case names.
    pub fn uploads(&self) -> impl Iterator<Item = &Upload> {
        self.uploads.values()
    }
}

/// Collector of TAP query parameters, checking each one as it is added.
#[derive(Debug, Default)]
struct TapQueryParamsBuilder {
    /// Language of the query text.
    lang: Option<QueryLanguage>,
    /// Query text, not blank.
    query: Option<String>,
    /// Requested output format.
    response_format: Option<ResponseFormat>,
    /// Row limit requested by the client.
    maxrec: Option<u64>,
    /// Client's label of the job.
    runid: Option<String>,
    /// Tables uploaded by the client, keyed by their lower-case names.
    uploads: BTreeMap<String, Upload>,
}

impl TapQueryParamsBuilder {
    /// Name of the output format parameter and its TAP 1.0 synonym.
    const FORMAT_NAMES: &str = "RESPONSEFORMAT (or its synonym FORMAT)";

    /// Adds the request parameter `name` with `value`, ignores unknown parameters.
    ///
    /// An UPLOAD value may list several tables separated by ";", as TAP 1.1 section 2.7.6 allows.
    /// Returns an error if the value is invalid, or the single-valued parameter is already set.
    /// Uploaded table names must differ case-insensitively.
    fn param(&mut self, name: &str, value: &str) -> Result<(), TapQueryParamsError> {
        match name.to_ascii_uppercase().as_str() {
            "LANG" => self.lang(value.parse()?),
            "QUERY" => self.query(value.to_owned()),
            // FORMAT is the TAP 1.0 name of RESPONSEFORMAT
            "RESPONSEFORMAT" | "FORMAT" => self.response_format(value.parse()?),
            "MAXREC" => {
                let maxrec = value.parse().ok().context(InvalidSnafu {
                    name: "MAXREC",
                    value,
                    expected: "a non-negative integer",
                })?;
                self.maxrec(maxrec)
            }
            "RUNID" => self.runid(value.to_owned()),
            "UPLOAD" => value
                .split(';')
                .try_for_each(|upload| self.upload(upload.parse()?)),
            _ => Ok(()),
        }
    }

    /// Sets the query language.
    ///
    /// Returns an error if it is already set.
    fn lang(&mut self, lang: QueryLanguage) -> Result<(), TapQueryParamsError> {
        set_once(&mut self.lang, "LANG", lang)
    }

    /// Sets the query text.
    ///
    /// Returns an error if it is blank or already set.
    fn query(&mut self, query: String) -> Result<(), TapQueryParamsError> {
        ensure!(
            !query.trim().is_empty(),
            InvalidSnafu {
                name: "QUERY",
                value: &query,
                expected: "a non-empty query",
            }
        );
        set_once(&mut self.query, "QUERY", query)
    }

    /// Sets the output format.
    ///
    /// Returns an error if it is already set.
    fn response_format(
        &mut self,
        response_format: ResponseFormat,
    ) -> Result<(), TapQueryParamsError> {
        set_once(
            &mut self.response_format,
            Self::FORMAT_NAMES,
            response_format,
        )
    }

    /// Sets the row limit, 0 asks for the metadata only.
    ///
    /// Returns an error if it is already set.
    fn maxrec(&mut self, maxrec: u64) -> Result<(), TapQueryParamsError> {
        set_once(&mut self.maxrec, "MAXREC", maxrec)
    }

    /// Sets the client's label of the job.
    ///
    /// Returns an error if it is longer than 64 characters, the DALI 1.1 section 3.4.6 limit, or
    /// already set.
    fn runid(&mut self, runid: String) -> Result<(), TapQueryParamsError> {
        ensure!(
            runid.chars().count() <= 64,
            InvalidSnafu {
                name: "RUNID",
                value: &runid,
                expected: "at most 64 characters",
            }
        );
        set_once(&mut self.runid, "RUNID", runid)
    }

    /// Adds a table uploaded by the client.
    ///
    /// Returns an error if a table with the same case-insensitive name is already added.
    fn upload(&mut self, upload: Upload) -> Result<(), TapQueryParamsError> {
        match self.uploads.entry(upload.table_name.to_ascii_lowercase()) {
            Entry::Occupied(_) => DuplicateUploadSnafu {
                table: upload.table_name,
            }
            .fail(),
            Entry::Vacant(entry) => {
                entry.insert(upload);
                Ok(())
            }
        }
    }

    /// Checked parameters, VOTable output by default.
    ///
    /// Returns an error if the query language or text is missing.
    fn build(self) -> Result<TapQueryParams, TapQueryParamsError> {
        Ok(TapQueryParams {
            lang: self.lang.context(MissingSnafu { name: "LANG" })?,
            query: self.query.context(MissingSnafu { name: "QUERY" })?,
            response_format: self.response_format.unwrap_or_default(),
            maxrec: self.maxrec,
            runid: self.runid,
            uploads: self.uploads,
        })
    }
}

/// Language of a query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryLanguage {
    /// ADQL 2.1.
    Adql,
}

impl FromStr for QueryLanguage {
    type Err = TapQueryParamsError;

    /// Parses a LANG value, "ADQL" with an optional version, "ADQL-2.1".
    ///
    /// Returns an error for other languages and versions, as TAP 1.1 section 2.7.1 requires.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "ADQL" | "ADQL-2.1" => Ok(Self::Adql),
            _ => InvalidSnafu {
                name: "LANG",
                value,
                expected: "ADQL or ADQL-2.1",
            }
            .fail(),
        }
    }
}

/// Output format of query results.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ResponseFormat {
    /// VOTable with the BINARY2 serialization.
    #[default]
    VotableBinary2,
}

impl ResponseFormat {
    /// Whether the MIME type `value` is VOTable, with the BINARY2 serialization and UTF-8
    /// encoding if given.
    fn is_votable_binary2_mime(value: &str) -> bool {
        value.parse::<Mime>().is_ok_and(|mime| {
            ["application/x-votable+xml", "text/xml"].contains(&mime.essence_str())
                && mime.params().all(|(name, value)| {
                    (name == "serialization" && value == "BINARY2")
                        || (name == mime::CHARSET && value == mime::UTF_8)
                })
        })
    }
}

impl FromStr for ResponseFormat {
    type Err = TapQueryParamsError;

    /// Parses a RESPONSEFORMAT value: the VOTable short name or MIME types from DALI 1.1 section
    /// 3.4.3.
    ///
    /// MIME types and their parameter names are case-insensitive, the only allowed parameters are
    /// "serialization=BINARY2" and "charset=UTF-8".
    /// Returns an error for other values, including the formats not implemented yet.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        ensure!(
            value == "votable" || Self::is_votable_binary2_mime(value),
            InvalidSnafu {
                name: "RESPONSEFORMAT",
                value,
                expected: "votable, application/x-votable+xml or text/xml, the MIME types may \
                    only have the serialization=BINARY2 and charset=UTF-8 parameters",
            }
        );
        Ok(Self::VotableBinary2)
    }
}

/// Table uploaded for a query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upload {
    /// Name to refer to it in the query as TAP_UPLOAD.<name>.
    table_name: String,
    /// Where to get the table from.
    source: UploadSource,
}

impl Upload {
    /// Name to refer to the table in the query as TAP_UPLOAD.<name>.
    pub fn table_name(&self) -> &str {
        &self.table_name
    }

    /// Where to get the table from.
    pub fn source(&self) -> &UploadSource {
        &self.source
    }
}

impl FromStr for Upload {
    type Err = TapQueryParamsError;

    /// Parses an UPLOAD value, "<table name>,<URI>".
    ///
    /// Returns an error if the table name isn't an ADQL regular identifier, as TAP 1.1 section
    /// 2.7.6 requires, or the URI is malformed.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value
            .split_once(',')
            .and_then(|(table_name, uri)| {
                Some(Self {
                    table_name: is_regular_identifier(table_name).then(|| table_name.to_owned())?,
                    source: UploadSource::from_uri(uri)?,
                })
            })
            .context(InvalidSnafu {
                name: "UPLOAD",
                value,
                expected: "<table name>,<URI>, where the table name is an ADQL regular \
                    identifier: Latin letters, digits and underscores, starting with a letter, not \
                    a reserved keyword",
            })
    }
}

/// Location of an uploaded table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadSource {
    /// URL of a scheme other than param and vos, e.g. "https://example.com/t.xml".
    Url(Url),
    /// Part of the multipart/form-data request, by its name: "param:<name>".
    Inline(String),
    /// VOSpace URI, "vos:<path>".
    VoSpace(String),
}

impl UploadSource {
    /// Table location given by `uri`, [None] if it is malformed.
    fn from_uri(uri: &str) -> Option<Self> {
        let (scheme, rest) = uri.split_once(':')?;
        let is_scheme = |name: &str| scheme.eq_ignore_ascii_case(name);
        if is_scheme("param") {
            (!rest.is_empty()).then(|| Self::Inline(rest.to_owned()))
        } else if is_scheme("vos") {
            (!rest.is_empty()).then(|| Self::VoSpace(uri.to_owned()))
        } else if uri.trim() == uri {
            Url::parse(uri).ok().map(Self::Url)
        } else {
            None
        }
    }
}

/// Stores `value` of the parameter `name` into the empty `slot`.
///
/// Returns an error if the slot is already filled: DALI 1.1 section 3.2 requires an error for a
/// single-valued parameter given more than once.
fn set_once<T>(
    slot: &mut Option<T>,
    name: &'static str,
    value: T,
) -> Result<(), TapQueryParamsError> {
    ensure!(slot.replace(value).is_none(), RepeatedSnafu { name });
    Ok(())
}

/// Invalid set of TAP query parameters.
///
/// It has no location: it is about the request, not the code, and is compared in tests.
#[derive(Debug, Clone, PartialEq, Eq, Snafu)]
#[snafu(visibility(pub(crate)))]
pub enum TapQueryParamsError {
    /// Absent required parameter.
    #[snafu(display("Parameter {name} is required"))]
    Missing {
        /// Parameter name.
        name: &'static str,
    },
    /// Single-valued parameter given more than once.
    #[snafu(display("Parameter {name} is given more than once, but takes a single value"))]
    Repeated {
        /// Parameter name.
        name: &'static str,
    },
    /// Parameter value outside the allowed ones.
    #[snafu(display("Parameter {name} has invalid value '{value}', expected {expected}"))]
    Invalid {
        /// Parameter name.
        name: &'static str,
        /// Value as given.
        value: String,
        /// Description of allowed values.
        expected: &'static str,
    },
    /// Uploaded table name given by more than one UPLOAD, case-insensitively.
    #[snafu(display(
        "Table name '{table}' is given by more than one UPLOAD parameter, table names must \
        differ case-insensitively"
    ))]
    DuplicateUpload {
        /// Table name, as given by the second UPLOAD.
        table: String,
    },
}

impl TapQueryParamsError {
    /// Category of the error, always invalid user input.
    pub fn kind(&self) -> CoreErrorKind {
        CoreErrorKind::InvalidInput
    }
}

#[cfg(test)]
#[path = "query_params_tests.rs"]
mod tests;

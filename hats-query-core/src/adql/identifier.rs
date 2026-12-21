//! ADQL identifiers.

use crate::adql::dialect::{is_identifier_part, is_identifier_start};
use crate::adql::keywords::is_reserved_keyword;
use crate::adql::version::AdqlVersion;
use datafusion::common::{DataFusionError, Result as DFResult, TableReference};
use std::borrow::Cow;

/// Returns the name as it must be written in ADQL queries.
///
/// Names which are not regular identifiers or are reserved keywords are delimited with double
/// quotes, see ADQL 2.1 Sections 2.1.5 and 2.1.6. Regular identifiers are case-insensitive, so
/// names which are not the same after [`fold_regular_identifier`] are delimited too.
pub(crate) fn delimit_if_needed(name: &str) -> Cow<'_, str> {
    if is_regular_identifier(name) && fold_regular_identifier(name) == name {
        Cow::Borrowed(name)
    } else {
        Cow::Owned(format!("\"{}\"", name.replace('"', "\"\"")))
    }
}

/// The name DataFusion looks for when a regular identifier is in a query.
///
/// Regular identifiers are case-insensitive, DataFusion folds them to lower case when ADQL queries
/// are planned, see [`AdqlContext`](crate::adql::AdqlContext).
pub(crate) fn fold_regular_identifier(name: &str) -> String {
    name.to_ascii_lowercase()
}

/// Returns the schema part of a "schema.table" name, keeping its case and unquoting it.
///
/// Returns an error if the name has no schema part.
pub(crate) fn schema_of(table_name: &str) -> DFResult<String> {
    TableReference::parse_str_normalized(table_name, true)
        .schema()
        .map(ToOwned::to_owned)
        .ok_or_else(|| {
            DataFusionError::Configuration(format!(
                "Table name '{table_name}' must be qualified with a schema, e.g. 'schema.table'"
            ))
        })
}

/// Whether `name` can be written in ADQL queries without double quotes, in any letter case and in
/// any version of ADQL.
///
/// See ADQL 2.1 Section 2.1.5: a regular identifier starts with a Latin letter, has only Latin
/// letters, digits and underscores, and is not a reserved keyword.
pub(crate) fn is_regular_identifier(name: &str) -> bool {
    name.as_bytes()
        .first()
        .copied()
        .is_some_and(is_identifier_start)
        && name.bytes().all(is_identifier_part)
        && !AdqlVersion::ALL
            .iter()
            .any(|&version| is_reserved_keyword(name, version))
}

#[cfg(test)]
#[path = "identifier_tests.rs"]
mod tests;

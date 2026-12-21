//! ADQL identifiers.

use super::dialect::{is_identifier_part, is_identifier_start};
use super::version::AdqlVersion;
use datafusion::common::{DataFusionError, Result as DFResult, TableReference};
use std::borrow::Cow;

/// ADQL 2.1 Section 2.1.3 "SQL reserved keywords", the same in ADQL 2.0. Without END-EXEC, which
/// can't be an identifier anyway.
const SQL_RESERVED_KEYWORDS: &[&str] = &[
    "ABSOLUTE",
    "ACTION",
    "ADD",
    "ALL",
    "ALLOCATE",
    "ALTER",
    "AND",
    "ANY",
    "ARE",
    "AS",
    "ASC",
    "ASSERTION",
    "AT",
    "AUTHORIZATION",
    "AVG",
    "BEGIN",
    "BETWEEN",
    "BIT",
    "BIT_LENGTH",
    "BOTH",
    "BY",
    "CASCADE",
    "CASCADED",
    "CASE",
    "CAST",
    "CATALOG",
    "CHAR",
    "CHARACTER",
    "CHARACTER_LENGTH",
    "CHAR_LENGTH",
    "CHECK",
    "CLOSE",
    "COALESCE",
    "COLLATE",
    "COLLATION",
    "COLUMN",
    "COMMIT",
    "CONNECT",
    "CONNECTION",
    "CONSTRAINT",
    "CONSTRAINTS",
    "CONTINUE",
    "CONVERT",
    "CORRESPONDING",
    "COUNT",
    "CREATE",
    "CROSS",
    "CURRENT",
    "CURRENT_DATE",
    "CURRENT_TIME",
    "CURRENT_TIMESTAMP",
    "CURRENT_USER",
    "CURSOR",
    "DATE",
    "DAY",
    "DEALLOCATE",
    "DECIMAL",
    "DECLARE",
    "DEFAULT",
    "DEFERRABLE",
    "DEFERRED",
    "DELETE",
    "DESC",
    "DESCRIBE",
    "DESCRIPTOR",
    "DIAGNOSTICS",
    "DISCONNECT",
    "DISTINCT",
    "DOMAIN",
    "DOUBLE",
    "DROP",
    "ELSE",
    "END",
    "ESCAPE",
    "EXCEPT",
    "EXCEPTION",
    "EXEC",
    "EXECUTE",
    "EXISTS",
    "EXTERNAL",
    "EXTRACT",
    "FALSE",
    "FETCH",
    "FIRST",
    "FLOAT",
    "FOR",
    "FOREIGN",
    "FOUND",
    "FROM",
    "FULL",
    "GET",
    "GLOBAL",
    "GO",
    "GOTO",
    "GRANT",
    "GROUP",
    "HAVING",
    "HOUR",
    "IDENTITY",
    "IMMEDIATE",
    "IN",
    "INDICATOR",
    "INITIALLY",
    "INNER",
    "INPUT",
    "INSENSITIVE",
    "INSERT",
    "INT",
    "INTEGER",
    "INTERSECT",
    "INTERVAL",
    "INTO",
    "IS",
    "ISOLATION",
    "JOIN",
    "KEY",
    "LANGUAGE",
    "LAST",
    "LEADING",
    "LEFT",
    "LEVEL",
    "LIKE",
    "LOCAL",
    "LOWER",
    "MATCH",
    "MAX",
    "MIN",
    "MINUTE",
    "MODULE",
    "MONTH",
    "NAMES",
    "NATIONAL",
    "NATURAL",
    "NCHAR",
    "NEXT",
    "NO",
    "NOT",
    "NULL",
    "NULLIF",
    "NUMERIC",
    "OCTET_LENGTH",
    "OF",
    "ON",
    "ONLY",
    "OPEN",
    "OPTION",
    "OR",
    "ORDER",
    "OUTER",
    "OUTPUT",
    "OVERLAPS",
    "PAD",
    "PARTIAL",
    "POSITION",
    "PRECISION",
    "PREPARE",
    "PRESERVE",
    "PRIMARY",
    "PRIOR",
    "PRIVILEGES",
    "PROCEDURE",
    "PUBLIC",
    "READ",
    "REAL",
    "REFERENCES",
    "RELATIVE",
    "RESTRICT",
    "REVOKE",
    "RIGHT",
    "ROLLBACK",
    "ROWS",
    "SCHEMA",
    "SCROLL",
    "SECOND",
    "SECTION",
    "SELECT",
    "SESSION",
    "SESSION_USER",
    "SET",
    "SIZE",
    "SMALLINT",
    "SOME",
    "SPACE",
    "SQL",
    "SQLCODE",
    "SQLERROR",
    "SQLSTATE",
    "SUBSTRING",
    "SUM",
    "SYSTEM_USER",
    "TABLE",
    "TEMPORARY",
    "THEN",
    "TIME",
    "TIMESTAMP",
    "TIMEZONE_HOUR",
    "TIMEZONE_MINUTE",
    "TO",
    "TRAILING",
    "TRANSACTION",
    "TRANSLATE",
    "TRANSLATION",
    "TRIM",
    "TRUE",
    "UNION",
    "UNIQUE",
    "UNKNOWN",
    "UPDATE",
    "UPPER",
    "USAGE",
    "USER",
    "USING",
    "VALUE",
    "VALUES",
    "VARCHAR",
    "VARYING",
    "VIEW",
    "WHEN",
    "WHENEVER",
    "WHERE",
    "WITH",
    "WORK",
    "WRITE",
    "YEAR",
    "ZONE",
];

/// "ADQL reserved keywords" of ADQL 2.0: Section 2.1.2 and the geometrical functions of Section
/// 2.4.1, all reserved in ADQL 2.1 too.
const ADQL_RESERVED_KEYWORDS: &[&str] = &[
    "ABS",
    "ACOS",
    "AREA",
    "ASIN",
    "ATAN",
    "ATAN2",
    "BOX",
    "CEILING",
    "CENTROID",
    "CIRCLE",
    "CONTAINS",
    "COORD1",
    "COORD2",
    "COORDSYS",
    "COS",
    "DEGREES",
    "DISTANCE",
    "EXP",
    "FLOOR",
    "INTERSECTS",
    "LOG",
    "LOG10",
    "MOD",
    "PI",
    "POINT",
    "POLYGON",
    "POWER",
    "RADIANS",
    "RAND",
    "REGION",
    "ROUND",
    "SIN",
    "SQRT",
    "TAN",
    "TOP",
    "TRUNCATE",
];

/// Keywords of ADQL 2.1 Section 2.1.4 "ADQL reserved keywords" which ADQL 2.0 doesn't reserve.
const ADQL21_RESERVED_KEYWORDS: &[&str] = &["BIGINT", "COT", "ILIKE", "IN_UNIT", "OFFSET"];

/// All lists of reserved keywords with the version of ADQL they are reserved since.
const RESERVED_KEYWORDS: &[(AdqlVersion, &[&str])] = &[
    (AdqlVersion::V2_0, SQL_RESERVED_KEYWORDS),
    (AdqlVersion::V2_0, ADQL_RESERVED_KEYWORDS),
    (AdqlVersion::V2_1, ADQL21_RESERVED_KEYWORDS),
];

/// Returns the name as it must be written in ADQL queries.
///
/// Names which are not regular identifiers or are reserved keywords are delimited with double
/// quotes, see ADQL 2.1 Sections 2.1.5 and 2.1.6. Regular identifiers are case-insensitive,
/// and DataFusion folds them to lower case, so names with upper case letters are delimited too.
pub(crate) fn delimit_if_needed(name: &str) -> Cow<'_, str> {
    if is_regular_identifier(name) && !name.chars().any(|ch| ch.is_ascii_uppercase()) {
        Cow::Borrowed(name)
    } else {
        Cow::Owned(format!("\"{}\"", name.replace('"', "\"\"")))
    }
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

/// Whether `name` is a reserved keyword in the given version of ADQL, in any letter case.
pub(super) fn is_reserved_keyword(name: &str, version: AdqlVersion) -> bool {
    RESERVED_KEYWORDS.iter().any(|&(since, keywords)| {
        version >= since
            && keywords
                .iter()
                .any(|keyword| keyword.eq_ignore_ascii_case(name))
    })
}

#[cfg(test)]
#[path = "identifier_tests.rs"]
mod tests;

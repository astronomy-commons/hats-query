//! Reserved keywords of ADQL.
//!
//! The lists follow the sections of the standard. They are sorted, so a word is found by binary
//! search; that they are sorted and written in upper case is checked at compile time.

use crate::adql::version::AdqlVersion;
use datafusion::sql::sqlparser::keywords::{ALL_KEYWORDS, ALL_KEYWORDS_INDEX, Keyword};
use std::cmp::Ordering;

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

const _: () = assert!(is_sorted_upper_case(SQL_RESERVED_KEYWORDS));
const _: () = assert!(is_sorted_upper_case(ADQL_RESERVED_KEYWORDS));
const _: () = assert!(is_sorted_upper_case(ADQL21_RESERVED_KEYWORDS));

/// The version of ADQL which reserves `name`, in any letter case, `None` if no version does.
pub(super) const fn reserved_since(name: &str) -> Option<AdqlVersion> {
    if contains(SQL_RESERVED_KEYWORDS, name) || contains(ADQL_RESERVED_KEYWORDS, name) {
        Some(AdqlVersion::V2_0)
    } else if contains(ADQL21_RESERVED_KEYWORDS, name) {
        Some(AdqlVersion::V2_1)
    } else {
        None
    }
}

/// Whether `name` is a reserved keyword in the given version of ADQL, in any letter case.
pub(super) fn is_reserved_keyword(name: &str, version: AdqlVersion) -> bool {
    reserved_since(name).is_some_and(|since| since <= version)
}

/// A keyword of the grammar, which is reserved by ADQL, created by [`keyword!`].
///
/// A word is the keyword only in the versions of ADQL which reserve it, in other ones it is a
/// regular identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ReservedKeyword {
    keyword: Keyword,
    since: AdqlVersion,
}

impl ReservedKeyword {
    /// Panics unless ADQL reserves the keyword, use [`keyword!`] to check it at compile time.
    pub(super) const fn new(keyword: Keyword) -> Self {
        let Some(since) = reserved_since(keyword_name(keyword)) else {
            panic!("the keyword is not reserved by ADQL");
        };
        Self { keyword, since }
    }

    pub(super) const fn keyword(self) -> Keyword {
        self.keyword
    }

    /// The first version of ADQL which reserves the keyword.
    pub(super) const fn since(self) -> AdqlVersion {
        self.since
    }

    /// The keyword in upper case.
    pub(super) const fn name(self) -> &'static str {
        keyword_name(self.keyword)
    }
}

/// The name of the keyword, as sqlparser has it.
const fn keyword_name(keyword: Keyword) -> &'static str {
    // `ALL_KEYWORDS` are in the order of `Keyword`, which starts with `NoKeyword`
    let Some(index) = (keyword as usize).checked_sub(1) else {
        panic!("NoKeyword is not a keyword");
    };
    assert!(
        ALL_KEYWORDS_INDEX[index] as usize == keyword as usize,
        "sqlparser changed the order of keywords"
    );
    ALL_KEYWORDS[index]
}

/// The [`ReservedKeyword`], it doesn't compile unless ADQL reserves the keyword.
macro_rules! keyword {
    ($name:ident) => {
        const {
            $crate::adql::keywords::ReservedKeyword::new(
                ::datafusion::sql::sqlparser::keywords::Keyword::$name,
            )
        }
    };
}
pub(super) use keyword;

/// Binary search of `name`, in any letter case, in the sorted keywords in upper case.
const fn contains(keywords: &[&str], name: &str) -> bool {
    let (mut low, mut high) = (0, keywords.len());
    while low < high {
        let middle = low + (high - low) / 2;
        match compare_upper_case(keywords[middle].as_bytes(), name.as_bytes()) {
            Ordering::Less => low = middle + 1,
            Ordering::Greater => high = middle,
            Ordering::Equal => return true,
        }
    }
    false
}

const fn is_sorted_upper_case(keywords: &[&str]) -> bool {
    let mut i = 0;
    while i < keywords.len() {
        let keyword = keywords[i].as_bytes();
        let mut j = 0;
        while j < keyword.len() {
            if keyword[j].is_ascii_lowercase() {
                return false;
            }
            j += 1;
        }
        if i > 0 && !compare_upper_case(keywords[i - 1].as_bytes(), keyword).is_lt() {
            return false;
        }
        i += 1;
    }
    true
}

/// Compares the keyword in upper case with the word converted to upper case.
const fn compare_upper_case(keyword: &[u8], word: &[u8]) -> Ordering {
    let mut i = 0;
    while i < keyword.len() && i < word.len() {
        let (left, right) = (keyword[i], word[i].to_ascii_uppercase());
        if left != right {
            return if left < right {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        i += 1;
    }
    if keyword.len() < word.len() {
        Ordering::Less
    } else if keyword.len() > word.len() {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

#[cfg(test)]
#[path = "keywords_tests.rs"]
mod tests;

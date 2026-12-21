//! Helpers for tests of the parser.

use crate::adql::features::AdqlFeatures;
use crate::adql::options::{AdqlLimits, AdqlOptions, FunctionPrefix};
use crate::adql::parser::adql_parser::{Result, parse_adql};
use crate::adql::version::AdqlVersion;

pub(super) const LIMITS: AdqlLimits = AdqlLimits {
    // The default recursion limit of DataFusion's SQL parser
    max_nesting: 51,
    max_operations: 100,
};

/// Prefixes of the functions declared in Lyonetia
const FUNCTION_PREFIXES: &[FunctionPrefix] = &[
    FunctionPrefix::new("ivo_").unwrap(),
    FunctionPrefix::new("eso_").unwrap(),
];

pub(super) const fn options(version: AdqlVersion) -> AdqlOptions {
    AdqlOptions {
        version,
        features: AdqlFeatures::ALL,
        function_prefixes: FUNCTION_PREFIXES,
        limits: LIMITS,
    }
}

/// Parses the query and prints it back as SQL.
pub(super) fn reprint(query: &str, version: AdqlVersion) -> Result<String> {
    parse_adql(query, options(version)).map(|query| query.to_string())
}

/// Checks that the queries are valid in both versions and are printed back with no changes.
pub(super) fn assert_unchanged(queries: &[&str]) {
    for query in queries {
        for &version in AdqlVersion::ALL {
            assert_eq!(reprint(query, version).as_deref(), Ok(*query), "{version}");
        }
    }
}

/// Checks that the queries are valid in ADQL 2.1 only and are printed back with no changes.
pub(super) fn assert_unchanged_since_2_1(queries: &[&str]) {
    for query in queries {
        assert_eq!(reprint(query, AdqlVersion::V2_1).as_deref(), Ok(*query));
        let result = reprint(query, AdqlVersion::V2_0);
        assert!(result.is_err(), "{query}: {result:?}");
    }
}

/// Checks that the queries are invalid in both versions, and the error has the given text.
pub(super) fn assert_invalid(queries: &[(&str, &str)]) {
    for &version in AdqlVersion::ALL {
        assert_invalid_in(version, queries);
    }
}

/// Checks that the queries are invalid in the version, and the error has the given text.
pub(super) fn assert_invalid_in(version: AdqlVersion, queries: &[(&str, &str)]) {
    for (query, message) in queries {
        match reprint(query, version) {
            Ok(output) => panic!("{query} is valid in {version}: {output}"),
            Err(err) => {
                let err = err.to_string();
                assert!(err.contains(message), "{query} in {version}: {err}");
            }
        }
    }
}

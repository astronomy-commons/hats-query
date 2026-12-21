//! Helpers for tests of ADQL.

use crate::Engine;
use crate::adql::features::AdqlFeatures;
use crate::adql::options::{AdqlLimits, AdqlOptions, FunctionPrefix};
use crate::adql::parser::parse_adql;
use crate::adql::version::AdqlVersion;
use datafusion::sql::sqlparser::parser::ParserError;

/// Limits of the service, so tests of deep and long queries check that they are safe.
pub(super) const LIMITS: AdqlLimits = Engine::ADQL_OPTIONS.limits;

/// Prefixes of the functions declared in Lyonetia, there are no functions with them.
const FUNCTION_PREFIXES: &[FunctionPrefix] = &[
    FunctionPrefix::new("ivo_").unwrap(),
    FunctionPrefix::new("eso_").unwrap(),
];

/// Everything ADQL has is allowed.
pub(super) const fn options(version: AdqlVersion) -> AdqlOptions {
    AdqlOptions {
        version,
        features: AdqlFeatures::ALL,
        function_prefixes: FUNCTION_PREFIXES,
        limits: LIMITS,
    }
}

/// The options without the limit of length, to check the other limits with long queries.
pub(super) const fn any_length(options: AdqlOptions) -> AdqlOptions {
    AdqlOptions {
        limits: AdqlLimits {
            max_length: usize::MAX,
            ..options.limits
        },
        ..options
    }
}

/// Parses the query and prints it back as SQL.
pub(super) fn reprint(query: &str, version: AdqlVersion) -> Result<String, ParserError> {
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

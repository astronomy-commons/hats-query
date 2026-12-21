//! Unit tests of [`crate::adql::parser::adql_parser`].

use super::*;
use crate::adql::test_utils::{
    LIMITS, any_length, assert_invalid, assert_invalid_in, assert_unchanged, options, reprint,
};
use crate::tests::lyonetia::{check_case, get_all_test_cases, test_report};

/// Parses Lyonetia queries, checking ADQL grammar only
#[test]
fn lyonetia_grammar() {
    let results = get_all_test_cases()
        .into_iter()
        .map(|case| {
            let result = parse_adql(&case.query, options(case.version));
            check_case(case, result)
        })
        .collect();

    test_report(results);
}

/// Words of other SQL dialects, reserved by sqlparser, are not reserved by ADQL.
#[test]
fn not_reserved_words() {
    for word in [
        "limit",
        "qualify",
        "window",
        "returning",
        "array",
        "lateral",
        "pivot",
        "sample",
        "format",
        "settings",
        "cluster",
        "semi",
        "anti",
        "struct",
        "map",
        "recursive",
        "filter",
        "over",
        "row",
        "replace",
        "type",
        "trim_array",
        "substr",
        "ceil",
        "t",
    ] {
        assert_unchanged(&[
            &format!("SELECT {word} FROM {word}"),
            &format!("SELECT {word}.{word} AS {word} FROM {word} AS {word}"),
            &format!("SELECT ivo_{word}({word}) FROM t ORDER BY {word}"),
        ]);
        for &version in AdqlVersion::ALL {
            assert_eq!(
                reprint(&format!("SELECT a {word} FROM b {word}"), version),
                Ok(format!("SELECT a AS {word} FROM b {word}"))
            );
        }
    }
}

/// Reserved words may be used as names only if delimited, see ADQL 2.1 Section 2.1.6.
#[test]
fn reserved_words() {
    for word in [
        "size", "SIZE", "Date", "year", "user", "value", "zone", "point", "Contains", "distance",
        "area", "log", "Top", "count", "lower", "case",
    ] {
        for query in [
            format!("SELECT {word} FROM t"),
            format!("SELECT t.{word} FROM t"),
            format!("SELECT a AS {word} FROM t"),
            format!("SELECT a {word} FROM t"),
            format!("SELECT a FROM {word}"),
            format!("SELECT a FROM s.{word}"),
            format!("SELECT a FROM t AS {word}"),
            format!("SELECT a FROM t {word}"),
            format!("SELECT a FROM t JOIN u USING ({word})"),
            format!("SELECT a FROM t WHERE {word} = 1"),
            format!("SELECT a FROM t GROUP BY {word}"),
            format!("SELECT a FROM t ORDER BY {word}"),
        ] {
            assert_invalid(&[(&query, "")]);
            assert_eq!(
                reprint(
                    &query.replace(word, &format!("\"{word}\"")),
                    AdqlVersion::V2_1
                )
                .err(),
                None,
                "{query}"
            );
        }
    }
    assert_invalid(&[("SELECT size FROM t", "size, which is a reserved word")]);
}

/// ADQL 2.0 doesn't reserve all the words ADQL 2.1 does.
#[test]
fn reserved_words_of_versions() {
    for word in ["bigint", "cot", "ilike", "in_unit", "offset"] {
        // Keywords are not matched in the version which doesn't reserve them
        for (query, error) in [
            (
                format!("SELECT {word} FROM t AS {word}"),
                "reserved word of ADQL 2.1",
            ),
            (
                format!("SELECT a FROM t {word} WHERE {word} LIKE {word} ORDER BY {word}"),
                "",
            ),
        ] {
            assert_eq!(reprint(&query, AdqlVersion::V2_0), Ok(query.clone()));
            assert_invalid_in(AdqlVersion::V2_1, &[(&query, error)]);
        }
    }
}

#[test]
fn identifiers() {
    assert_unchanged(&[
        r#"SELECT a1_, "_a", "1", "a ""b"" c", "ä" FROM "my schema"."my.table""#,
        "SELECT cat.sch.tab.col, tab.col FROM cat.sch.tab",
        "SELECT cat.sch.tab.*, tab.* FROM cat.sch.tab",
    ]);
    assert_invalid(&[
        ("SELECT _a FROM t", "Unexpected character: _"),
        ("SELECT ä FROM t", "Unexpected character: ä"),
        ("SELECT a$ FROM t", "not in ADQL: $"),
        ("SELECT 1a FROM t", "whitespace"),
        (r#"SELECT "" FROM t"#, "Expected"),
        ("SELECT `a` FROM t", "Unexpected character: `"),
        ("SELECT [a] FROM t", "not in ADQL: ["),
        (r#"SELECT "a FROM t"#, "close delimiter"),
        ("SELECT a.b.c.d.e FROM t", "at most 4 parts"),
        ("SELECT a FROM a.b.c.d", "at most 3 parts"),
        ("SELECT a.b.c.d.* FROM t", "Expected: *"),
        ("SELECT a. FROM t", "FROM, which is a reserved word"),
    ]);
}

#[test]
fn literals() {
    assert_unchanged(&[
        "SELECT 0, 12, 12., 12.5, .5, 1e5, 1.5E-10, 1.E+3, .5e1 FROM t",
        "SELECT '', 'a', 'it''s', 'a \"b\" -- c', '\\' FROM t",
    ]);
    assert_invalid(&[
        ("SELECT 1.2.3 FROM t", "whitespace"),
        ("SELECT 1e FROM t", "whitespace"),
        ("SELECT 10L FROM t", "Invalid number"),
        ("SELECT 1_000 FROM t", "Unexpected character: _"),
        ("SELECT 0x1F FROM t", "not in ADQL: X'1F'"),
        ("SELECT TOP 10a FROM t", "whitespace"),
        ("SELECT 1FROM t", "whitespace"),
        ("SELECT 'a FROM t", "Unterminated"),
        ("SELECT N'a' FROM t", "not in ADQL: N'a'"),
        ("SELECT x'1F' FROM t", "not in ADQL: X'1F'"),
        ("SELECT E'a' FROM t", "found: 'a'"),
        ("SELECT U&'a' FROM t", "not in ADQL: &"),
        ("SELECT $1 FROM t", "not in ADQL: $1"),
        ("SELECT ? FROM t", "not in ADQL: ?"),
    ]);
}

/// Only ADQL 2.0 allows to split a string.
#[test]
fn split_strings() {
    let query = "SELECT 'a' 'b''' -- comment\n 'c' FROM t";
    assert_eq!(
        reprint(query, AdqlVersion::V2_0).as_deref(),
        Ok("SELECT 'ab''c' FROM t")
    );
    assert_invalid_in(AdqlVersion::V2_1, &[(query, "found: 'b''")]);
}

#[test]
fn whitespace_and_comments() {
    for query in [
        "SELECT a,b FROM t WHERE a>1",
        "  SELECT\n\ta\r\n, b\nFROM t\nWHERE a > 1\n",
        "-- 'before\nSELECT a --- a, \"\n, b FROM t WHERE a > 1 -- after",
        "SELECT a, b FROM t WHERE a > 1;",
        "SELECT a, b FROM t WHERE a > 1 ; -- after",
    ] {
        assert_eq!(
            reprint(query, AdqlVersion::V2_1).as_deref(),
            Ok("SELECT a, b FROM t WHERE a > 1"),
            "{query}"
        );
    }
    assert_invalid(&[
        ("SELECT a /* comment */ FROM t", "/* */"),
        ("SELECT a /*! FROM t */ FROM t", "/* */"),
        ("SELECT a # comment\nFROM t", "not in ADQL: #"),
        ("SELECT a FROM t; SELECT b FROM t", "single query"),
        ("SELECT a FROM t;;", "single query"),
        ("", "SELECT"),
        ("-- comment", "SELECT"),
        (";", "SELECT"),
    ]);
}

/// Only queries are supported.
#[test]
fn other_statements() {
    assert_invalid(&[
        ("DROP TABLE t", "SELECT"),
        ("INSERT INTO t SELECT * FROM u", "SELECT"),
        ("CREATE TABLE t (a INTEGER)", "SELECT"),
        ("EXPLAIN SELECT * FROM t", "SELECT"),
        ("VALUES (1)", "SELECT"),
        ("SELECT a INTO u FROM t", "FROM"),
        ("SELECT a FROM t FOR UPDATE", "end of the query"),
    ]);
}

/// Errors have the place in the query.
#[test]
fn error_location() {
    assert_invalid(&[
        // The end of the query is right after its last token
        (
            "SELECT a\nFROM t\n  WHERE a >  -- comment\n",
            "found: EOF at Line: 3, Column: 12",
        ),
        ("", "found: EOF at Line: 1, Column: 1"),
        (
            "SELECT a\nFROM t\n  WHERE > 1",
            "found: > at Line: 3, Column: 9",
        ),
        ("SELECT a\nFROM t\n  WHERE a", "at Line: 3, Column: 9"),
        (
            "SELECT a\nFROM t\n  WHERE MOD(1) = 1",
            "at Line: 3, Column: 9",
        ),
    ]);
}

#[test]
fn length_limit() {
    let query = |length| format!("SELECT a FROM t{}", " ".repeat(length - 15));
    let options = options(AdqlVersion::V2_1);
    let max_length = LIMITS.max_length;
    assert!(parse_adql(&query(max_length), options).is_ok());
    assert_eq!(
        parse_adql(&query(max_length + 1), options),
        Err(ParserError::ParserError(format!(
            "The query is longer than {max_length} bytes"
        )))
    );
}

#[test]
fn recursion_limit() {
    let nesting = |max_nesting| AdqlOptions {
        limits: AdqlLimits {
            max_nesting,
            ..LIMITS
        },
        ..options(AdqlVersion::V2_1)
    };
    let query = "SELECT ((a)) FROM t";
    assert!(parse_adql(query, nesting(2)).is_ok());
    assert_eq!(
        parse_adql(query, nesting(1)),
        Err(ParserError::ParserError(
            "The query is nested too deep, the limit is 1 at Line: 1, Column: 10".to_owned()
        ))
    );
}

/// Queries nested as deep as allowed are parsed without a stack overflow.
#[test]
fn nesting_within_limit() {
    const N: usize = LIMITS.max_nesting;
    for query in [
        format!("SELECT {}1{} FROM t", "(".repeat(N), ")".repeat(N)),
        format!("SELECT {}1{} FROM t", "ABS(".repeat(N), ")".repeat(N)),
        format!(
            "SELECT a FROM t WHERE {}a = 1{}",
            "(".repeat(N),
            ")".repeat(N)
        ),
        format!(
            "SELECT a FROM t WHERE {}a = 1{}",
            "a IN (SELECT a FROM t WHERE ".repeat(N),
            ")".repeat(N)
        ),
        format!(
            "{}SELECT a FROM t{}",
            "SELECT a FROM (".repeat(N),
            ") AS q".repeat(N)
        ),
    ] {
        if let Err(err) = parse_adql(&query, options(AdqlVersion::V2_1)) {
            panic!("{query}: {err}");
        }
    }
}

/// Long chains are not nested, but their number of operators is limited.
#[test]
fn long_chains() {
    for (query, operation, n_per_link) in [
        ("SELECT 1 {} FROM t", "+ 1 ", 1),
        ("SELECT 1 {} FROM t", "* 1 ", 1),
        ("SELECT a {} FROM t", "|| a ", 1),
        ("SELECT a FROM t WHERE a = 0 {}", "OR a = 1 ", 1),
        ("SELECT a FROM t WHERE a = 0 {}", "AND a = 1 ", 1),
        // Each set operation adds both an operator and a table
        ("SELECT a FROM t {}", "UNION SELECT a FROM t ", 2),
        ("SELECT a FROM t {}", "INTERSECT SELECT a FROM t ", 2),
        ("SELECT a FROM t {}", "JOIN t USING (a) ", 1),
        ("SELECT a FROM t {}", ", t ", 1),
    ] {
        let chain = |n| query.replace("{}", &operation.repeat(n));
        let options = any_length(options(AdqlVersion::V2_1));
        let limit = (LIMITS.max_operations - 1) / n_per_link;
        let result = parse_adql(&chain(limit), options);
        assert!(result.is_ok(), "{query}, {operation}: {result:?}");
        // Much longer ones must not overflow the stack
        for n in [limit + 1, 30_000] {
            let err = parse_adql(&chain(n), options).unwrap_err().to_string();
            assert!(
                err.contains("operators and tables"),
                "{query}, {operation}: {err}"
            );
        }
    }
}

/// Whitespaces inside of nested parentheses are not read again at each level, which would make this
/// test take minutes.
#[test]
fn long_whitespace() {
    const N: usize = LIMITS.max_nesting;
    let open = format!("({}", " ".repeat(10_000));
    let query = format!("SELECT {}1{} FROM t", open.repeat(N), ")".repeat(N));
    parse_adql(&query, any_length(options(AdqlVersion::V2_1))).unwrap();
}

/// A query with an optional feature is valid only if the feature is supported.
#[test]
fn optional_features() {
    use crate::adql::features::{AdqlFeature as F, AdqlFeatures};

    for &feature in F::ALL {
        let query = match feature {
            F::Area => "SELECT AREA(c) FROM t",
            F::Box => "SELECT BOX(1, 2, 3, 4) FROM t",
            F::Centroid => "SELECT CENTROID(c) FROM t",
            F::Circle => "SELECT CIRCLE(1, 2, 3) FROM t",
            F::Contains => "SELECT a FROM t WHERE CONTAINS(p, c) = 1",
            F::Coord1 => "SELECT COORD1(p) FROM t",
            F::Coord2 => "SELECT COORD2(p) FROM t",
            F::Coordsys => "SELECT COORDSYS(p) FROM t",
            F::Distance => "SELECT DISTANCE(p, q) FROM t",
            F::Intersects => "SELECT a FROM t WHERE INTERSECTS(c, d) = 1",
            F::Point => "SELECT POINT(1, 2) FROM t",
            F::Polygon => "SELECT POLYGON(1, 2, 3, 4, 5, 6) FROM t",
            F::Region => "SELECT REGION('CIRCLE 1 2 3') FROM t",
            F::Lower => "SELECT LOWER(a) FROM t",
            F::Upper => "SELECT UPPER(a) FROM t",
            F::Ilike => "SELECT a FROM t WHERE a ILIKE 'x'",
            F::With => "WITH q AS (SELECT a FROM t) SELECT a FROM q",
            F::Union => "SELECT a FROM t UNION SELECT a FROM u",
            F::Except => "SELECT a FROM t EXCEPT SELECT a FROM u",
            F::Intersect => "SELECT a FROM t INTERSECT SELECT a FROM u",
            F::Cast => "SELECT CAST(a AS INTEGER) FROM t",
            F::Coalesce => "SELECT COALESCE(a, 1) FROM t",
            F::InUnit => "SELECT IN_UNIT(a, 'deg') FROM t",
            F::Offset => "SELECT a FROM t OFFSET 1",
        };
        let with_features = |features| AdqlOptions {
            features,
            ..options(AdqlVersion::V2_1)
        };
        let supported = AdqlFeatures::of(&[feature]);
        assert!(
            parse_adql(query, with_features(supported)).is_ok(),
            "{query}"
        );
        let all_others = AdqlFeatures::ALL.without(feature);
        let err = parse_adql(query, with_features(all_others))
            .unwrap_err()
            .to_string();
        assert!(
            err.contains(&format!("{} is an optional feature", feature.name())),
            "{query}: {err}"
        );
    }
}

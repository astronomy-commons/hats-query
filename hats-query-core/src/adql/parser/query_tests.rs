//! Unit tests of [`crate::adql::parser::query`].

use crate::adql::parser::test_utils::{assert_invalid, assert_unchanged, reprint};
use crate::adql::version::AdqlVersion;

#[test]
fn select_list() {
    assert_unchanged(&[
        "SELECT * FROM t",
        "SELECT DISTINCT a, t.*, s.t.*, b AS c, 1 + 1 AS d FROM t",
        "SELECT a, * FROM t",
    ]);
    for (query, expected) in [
        ("SELECT ALL a b FROM t", "SELECT a AS b FROM t"),
        ("select all(a+b)X from t", "SELECT (a + b) AS X FROM t"),
        (r#"SELECT a"b"FROM t"#, r#"SELECT a AS "b" FROM t"#),
    ] {
        assert_eq!(reprint(query, AdqlVersion::V2_1).as_deref(), Ok(expected));
    }
    assert_invalid(&[
        ("SELECT FROM t", "FROM"),
        ("SELECT a, FROM t", "FROM"),
        ("SELECT a AS FROM t", "an alias"),
        ("SELECT a AS 'b' FROM t", "an alias"),
        ("SELECT * AS a FROM t", "Expected: FROM"),
        ("SELECT DISTINCT ALL a FROM t", "ALL"),
        ("SELECT DISTINCT ON (a) a FROM t", "ON"),
        ("SELECT 1", "Expected: FROM"),
    ]);
}

/// TOP is returned as LIMIT.
#[test]
fn top() {
    for (query, expected) in [
        ("SELECT TOP 10 * FROM t", "SELECT * FROM t LIMIT 10"),
        ("select top 4* from t", "SELECT * FROM t LIMIT 4"),
    ] {
        assert_eq!(reprint(query, AdqlVersion::V2_1).as_deref(), Ok(expected));
    }
    assert_invalid(&[
        ("SELECT TOP a FROM t", "an unsigned integer"),
        ("SELECT TOP -1 a FROM t", "an unsigned integer"),
        ("SELECT TOP 1.5 a FROM t", "an unsigned integer"),
        ("SELECT TOP 1e3 a FROM t", "an unsigned integer"),
        ("SELECT TOP (1) a FROM t", "an unsigned integer"),
        ("SELECT TOP 10 PERCENT a b FROM t", "Expected: FROM"),
        ("SELECT TOP 10 DISTINCT a FROM t", "DISTINCT"),
        ("SELECT * FROM t LIMIT 10", "SELECT TOP"),
        (
            "SELECT TOP 9223372036854775808 * FROM t",
            "9223372036854775807",
        ),
        ("SELECT * FROM t FETCH FIRST 10 ROWS ONLY", "FETCH"),
    ]);
}

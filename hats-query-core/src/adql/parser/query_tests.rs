//! Unit tests of [`crate::adql::parser::query`].

use crate::adql::parser::test_utils::{
    assert_invalid, assert_invalid_in, assert_unchanged, assert_unchanged_since_2_1, reprint,
};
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
        (
            "SELECT DISTINCT TOP 0 a FROM t ORDER BY a",
            "SELECT DISTINCT a FROM t ORDER BY a LIMIT 0",
        ),
        ("select top 4* from t", "SELECT * FROM t LIMIT 4"),
        (
            "SELECT TOP 10 * FROM t ORDER BY x OFFSET 100",
            "SELECT * FROM t ORDER BY x LIMIT 10 OFFSET 100",
        ),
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
        ("SELECT * FROM t WHERE a = 1 LIMIT 10", "SELECT TOP"),
        ("SELECT * FROM t ORDER BY a LIMIT 10", "SELECT TOP"),
        (
            "SELECT TOP 9223372036854775808 * FROM t",
            "9223372036854775807",
        ),
        ("SELECT * FROM t FETCH FIRST 10 ROWS ONLY", "FETCH"),
    ]);
}

#[test]
fn clauses() {
    assert_unchanged(&[
        "SELECT a, b FROM t WHERE a > 1 GROUP BY a, t.b HAVING b > 1 ORDER BY a DESC, 2 ASC, c",
        "SELECT a FROM t HAVING a > 1",
    ]);
    assert_unchanged_since_2_1(&[
        "SELECT a FROM t GROUP BY a + 1",
        "SELECT a FROM t GROUP BY 1 + 0, 'a', 1.5",
        "SELECT a FROM t ORDER BY t.a",
        "SELECT a FROM t ORDER BY a + 1, -a DESC",
        "SELECT a FROM t OFFSET 10",
    ]);
    assert_invalid(&[
        ("SELECT a FROM t WHERE", "an expression"),
        ("SELECT a FROM t GROUP a", "Expected: BY"),
        ("SELECT a FROM t GROUP BY", "an expression"),
        ("SELECT a FROM t GROUP BY (a, b)", "Expected: )"),
        ("SELECT a FROM t HAVING a", "a condition"),
        ("SELECT a FROM t ORDER BY a NULLS FIRST", "end of the query"),
        ("SELECT a FROM t ORDER BY a ASC DESC", "end of the query"),
        ("SELECT a FROM t ORDER BY a WHERE a = 1", "end of the query"),
        ("SELECT a FROM t GROUP BY a WHERE a = 1", "end of the query"),
    ]);
    assert_invalid_in(
        AdqlVersion::V2_1,
        &[
            ("SELECT a FROM t OFFSET -1", "an unsigned integer"),
            ("SELECT a FROM t OFFSET 1.5", "an unsigned integer"),
            ("SELECT a FROM t OFFSET 1 ORDER BY a", "end of the query"),
            ("SELECT a FROM t OFFSET 1 ROWS", "end of the query"),
        ],
    );
    assert_invalid_in(
        AdqlVersion::V2_0,
        &[
            ("SELECT a FROM t GROUP BY a + 1", "a column"),
            (
                "SELECT a FROM t ORDER BY a + 1",
                "an unqualified column name",
            ),
            (
                "SELECT a FROM t WHERE a = 1 OFFSET 1",
                "OFFSET requires ADQL 2.1",
            ),
        ],
    );
}

/// Constants are not positions of selected columns, unless they are unsigned integers in ORDER BY.
#[test]
fn constants_are_not_positions() {
    for (query, expected) in [
        (
            "SELECT a FROM t GROUP BY 1, (2), -((+3)), a",
            "SELECT a FROM t GROUP BY CAST(1 AS DOUBLE PRECISION), \
             CAST((2) AS DOUBLE PRECISION), CAST(-((+3)) AS DOUBLE PRECISION), a",
        ),
        (
            "SELECT a FROM t ORDER BY 1, 1.5, (1)",
            "SELECT a FROM t ORDER BY 1, CAST(1.5 AS DOUBLE PRECISION), (1)",
        ),
    ] {
        assert_eq!(reprint(query, AdqlVersion::V2_1).as_deref(), Ok(expected));
    }
    assert_invalid_in(
        AdqlVersion::V2_0,
        &[("SELECT a FROM t GROUP BY 1", "a column")],
    );
}

//! Unit tests of [`crate::adql::parser::table`].

use crate::adql::test_utils::{
    assert_invalid, assert_invalid_in, assert_unchanged, assert_unchanged_since_2_1, reprint,
};
use crate::adql::version::AdqlVersion;

#[test]
fn tables() {
    assert_unchanged(&[
        "SELECT * FROM a, s.b, c.s.d",
        "SELECT * FROM a AS b, s.c d",
        "SELECT * FROM (SELECT * FROM a) AS b, (SELECT * FROM a) c",
    ]);
    assert_invalid(&[
        ("SELECT *", "Expected: FROM"),
        ("SELECT * FROM", "a table name"),
        ("SELECT * FROM a,", "a table name"),
        ("SELECT * FROM a AS", "an alias"),
        ("SELECT * FROM a AS b (c)", "end of the query"),
        ("SELECT * FROM 'a'", "a table name"),
        ("SELECT * FROM f(a)", "end of the query"),
        (
            "SELECT * FROM (SELECT * FROM a)",
            "an alias of the subquery",
        ),
        ("SELECT * FROM (a)", "JOIN"),
        ("SELECT * FROM (a) AS b", "JOIN"),
        ("SELECT * FROM ((SELECT * FROM a) AS b)", "JOIN"),
        (
            "SELECT * FROM LATERAL (SELECT * FROM a) AS b",
            "end of the query",
        ),
    ]);
}

#[test]
fn joins() {
    assert_unchanged(&[
        "SELECT * FROM a JOIN b ON a.x = b.x",
        "SELECT * FROM a INNER JOIN b USING(x, y)",
        "SELECT * FROM a LEFT JOIN b USING(x) LEFT OUTER JOIN c USING(x)",
        "SELECT * FROM a RIGHT JOIN b USING(x) RIGHT OUTER JOIN c USING(x)",
        "SELECT * FROM a NATURAL JOIN b NATURAL INNER JOIN c NATURAL LEFT JOIN d",
        "SELECT * FROM a FULL JOIN b ON (a.x = b.x AND a.y < b.y), c JOIN d USING(x)",
        "SELECT * FROM (a JOIN b USING(x)) JOIN c USING(x)",
        "SELECT * FROM a JOIN (b JOIN c USING(x)) USING(x)",
        "SELECT * FROM ((a JOIN b USING(x)) JOIN c USING(x))",
        "SELECT * FROM ((a JOIN b USING(x)))",
        "SELECT * FROM ((SELECT * FROM a) AS b JOIN c USING(x))",
        "SELECT * FROM a NATURAL JOIN b JOIN c USING(x)",
    ]);
    assert_invalid(&[
        (
            "SELECT * FROM (a JOIN b USING(x)) AS c",
            "has one at Line: 1, Column: 35",
        ),
        ("SELECT * FROM a JOIN b", "ON or USING"),
        ("SELECT * FROM a LEFT JOIN b WHERE a.x = 1", "ON or USING"),
        ("SELECT * FROM a JOIN b JOIN c ON b.x = c.x", "ON or USING"),
        (
            "SELECT * FROM a NATURAL JOIN b ON a.x = b.x",
            "end of the query",
        ),
        (
            "SELECT * FROM a NATURAL JOIN b USING (x)",
            "end of the query",
        ),
        ("SELECT * FROM a CROSS JOIN b", "CROSS"),
        ("SELECT * FROM a OUTER JOIN b USING (x)", "OUTER"),
        (
            "SELECT * FROM a INNER OUTER JOIN b USING (x)",
            "Expected: JOIN",
        ),
        ("SELECT * FROM a JOIN b ON a.x", "a condition"),
        ("SELECT * FROM a JOIN b USING (a.x)", "Expected: )"),
        ("SELECT * FROM a JOIN b USING ()", "a column name"),
        ("SELECT * FROM a LEFT b USING (x)", "Expected: JOIN"),
    ]);
}

/// Join conditions may go after all the tables.
#[test]
fn trailing_conditions() {
    for (from, expected) in [
        (
            "a JOIN b JOIN c USING (x) USING (y)",
            "a JOIN (b JOIN c USING(x)) USING(y)",
        ),
        (
            "a JOIN b JOIN c USING (x) LEFT JOIN d USING (z) USING (y) JOIN e USING (x)",
            "a JOIN (b JOIN c USING(x) LEFT JOIN d USING(z)) USING(y) JOIN e USING(x)",
        ),
        (
            "a JOIN b JOIN c JOIN d USING (x) USING (y) USING (z)",
            "a JOIN (b JOIN (c JOIN d USING(x)) USING(y)) USING(z)",
        ),
        (
            "a JOIN b NATURAL JOIN c USING (x)",
            "a JOIN (b NATURAL JOIN c) USING(x)",
        ),
    ] {
        assert_eq!(
            reprint(&format!("SELECT * FROM {from}"), AdqlVersion::V2_1),
            Ok(format!("SELECT * FROM {expected}"))
        );
    }
}

/// Parentheses are a join or a query, it is not known until the innermost ones end.
#[test]
fn parenthesized_queries() {
    assert_unchanged_since_2_1(&[
        "SELECT * FROM ((SELECT * FROM a)) AS b",
        "SELECT * FROM ((SELECT * FROM a) UNION (SELECT * FROM b)) AS c",
        "SELECT * FROM (((SELECT * FROM a) INTERSECT SELECT * FROM b) EXCEPT SELECT * FROM c) AS d",
        "SELECT * FROM ((SELECT * FROM a) ORDER BY x OFFSET 1) AS b",
        "SELECT * FROM (((SELECT * FROM a) UNION SELECT * FROM b) AS c JOIN d USING(x))",
    ]);
    assert_invalid(&[
        ("SELECT * FROM ((SELECT * FROM a) JOIN b USING (x))", ""),
        ("SELECT * FROM ((SELECT * FROM a), b) AS c", ""),
        ("SELECT * FROM ((a JOIN b USING (x)) c)", "has no alias"),
    ]);
}

/// A subquery may be a join with no SELECT.
#[test]
fn joins_as_subqueries() {
    for join in [
        "a NATURAL JOIN b",
        "a AS x INNER JOIN b USING(id)",
        "a x LEFT JOIN b ON x.id = b.id",
        "c.s.a JOIN s.b USING(id) JOIN d USING(id)",
        "(a JOIN b USING(id)) FULL JOIN c USING(id)",
        "(s.a x JOIN b USING(id)) JOIN c USING(id)",
        "(SELECT * FROM a) AS x NATURAL JOIN b",
        "((SELECT * FROM a) AS x NATURAL JOIN b) JOIN c USING(id)",
        "\"select\" AS \"join\" NATURAL JOIN b",
    ] {
        for &version in AdqlVersion::ALL {
            for predicate in ["id IN", "id NOT IN", "EXISTS", "NOT EXISTS"] {
                assert_eq!(
                    reprint(
                        &format!("SELECT * FROM t WHERE {predicate} ({join})"),
                        version
                    ),
                    Ok(format!(
                        "SELECT * FROM t WHERE {predicate} (SELECT * FROM {join})"
                    ))
                );
            }
        }
    }
    assert_unchanged(&["SELECT * FROM t WHERE id IN (a, b.c) AND id IN ((a), (b + 1))"]);
    assert_invalid(&[
        ("SELECT * FROM t WHERE id IN (a b)", "Expected: )"),
        ("SELECT * FROM t WHERE id IN (a AS b)", "Expected: )"),
        ("SELECT * FROM t WHERE id IN (a JOIN b)", "ON or USING"),
        (
            "SELECT * FROM t WHERE id IN (a NATURAL JOIN b, c)",
            "Expected: )",
        ),
        (
            "SELECT * FROM t WHERE id IN (1 NATURAL JOIN b)",
            "Expected: )",
        ),
        (
            "SELECT * FROM t WHERE id = (a NATURAL JOIN b)",
            "Expected: )",
        ),
        ("a NATURAL JOIN b", "SELECT"),
    ]);
    assert_invalid_in(
        AdqlVersion::V2_1,
        &[
            ("(a NATURAL JOIN b)", "SELECT"),
            ("WITH x AS (a NATURAL JOIN b) SELECT * FROM x", "SELECT"),
            ("SELECT * FROM a UNION (a NATURAL JOIN b)", "SELECT"),
        ],
    );
}

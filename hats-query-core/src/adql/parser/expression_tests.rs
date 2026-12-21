//! Unit tests of [`crate::adql::parser::expression`].

use crate::adql::parser::test_utils::{
    assert_invalid, assert_invalid_in, assert_unchanged, assert_unchanged_since_2_1,
};
use crate::adql::version::AdqlVersion;

#[test]
fn value_expressions() {
    assert_unchanged(&[
        "SELECT a + b - c * d / e FROM t",
        "SELECT -a, +a, -(-a), a * -b, a - -b, -a * b FROM t",
        "SELECT (a), ((a + b)) * 2, (NULL) FROM t",
        "SELECT NULL, 'a' || b || ivo_f(c) || (1 + 2) FROM t",
        "SELECT (a || b) + 1 FROM t",
    ]);
    assert_invalid(&[
        ("SELECT - -a FROM t", "an expression"),
        ("SELECT a + FROM t", "FROM"),
        ("SELECT a b c FROM t", "FROM"),
        ("SELECT (a FROM t", "Expected: )"),
        ("SELECT a) FROM t", "found: )"),
        ("SELECT () FROM t", "an expression"),
        ("SELECT a + b || c FROM t", "a string expression"),
        ("SELECT a || b + c FROM t", "found: +"),
        ("SELECT a || -b FROM t", "an expression"),
        ("SELECT NULL + 1 FROM t", "FROM"),
        ("SELECT 1 + NULL FROM t", "NULL"),
        ("SELECT a % 2 FROM t", "MOD(x, y)"),
        ("SELECT a % 2 FROM t WHERE a LIKE 'x%'", "MOD(x, y)"),
        ("SELECT a & b FROM t", "not in ADQL: &"),
        ("SELECT a | b FROM t", "not in ADQL: |"),
        ("SELECT a ^ b FROM t", "not in ADQL: ^"),
        ("SELECT ~a FROM t", "not in ADQL: ~"),
        ("SELECT a::real FROM t", "not in ADQL: ::"),
        ("SELECT a[1] FROM t", "not in ADQL: ["),
        ("SELECT a == 1 FROM t", "not in ADQL: =="),
        ("SELECT a FROM t WHERE a <=> 1", "not in ADQL: <=>"),
        ("SELECT a -> 'b' FROM t", "not in ADQL: ->"),
        ("SELECT a FROM t WHERE a @> b", "not in ADQL: @>"),
        ("SELECT CASE WHEN a = 1 THEN 2 END FROM t", "CASE"),
        ("SELECT (SELECT a FROM t) FROM t", "scalar subqueries"),
        (
            "SELECT a FROM t WHERE a = (SELECT MAX(a) FROM t)",
            "scalar subqueries",
        ),
    ]);
}

/// Types of operands are checked if they are known from the grammar.
#[test]
fn operand_types() {
    assert_invalid_in(
        AdqlVersion::V2_1,
        &[
            (
                "SELECT LOWER(a) + 1 FROM t",
                "a numeric expression, found: a string",
            ),
            (
                "SELECT -LOWER(a) FROM t",
                "a numeric expression, found: a string",
            ),
            (
                "SELECT 2 * POINT(1, 2) FROM t",
                "a numeric expression, found: a geometry",
            ),
            (
                "SELECT ABS(a) || 'a' FROM t",
                "a string expression, found: a numeric",
            ),
            (
                "SELECT 'a' || POINT(1, 2) FROM t",
                "a string expression, found: a geometry",
            ),
            (
                "SELECT a FROM t WHERE ABS(a) LIKE 'a'",
                "a string expression",
            ),
            ("SELECT a FROM t WHERE a LIKE 1 + 1", "a string expression"),
        ],
    );
}

#[test]
fn predicates() {
    assert_unchanged(&[
        "SELECT a FROM t WHERE a = 1 AND b <> 1 AND c < 1 AND d > 1 AND e <= 1 AND f >= 1",
        "SELECT a FROM t WHERE a = NULL AND 'a' = b AND POINT('', 1, 2) = c",
        "SELECT a FROM t WHERE a BETWEEN -1 AND b + 1 AND c NOT BETWEEN 1 AND 2",
        "SELECT a FROM t WHERE a IN (1, b + 1, 'c') AND a NOT IN ((1), 2)",
        "SELECT a FROM t WHERE a IN (1)",
        "SELECT a FROM t WHERE a IN (SELECT b FROM u) AND a NOT IN (SELECT b FROM u)",
        "SELECT a FROM t WHERE EXISTS (SELECT * FROM u) AND NOT EXISTS (SELECT * FROM u)",
        "SELECT a FROM t WHERE a LIKE 'x%' AND a || b NOT LIKE c || '_'",
        "SELECT a FROM t WHERE a IS NULL AND t.b IS NOT NULL",
    ]);
    assert_unchanged_since_2_1(&["SELECT a FROM t WHERE a ILIKE 'x%' AND a NOT ILIKE b"]);
    assert_invalid_in(
        AdqlVersion::V2_0,
        &[
            (
                "SELECT a FROM t WHERE a ILIKE 'x%'",
                "ILIKE requires ADQL 2.1",
            ),
            (
                "SELECT a FROM t WHERE a NOT ILIKE 'x%'",
                "ILIKE requires ADQL 2.1",
            ),
        ],
    );
    assert_invalid(&[
        ("SELECT a FROM t WHERE a == 1", ""),
        ("SELECT a FROM t WHERE a = b = c", "end of the query"),
        ("SELECT a FROM t WHERE a <=> 1", ""),
        ("SELECT a FROM t WHERE a NOT = 1", "BETWEEN"),
        ("SELECT a FROM t WHERE a BETWEEN 1", "AND"),
        ("SELECT a FROM t WHERE a IN ()", "an expression"),
        ("SELECT a FROM t WHERE a IN 1", "Expected: ("),
        ("SELECT a FROM t WHERE a LIKE 'a' ESCAPE 'b'", "ESCAPE"),
        ("SELECT a FROM t WHERE a IS TRUE", "Expected: NULL"),
        (
            "SELECT a FROM t WHERE a IS DISTINCT FROM b",
            "Expected: NULL",
        ),
        ("SELECT a FROM t WHERE a + 1 IS NULL", "a column before IS"),
        ("SELECT a FROM t WHERE EXISTS (a)", "JOIN"),
    ]);
}

#[test]
fn search_conditions() {
    assert_unchanged(&[
        "SELECT a FROM t WHERE a = 1 OR b = 1 AND NOT c = 1",
        "SELECT a FROM t WHERE (a = 1 OR b = 1) AND NOT (NOT c = 1)",
        "SELECT a FROM t WHERE ((a) = (1))",
        "SELECT a FROM t WHERE (((a + 1) * 2) > 1 AND (b) < 2)",
    ]);
    assert_invalid(&[
        ("SELECT a FROM t WHERE a", "a condition"),
        ("SELECT a FROM t WHERE (a)", "a condition"),
        ("SELECT a FROM t WHERE NOT a", "a condition"),
        ("SELECT a FROM t WHERE a = 1 AND b", "a condition"),
        ("SELECT a FROM t WHERE a OR b = 1", "a condition"),
        (
            "SELECT a FROM t WHERE (a = 1) + 1 = 2",
            "a numeric expression",
        ),
        (
            "SELECT a FROM t WHERE (a = 1) = (b = 1)",
            "a value expression",
        ),
        ("SELECT a FROM t WHERE (a = 1) IN (1)", "a value expression"),
        ("SELECT a FROM t WHERE NOT NOT a = 1", ""),
        (
            "SELECT a FROM t WHERE TRUE",
            "TRUE, which is a reserved word",
        ),
        ("SELECT a = 1 FROM t", "FROM"),
        (
            "SELECT (a = 1) FROM t",
            "a value expression, found: a condition",
        ),
        (
            "SELECT ABS((a = 1)) FROM t",
            "a numeric expression, found: a condition",
        ),
        ("SELECT a FROM t ORDER BY (a = 1)", "found: a condition"),
    ]);
}

/// `!=` and `<>` are the same.
#[test]
fn not_equals() {
    assert_eq!(
        crate::adql::parser::test_utils::reprint("SELECT a FROM t WHERE a != 1", AdqlVersion::V2_1),
        Ok("SELECT a FROM t WHERE a <> 1".to_owned())
    );
}

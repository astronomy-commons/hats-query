//! Unit tests of [`crate::adql::parser::expression`].

use crate::adql::parser::test_utils::{assert_invalid, assert_unchanged};

#[test]
fn value_expressions() {
    assert_unchanged(&[
        "SELECT a + b - c * d / e FROM t",
        "SELECT -a, +a, -(-a), a * -b, a - -b, -a * b FROM t",
        "SELECT (a), ((a + b)) * 2, (NULL) FROM t",
        "SELECT NULL, 'a' || b || c || (1 + 2) FROM t",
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
        ("SELECT a & b FROM t", ""),
        ("SELECT a ^ b FROM t", ""),
        ("SELECT ~a FROM t", ""),
        ("SELECT a::real FROM t", ""),
        ("SELECT a[1] FROM t", ""),
        ("SELECT CASE WHEN a = 1 THEN 2 END FROM t", "CASE"),
    ]);
}

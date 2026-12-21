//! Unit tests of [`crate::adql::parser::table`].

use crate::adql::parser::test_utils::{assert_invalid, assert_unchanged};

#[test]
fn tables() {
    assert_unchanged(&["SELECT * FROM a, s.b, c.s.d", "SELECT * FROM a AS b, s.c d"]);
    assert_invalid(&[
        ("SELECT *", "Expected: FROM"),
        ("SELECT * FROM", "a table name"),
        ("SELECT * FROM a,", "a table name"),
        ("SELECT * FROM a AS", "an alias"),
        ("SELECT * FROM a AS b (c)", "end of the query"),
        ("SELECT * FROM 'a'", "a table name"),
        ("SELECT * FROM f(a)", "end of the query"),
        (
            "SELECT * FROM LATERAL (SELECT * FROM a) AS b",
            "end of the query",
        ),
    ]);
}

//! Unit tests of [`crate::adql::parser::function`].

use crate::adql::test_utils::{
    assert_invalid, assert_invalid_in, assert_unchanged, assert_unchanged_since_2_1, reprint,
};
use crate::adql::version::AdqlVersion;

/// Queries selecting the expressions.
fn select(expressions: &[&str]) -> Vec<String> {
    expressions
        .iter()
        .map(|expression| format!("SELECT {expression} FROM t"))
        .collect()
}

fn as_strs(queries: &[String]) -> Vec<&str> {
    queries.iter().map(String::as_str).collect()
}

fn assert_valid_expressions(expressions: &[&str]) {
    assert_unchanged(&as_strs(&select(expressions)));
}

fn assert_valid_expressions_since_2_1(expressions: &[&str]) {
    assert_unchanged_since_2_1(&as_strs(&select(expressions)));
}

fn assert_invalid_expressions(expressions: &[(&str, &str)]) {
    for (expression, message) in expressions {
        assert_invalid(&[(&format!("SELECT {expression} FROM t"), message)]);
    }
}

#[test]
fn math() {
    for function in [
        "ABS", "ACOS", "ASIN", "ATAN", "CEILING", "COS", "COT", "DEGREES", "EXP", "FLOOR", "LOG",
        "LOG10", "RADIANS", "SIN", "SQRT", "TAN",
    ] {
        assert_valid_expressions(&[&format!("{function}(a + 1)")]);
        assert_invalid_expressions(&[
            (&format!("{function}()"), "1 argument(s), found: 0"),
            (&format!("{function}(a, b)"), "1 argument(s), found: 2"),
        ]);
    }
    for function in ["ATAN2", "MOD", "POWER"] {
        assert_valid_expressions(&[&format!("{function}(a, -1)")]);
        assert_invalid_expressions(&[(&format!("{function}(a)"), "2 argument(s), found: 1")]);
    }
    assert_valid_expressions(&[
        "PI()",
        "RAND()",
        "RAND(5)",
        "ROUND(a)",
        "ROUND(a, 2)",
        "ROUND(a, -2)",
        "TRUNCATE(a)",
        "TRUNCATE(a, +2)",
        "ABS(MAX(a)) * 2",
    ]);
    assert_invalid_expressions(&[
        ("PI(1)", "0 argument(s)"),
        ("PI", "PI, which is a reserved word"),
        ("RAND(-5)", "an unsigned integer literal"),
        ("RAND(a)", "an unsigned integer literal"),
        ("ROUND(a, b)", "an integer literal"),
        ("ROUND(a, 1.5)", "an integer literal"),
        ("ROUND(a, 1, 2)", "1 or 2 argument(s)"),
        ("ABS(*)", ""),
        ("ABS(DISTINCT a)", "DISTINCT"),
        ("ABS(a,)", ""),
        ("ABS(NULL)", "a numeric expression, found: NULL"),
        (r#""ABS"(a)"#, "FROM"),
        (
            "s.abs(a)",
            "ABS, which is a reserved word".to_lowercase().as_str(),
        ),
    ]);
}

#[test]
fn aggregates() {
    assert_valid_expressions(&[
        "COUNT(*), COUNT(a), COUNT(DISTINCT a), COUNT(ALL a)",
        "AVG(a + 1), MIN(a), MAX(a), SUM(DISTINCT a)",
        "COUNT(DISTINCT (a)) + 1",
    ]);
    assert_invalid_expressions(&[
        ("SUM(*)", "an expression"),
        ("COUNT()", "an expression"),
        ("COUNT(a, b)", "Expected: )"),
        ("COUNT(DISTINCT *)", "an expression"),
        ("COUNT(a) OVER (ORDER BY a)", ""),
        ("COUNT(a) FILTER (WHERE a = 1)", ""),
    ]);
}

#[test]
fn geometries() {
    assert_valid_expressions(&[
        "POINT('ICRS', a, b + 1)",
        "POINT(NULL, 1, 2)",
        "CIRCLE('', 1, 2, 3)",
        "BOX('', 1, 2, 3, 4)",
        "POLYGON('', 1, 2, 3, 4, 5, 6)",
        "POLYGON('', 1, 2, 3, 4, 5, 6, 7, 8)",
        "REGION('Circle ICRS 1 2 3')",
        "CENTROID(CIRCLE('', 1, 2, 3))",
        "AREA(a), COORDSYS(a)",
        "COORD1(POINT('', 1, 2)) + COORD2(t.a)",
        "CONTAINS(POINT('', 1, 2), CIRCLE('', 1, 2, 3)) + INTERSECTS(a, b)",
        "DISTANCE(POINT('', 1, 2), a)",
    ]);
    assert_valid_expressions_since_2_1(&[
        "POINT(1, 2)",
        "CIRCLE(1, 2, 3)",
        "CIRCLE(a, 3)",
        "CIRCLE(POINT(1, 2), 3)",
        "CIRCLE('', POINT(1, 2), 3)",
        "CIRCLE(CENTROID(a), 3)",
        "CIRCLE(ivo_point(a), 3)",
        "BOX(1, 2, 3, 4)",
        "BOX(a, 3, 4)",
        "POLYGON(1, 2, 3, 4, 5, 6)",
        "POLYGON(a, POINT(1, 2), ivo_point(b))",
        "POLYGON('', a, b, c, d)",
        "DISTANCE(1, 2, 3, 4)",
        "DISTANCE(CENTROID(a), b)",
        // Any expressions returning points
        "DISTANCE(CAST('1 2' AS POINT), COALESCE(a, b))",
        "COORD1((a)) + COORD2(MAX(a))",
        "CIRCLE(COALESCE(a, b), 1)",
        "POLYGON(a, b, COALESCE(a, b))",
        "AREA(ivo_region(a))",
    ]);
    assert_invalid_expressions(&[
        ("POINT('')", "two coordinates"),
        ("POINT('', 1)", "two coordinates"),
        ("POINT('', 1, 2, 3)", "two coordinates"),
        ("POINT(1, 2, 3)", "POINT to have"),
        ("CIRCLE('', 1, 2)", ""),
        ("CIRCLE(1, 2)", ""),
        ("CIRCLE('', 1, 2, 3, 4)", "a center and 1 size(s)"),
        ("BOX('', 1, 2)", "a center and 2 size(s)"),
        ("BOX('', 1, 2, 3)", ""),
        ("POLYGON('', 1, 2, 3, 4)", "three or more vertices"),
        ("POLYGON('', 1, 2, 3, 4, 5, 6, 7)", "three or more vertices"),
        (
            "POLYGON('', a, POINT('', 1, 2), 1, 2)",
            "three or more vertices",
        ),
        ("REGION()", "1 argument(s)"),
        ("REGION(1 + 1)", "a string"),
        ("CONTAINS(a)", "2 argument(s)"),
        ("COORD1(1)", "a point, found: a literal"),
        ("COORD1((1))", "a point, found: a literal"),
        ("COORD1(a + 1)", "a point, found: a numeric expression"),
        ("DISTANCE('', a)", "a point, found: a literal"),
        (
            "CONTAINS(a, 1 + 1)",
            "a geometry, found: a numeric expression",
        ),
        ("AREA(ABS(1))", "a geometry, found: a numeric expression"),
        ("COORD1(1)", "a point"),
        ("COORD1(CIRCLE('', 1, 2, 3))", "a point"),
        ("DISTANCE(1, 2)", "a point"),
        ("DISTANCE(a, b, c)", "argument(s), found: 3"),
    ]);
    assert_invalid(&[("SELECT a FROM t WHERE CONTAINS(a, b)", "CONTAINS(...) = 1")]);
    assert_invalid_in(
        AdqlVersion::V2_0,
        &[
            ("SELECT POINT(1, 2) FROM t", "a coordinate system string"),
            ("SELECT POINT(a, 1, 2) FROM t", "a coordinate system string"),
        ],
    );
}

/// The argument of REGION is restricted to a literal since ADQL 2.1.
#[test]
fn region() {
    let query = "SELECT REGION('Circle ' || a) FROM t";
    assert_eq!(reprint(query, AdqlVersion::V2_0), Ok(query.to_owned()));
    assert_invalid_in(AdqlVersion::V2_1, &[(query, "a string literal")]);
}

#[test]
fn optional_functions() {
    assert_valid_expressions_since_2_1(&[
        "LOWER(a), UPPER('a' || b)",
        "COALESCE(a), COALESCE(a, NULL, 'b')",
        "IN_UNIT(a, 'deg')",
    ]);
    for expression in [
        "LOWER(a)",
        "COALESCE(a)",
        "CAST(a AS REAL)",
        "IN_UNIT(a, 'deg')",
    ] {
        let query = format!("SELECT {expression} FROM t");
        assert_invalid_in(AdqlVersion::V2_0, &[(&query, "requires ADQL 2.1")]);
    }
    assert_invalid_in(
        AdqlVersion::V2_1,
        &[
            ("SELECT LOWER(a, b) FROM t", "1 argument(s)"),
            ("SELECT LOWER(1 + 1) FROM t", "a string expression"),
            ("SELECT COALESCE() FROM t", "at least one argument"),
            ("SELECT IN_UNIT(a) FROM t", "2 argument(s)"),
            ("SELECT IN_UNIT(a, b) FROM t", "a string literal"),
            (
                "SELECT IN_UNIT(LOWER(a), 'deg') FROM t",
                "a numeric expression",
            ),
        ],
    );
}

#[test]
fn cast() {
    assert_valid_expressions_since_2_1(&[
        "CAST(a AS CHAR), CAST(a AS CHAR(5)), CAST(a AS VARCHAR), CAST(a AS VARCHAR(5))",
        "CAST(a AS SMALLINT), CAST(a AS INTEGER), CAST(a AS BIGINT)",
        "CAST(a AS REAL), CAST(a AS DOUBLE PRECISION), CAST(a AS TIMESTAMP)",
        "CAST(a AS POINT), CAST(a AS CIRCLE), CAST(a AS POLYGON)",
        "CAST(NULL AS REAL), CAST(a + 1 AS REAL) + 1",
    ]);
    for target in [
        "NULL",
        "FLOAT",
        "INT",
        "DOUBLE",
        "DATE",
        "BOX",
        "REGION",
        "CLOB",
        "CHAR()",
        "CHAR(a)",
        "CHAR(99999999999999999999)",
        "INTEGER(5)",
        "TIMESTAMP(3)",
        "\"REAL\"",
        "REAL ARRAY",
    ] {
        assert_invalid_in(
            AdqlVersion::V2_1,
            &[(&format!("SELECT CAST(a AS {target}) FROM t"), "")],
        );
    }
    assert_invalid_in(
        AdqlVersion::V2_1,
        &[
            ("SELECT CAST(a, REAL) FROM t", "AS"),
            (
                "SELECT CAST(a AS CHAR(0)) FROM t",
                "Expected: a length greater than 0, found: 0 at Line: 1, Column: 23",
            ),
            ("SELECT CAST(a AS VARCHAR(00)) FROM t", "greater than 0"),
        ],
    );
}

#[test]
fn user_defined() {
    assert_valid_expressions(&[
        "ivo_f(), ivo_f(a), ivo_f(1 + 1, 'a', NULL, POINT('', 1, 2))",
        "eso_f(a) + 1, ESO_F(a) || 'b'",
    ]);
    assert_invalid_expressions(&[
        ("ivo_f(*)", "an expression"),
        ("ivo_f(DISTINCT a)", "DISTINCT"),
        ("ivo_f(a => 1)", ""),
        ("s.ivo_f(a)", "FROM"),
        // Without any of the allowed prefixes
        ("f(a)", "F is not a function of ADQL"),
        (
            "my_f(a)",
            "names of user defined functions start with: ivo_, eso_",
        ),
        // Functions of DataFusion
        ("concat(a, b)", "CONCAT is not a function"),
        ("median(a)", "MEDIAN is not a function"),
        // Reserved by ADQL, but not defined
        ("SUBSTRING(a, 1, 2)", "SUBSTRING is a reserved word"),
        ("NULLIF(a, 1)", "NULLIF is a reserved word"),
        ("TRIM(a)", "TRIM is a reserved word"),
    ]);
}

/// Names of functions and types are case-insensitive, the case of function names is kept.
#[test]
fn case_insensitive() {
    for (expression, expected) in [
        ("cOuNt(distinct a)", "cOuNt(DISTINCT a)"),
        (
            "contains(Point(1, 2), circle(1, 2, 3))",
            "contains(Point(1, 2), circle(1, 2, 3))",
        ),
        ("cast(a as double Precision)", "CAST(a AS DOUBLE PRECISION)"),
        ("Cast(a As point)", "CAST(a AS POINT)"),
        ("in_unit(a, 'deg')", "in_unit(a, 'deg')"),
    ] {
        assert_eq!(
            reprint(&format!("SELECT {expression} FROM t"), AdqlVersion::V2_1),
            Ok(format!("SELECT {expected} FROM t"))
        );
    }
}

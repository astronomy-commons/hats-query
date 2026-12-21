//! Unit tests of [`crate::adql::lower`].

use super::*;
use crate::adql::AdqlVersion;
use crate::adql::parser::parse_adql;
use crate::adql::test_utils::options;

fn lowered(query: &str) -> Result<String, ParserError> {
    let mut query = parse_adql(query, options(AdqlVersion::V2_1))?;
    lower(&mut query)?;
    Ok(query.to_string())
}

/// Constants are not positions of selected columns, unless they are unsigned integers in ORDER BY.
#[test]
fn constants_are_not_positions() {
    for (query, expected) in [
        (
            "SELECT COUNT(*) FROM t GROUP BY 1, (2), -((+3)), 1.5, a",
            "SELECT COUNT(*) FROM t GROUP BY CAST(1 AS DOUBLE PRECISION), \
             CAST((2) AS DOUBLE PRECISION), CAST(-((+3)) AS DOUBLE PRECISION), \
             CAST(1.5 AS DOUBLE PRECISION), a",
        ),
        (
            "SELECT a FROM t ORDER BY 1, 1.5, (1), -1, a, a + 1",
            "SELECT a FROM t ORDER BY 1, CAST(1.5 AS DOUBLE PRECISION), \
             CAST((1) AS DOUBLE PRECISION), CAST(-1 AS DOUBLE PRECISION), a, a + 1",
        ),
        // In subqueries and in operands of set operations too
        (
            "SELECT a FROM t WHERE a IN (SELECT MAX(a) FROM u GROUP BY 1) \
             UNION SELECT COUNT(*) FROM v GROUP BY 2",
            "SELECT a FROM t WHERE a IN (SELECT MAX(a) FROM u GROUP BY CAST(1 AS DOUBLE PRECISION)) \
             UNION SELECT COUNT(*) FROM v GROUP BY CAST(2 AS DOUBLE PRECISION)",
        ),
    ] {
        assert_eq!(lowered(query).as_deref(), Ok(expected));
    }
}

/// `\` is an ordinary character in patterns of LIKE.
#[test]
fn backslashes_in_patterns() {
    for (query, expected) in [
        (
            r"SELECT a FROM t WHERE a LIKE 'C:\d_r%' AND a NOT ILIKE '\'",
            r"SELECT a FROM t WHERE a LIKE 'C:\\d_r%' AND a NOT ILIKE '\\'",
        ),
        (
            "SELECT a FROM t WHERE a LIKE b || '%'",
            r"SELECT a FROM t WHERE a LIKE replace(b || '%', '\', '\\')",
        ),
        (
            "SELECT a FROM t WHERE a LIKE 'a%' OR a IN (SELECT a FROM u WHERE a LIKE b)",
            r"SELECT a FROM t WHERE a LIKE 'a%' OR a IN (SELECT a FROM u WHERE a LIKE replace(b, '\', '\\'))",
        ),
    ] {
        assert_eq!(lowered(query).as_deref(), Ok(expected));
    }
}

#[test]
fn row_counts() {
    let max = i64::MAX;
    for query in [
        format!("SELECT TOP {max} a FROM t"),
        format!("SELECT a FROM t OFFSET {max}"),
    ] {
        assert!(lowered(&query).is_ok(), "{query}");
    }
    let too_many = max as u64 + 1;
    for (query, column) in [
        (format!("SELECT TOP {too_many} a FROM t"), 12),
        (format!("SELECT a FROM t OFFSET {too_many}"), 24),
        (
            format!("SELECT a FROM (SELECT TOP {too_many} a FROM t) AS q"),
            27,
        ),
    ] {
        let err = lowered(&query).unwrap_err().to_string();
        assert!(err.contains(&format!("up to {max}")), "{query}: {err}");
        assert!(err.contains(&format!("Column: {column}")), "{query}: {err}");
    }
}

/// Queries which DataFusion doesn't plan as ADQL means them.
#[test]
fn not_supported() {
    for (query, message) in [
        (
            "SELECT a FROM t INTERSECT ALL SELECT a FROM u",
            "INTERSECT ALL is not supported yet at Line: 1, Column: 38",
        ),
        (
            "SELECT a FROM t UNION (SELECT a FROM u EXCEPT ALL SELECT a FROM v)",
            "EXCEPT ALL is not supported yet at Line: 1, Column: 58",
        ),
        (
            "SELECT a FROM t WHERE a IN (SELECT a FROM u INTERSECT ALL SELECT a FROM v)",
            "INTERSECT ALL is not supported yet",
        ),
        (
            "SELECT a FROM t LEFT JOIN u USING (a)",
            "LEFT OUTER JOIN with USING is not supported yet, use ON instead at Line: 1, Column: 27",
        ),
        (
            "SELECT a FROM t NATURAL RIGHT OUTER JOIN u",
            "RIGHT OUTER JOIN with NATURAL is not supported yet",
        ),
        (
            "SELECT a FROM (t NATURAL FULL JOIN u) JOIN v ON t.a = v.a",
            "FULL OUTER JOIN with NATURAL is not supported yet",
        ),
        (
            "SELECT a FROM (SELECT a FROM t FULL JOIN u USING (a)) AS q",
            "FULL OUTER JOIN with USING is not supported yet",
        ),
    ] {
        let err = lowered(query).unwrap_err().to_string();
        assert!(err.contains(message), "{query}: {err}");
    }
    for query in [
        "SELECT a FROM t UNION ALL SELECT a FROM u",
        "SELECT a FROM t INTERSECT SELECT a FROM u EXCEPT SELECT a FROM v",
        "SELECT a FROM t JOIN u USING (a) NATURAL JOIN v",
        "SELECT a FROM t LEFT JOIN u ON t.a = u.a",
    ] {
        assert!(lowered(query).is_ok(), "{query}");
    }
}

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

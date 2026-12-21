//! Unit tests of [`crate::adql::top`].

use super::*;
use crate::adql::dialect::AdqlDialect;
use datafusion::sql::sqlparser::ast::VisitMut;
use datafusion::sql::sqlparser::parser::Parser;

/// Parses an ADQL query, applies [`TopToLimit`] and prints the query back
fn rewrite(query: &str) -> ControlFlow<&'static str, String> {
    let mut statements = Parser::parse_sql(&AdqlDialect, query).expect("Failed to parse query");
    statements.visit(&mut TopToLimit)?;
    // We assume single statement, because ADQL is a single-statement language
    ControlFlow::Continue(statements[0].to_string())
}

#[test]
fn test_rewrites() {
    let inputs_outputs = [
        ("SELECT TOP 10 * FROM t", "SELECT * FROM t LIMIT 10"),
        (
            "SELECT TOP 0 * FROM t1 JOIN t2 ON t1.id = t2.id",
            "SELECT * FROM t1 JOIN t2 ON t1.id = t2.id LIMIT 0",
        ),
        (
            "SELECT subquery.x * subquery.y AS xy FROM (SELECT TOP 5 * FROM t) AS subquery",
            "SELECT subquery.x * subquery.y AS xy FROM (SELECT * FROM t LIMIT 5) AS subquery",
        ),
        (
            "SELECT TOP 10 * FROM t ORDER BY x OFFSET 100",
            "SELECT * FROM t ORDER BY x LIMIT 10 OFFSET 100",
        ),
        (
            "SELECT TOP 3 a FROM x UNION SELECT a FROM y",
            "(SELECT a FROM x LIMIT 3) UNION SELECT a FROM y",
        ),
        (
            "SELECT a FROM x UNION SELECT TOP 3 a FROM y EXCEPT SELECT TOP 5 a FROM z",
            "SELECT a FROM x UNION (SELECT a FROM y LIMIT 3) EXCEPT (SELECT a FROM z LIMIT 5)",
        ),
    ];
    for (input, expected) in inputs_outputs {
        let result = rewrite(input);
        match result {
            ControlFlow::Continue(output) => {
                assert_eq!(output, expected, "Input query: '{input}'")
            }
            ControlFlow::Break(_) => panic!("Rewrite failed for {input}"),
        }
    }
}

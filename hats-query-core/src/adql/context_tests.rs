//! Unit tests of [`crate::adql::context`].

use super::*;
use crate::adql::test_utils::{any_length, options};
use crate::adql::{AdqlFeatures, AdqlVersion, FunctionPrefix, register_adql};
use datafusion::arrow::array::{AsArray, Float64Array, Int64Array, RecordBatch, StringArray};
use datafusion::arrow::datatypes::Int64Type;
use datafusion::common::{DataFusionError, SchemaError};
use std::sync::Arc;

/// Without prefixes of user defined functions, so there are only functions of the standard.
const OPTIONS: AdqlOptions = AdqlOptions {
    function_prefixes: &[],
    ..options(AdqlVersion::V2_1)
};

/// Planning error caused by a missing table or column
fn is_unknown_name_error(err: &DataFusionError) -> bool {
    match err.find_root() {
        DataFusionError::SchemaError(err, _) => {
            matches!(**err, SchemaError::FieldNotFound { .. })
        }
        DataFusionError::Plan(msg) => msg.starts_with("table '") && msg.ends_with("' not found"),
        _ => false,
    }
}

/// Session with the table `t` of five rows, the case of its last column requires quotes:
///
/// | id | x   | name | Mag |
/// |----|-----|------|-----|
/// | 1  | 0.5 | a    | 10  |
/// | 2  | 1.5 | B    | 20  |
/// | 3  |     | it's | 30  |
/// | 4  | 3.5 | b    | 40  |
/// | 5  | 4.5 | a    | 50  |
fn context() -> SessionContext {
    context_with_config(SessionConfig::new())
}

fn context_with_config(config: SessionConfig) -> SessionContext {
    let ctx = SessionContext::new_with_config(config);
    register_adql(&ctx);
    let batch = RecordBatch::try_from_iter([
        ("id", Arc::new(Int64Array::from(vec![1, 2, 3, 4, 5])) as _),
        (
            "x",
            Arc::new(Float64Array::from(vec![
                Some(0.5),
                Some(1.5),
                None,
                Some(3.5),
                Some(4.5),
            ])) as _,
        ),
        (
            "name",
            Arc::new(StringArray::from(vec!["a", "B", "it's", "b", "a"])) as _,
        ),
        (
            "Mag",
            Arc::new(Int64Array::from(vec![10, 20, 30, 40, 50])) as _,
        ),
    ])
    .unwrap();
    ctx.register_batch("t", batch).unwrap();
    ctx
}

/// Runs the query, returns its first column, which must be integer.
async fn run(query: &str) -> Vec<i64> {
    let batches = async { context().adql(query, OPTIONS).await?.collect().await }
        .await
        .unwrap_or_else(|err| panic!("{query}: {err}"));
    batches
        .iter()
        .flat_map(|batch| {
            batch
                .column(0)
                .as_primitive::<Int64Type>()
                .values()
                .to_vec()
        })
        .collect()
}

#[tokio::test]
async fn results() {
    for (query, expected) in [
        // Rows are limited after sorting and OFFSET
        ("SELECT TOP 2 id FROM t ORDER BY id DESC", vec![5, 4]),
        ("SELECT TOP 2 id FROM t ORDER BY id OFFSET 1", vec![2, 3]),
        ("SELECT id FROM t ORDER BY id OFFSET 3", vec![4, 5]),
        ("SELECT TOP 0 id FROM t", vec![]),
        (
            "SELECT id, x FROM t WHERE x IS NOT NULL ORDER BY 2 DESC",
            vec![5, 4, 2, 1],
        ),
        (
            "SELECT id FROM t ORDER BY MOD(id, 2), -id",
            vec![4, 2, 5, 3, 1],
        ),
        // Precedence of operators
        ("SELECT id + 2 * 3 - -1 FROM t WHERE id = 1", vec![8]),
        ("SELECT (id + 2) * 3 FROM t WHERE id = 1", vec![9]),
        ("SELECT 10 - 3 - 2 FROM t WHERE id = 1", vec![5]),
        (
            "SELECT id FROM t WHERE id = 1 OR id = 2 AND x > 100 ORDER BY id",
            vec![1],
        ),
        (
            "SELECT id FROM t WHERE (id = 1 OR id = 2) AND x > 1 ORDER BY id",
            vec![2],
        ),
        (
            "SELECT id FROM t WHERE NOT id = 1 AND NOT (id > 3) ORDER BY id",
            vec![2, 3],
        ),
        (
            "SELECT id FROM t WHERE id NOT BETWEEN 2 AND 3 AND id < 5 ORDER BY id",
            vec![1, 4],
        ),
        // Strings
        ("SELECT id FROM t WHERE name = 'it''s'", vec![3]),
        ("SELECT id FROM t WHERE name LIKE 'b'", vec![4]),
        // ADQL has no escape character
        (
            r"SELECT id FROM t WHERE 'a\b' LIKE 'a\_'",
            vec![1, 2, 3, 4, 5],
        ),
        (r"SELECT id FROM t WHERE 'a_' LIKE 'a\_'", vec![]),
        (
            r"SELECT id FROM t WHERE 'a\b' LIKE 'a' || '\' || '%' AND id = 1",
            vec![1],
        ),
        (
            "SELECT id FROM t WHERE name ILIKE 'b' ORDER BY id",
            vec![2, 4],
        ),
        ("SELECT id FROM t WHERE name || name = 'BB'", vec![2]),
        // Subqueries
        (
            "SELECT id FROM t WHERE id IN (SELECT TOP 2 id FROM t ORDER BY id DESC) ORDER BY id",
            vec![4, 5],
        ),
        (
            "SELECT id FROM t WHERE NOT EXISTS \
             (SELECT * FROM t AS u WHERE u.id > t.id AND u.name = t.name) ORDER BY id",
            vec![2, 3, 4, 5],
        ),
        (
            "WITH a AS (SELECT id FROM t WHERE id > 1), b AS (SELECT TOP 2 id FROM a ORDER BY id) \
             SELECT id FROM b ORDER BY id DESC",
            vec![3, 2],
        ),
        // A join as a subquery
        (
            "SELECT id FROM t WHERE id IN \
             ((SELECT id FROM t WHERE id > 2) AS a NATURAL JOIN (SELECT id FROM t WHERE id < 5) AS b) \
             ORDER BY id",
            vec![3, 4],
        ),
        (
            "SELECT id FROM t WHERE id = 1 AND EXISTS (t AS a JOIN t AS b ON a.id = b.id + 4)",
            vec![1],
        ),
        (
            "SELECT id FROM t WHERE id = 1 AND EXISTS (t AS a JOIN t AS b ON a.id = b.id + 5)",
            vec![],
        ),
        // Integers in GROUP BY are constants
        ("SELECT COUNT(*) FROM t GROUP BY 1", vec![5]),
        ("SELECT COUNT(*) FROM t GROUP BY -1, +7", vec![5]),
        ("SELECT COUNT(*) FROM t WHERE id > 5 GROUP BY 1", vec![]),
        ("SELECT COUNT(*) FROM t WHERE id > 5", vec![0]),
        (
            "SELECT id FROM t WHERE id < 3 ORDER BY 1.5, id DESC",
            vec![2, 1],
        ),
        // INTERSECT goes first: 1 UNION (2, 3 INTERSECT 3, 4)
        (
            "SELECT id FROM t WHERE id = 1 UNION SELECT id FROM t WHERE id IN (2, 3) \
             INTERSECT SELECT id FROM t WHERE id IN (3, 4) ORDER BY id",
            vec![1, 3],
        ),
        (
            "(SELECT id FROM t WHERE id = 1 UNION SELECT id FROM t WHERE id IN (2, 3)) \
             INTERSECT SELECT id FROM t WHERE id IN (3, 4) ORDER BY id",
            vec![3],
        ),
        // UNION and EXCEPT go from left to right
        (
            "SELECT id FROM t EXCEPT SELECT id FROM t WHERE id > 2 \
             UNION SELECT id FROM t WHERE id = 5 ORDER BY id",
            vec![1, 2, 5],
        ),
        // TOP limits its own operand only
        (
            "SELECT TOP 1 id FROM t WHERE id = 1 UNION ALL SELECT id FROM t ORDER BY id",
            vec![1, 1, 2, 3, 4, 5],
        ),
        // Joins
        (
            "SELECT a.id FROM t AS a JOIN t AS b JOIN t AS c ON b.id = c.id + 1 ON a.id = b.id + 1 \
             ORDER BY a.id",
            vec![3, 4, 5],
        ),
        (
            "SELECT id FROM t NATURAL JOIN (SELECT id FROM t WHERE id < 3) AS u ORDER BY id",
            vec![1, 2],
        ),
        (
            "SELECT a.id FROM ((SELECT id FROM t) AS a JOIN t AS b USING (id)) WHERE b.x > 4",
            vec![5],
        ),
        // Aggregates
        (
            "SELECT COUNT(*) FROM t GROUP BY LOWER(name) HAVING COUNT(*) > 1 ORDER BY LOWER(name)",
            vec![2, 2],
        ),
        ("SELECT COUNT(DISTINCT name) FROM t", vec![4]),
        ("SELECT COUNT(x) FROM t", vec![4]),
        ("SELECT CAST('12' AS BIGINT) FROM t WHERE id = 1", vec![12]),
        ("SELECT COALESCE(NULL, id) FROM t WHERE id = 2", vec![2]),
    ] {
        assert_eq!(run(query).await, expected, "{query}");
    }
}

/// Keywords, functions and regular identifiers are case-insensitive.
#[tokio::test]
async fn case_insensitive() {
    for query in [
        "SELECT TOP 1 ID FROM T WHERE ABS(ID) = 2",
        "select top 1 id from t where abs(id) = 2",
        "SeLeCt ToP 1 Id FrOm T wHeRe AbS(iD) = 2",
        r#"SELECT "id" FROM "t" WHERE T.Id = 2"#,
        "SELECT Alias.ID FROM t AS aLIAS WHERE ALIAS.id = 2",
        "WITH Cte AS (SELECT id AS Num FROM t) SELECT NUM FROM cTE WHERE num = 2",
    ] {
        assert_eq!(run(query).await, [2], "{query}");
    }
}

/// Delimited identifiers are case-sensitive.
#[tokio::test]
async fn case_sensitive() {
    assert_eq!(run(r#"SELECT "Mag" FROM t WHERE id = 1"#).await, [10]);
    assert_eq!(
        run(r#"SELECT "A" FROM (SELECT id AS "A", id + 1 AS a FROM t) AS q WHERE a = 2"#).await,
        [1]
    );
    for query in [
        r#"SELECT "ID" FROM t"#,
        r#"SELECT "mag" FROM t"#,
        "SELECT Mag FROM t",
        r#"SELECT id FROM "T""#,
    ] {
        let err = context().adql(query, OPTIONS).await.unwrap_err();
        assert!(is_unknown_name_error(&err), "{query}: {err}");
    }
}

/// Standard functions are parsed even if they are not implemented, but can't be planned.
#[tokio::test]
async fn not_implemented_function() {
    let query = "SELECT id FROM t WHERE 1 = CONTAINS(POINT(x, x), CIRCLE(1, 2, 3))";
    let err = context()
        .adql(query, OPTIONS)
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("Invalid function"), "{err}");
}

/// Only functions of the standard are available without prefixes, but not ones of DataFusion.
#[tokio::test]
async fn function_prefixes() {
    let ctx = context();
    for function in ["concat(name, name)", "median(x)", "ivo_unknown(id)"] {
        let query = format!("SELECT {function} FROM t");
        let err = ctx.adql(&query, OPTIONS).await.unwrap_err().to_string();
        assert!(err.contains("is not a function of ADQL"), "{query}: {err}");
    }

    const PREFIXES: &[FunctionPrefix] = &[FunctionPrefix::new("ivo_").unwrap()];
    let options = AdqlOptions {
        function_prefixes: PREFIXES,
        ..OPTIONS
    };
    let query = "SELECT ivo_unknown(id) FROM t";
    let err = ctx.adql(query, options).await.unwrap_err();
    assert!(err.to_string().contains("Invalid function"), "{err}");
}

#[tokio::test]
async fn version() {
    let ctx = context();
    let query = "SELECT id AS offset FROM t";
    assert!(ctx.adql(query, OPTIONS).await.is_err());
    assert!(
        ctx.adql(
            query,
            AdqlOptions {
                version: AdqlVersion::V2_0,
                features: AdqlFeatures::ALL,
                ..OPTIONS
            }
        )
        .await
        .is_ok()
    );
}

/// The server must not crash on malicious queries, the default stack of test threads is 2 MiB, the
/// same as of Tokio workers. There is no limit of length, the stack must be safe without it.
#[tokio::test]
async fn deep_nesting() {
    const N: usize = 10_000;
    for query in [
        format!("SELECT {}1{} FROM t", "(".repeat(N), ")".repeat(N)),
        format!("SELECT {}1{} FROM t", "ABS(".repeat(N), ")".repeat(N)),
        format!(
            "SELECT 1 FROM t WHERE {}1 = 1{}",
            "(".repeat(N),
            ")".repeat(N)
        ),
        format!("SELECT 1 FROM {}t{}", "(".repeat(N), ")".repeat(N)),
        format!("{}SELECT 1 FROM t{}", "(".repeat(N), ")".repeat(N)),
        format!("SELECT 1 FROM t {}", "JOIN t ".repeat(N)),
        "SELECT 1 FROM t WHERE id IN (".repeat(N),
        "SELECT 1 FROM (".repeat(N),
    ] {
        let err = context()
            .adql(&query, any_length(OPTIONS))
            .await
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("The query is nested too deep"),
            "{}...: {err}",
            &query[..30]
        );
    }
}

/// Options of DataFusion's SQL planner don't change what an ADQL query means.
#[tokio::test]
async fn sql_planner_options() {
    let mut config = SessionConfig::new();
    let options = &mut config.options_mut().sql_parser;
    options.enable_ident_normalization = false;
    options.support_varchar_with_length = false;
    options.parse_float_as_decimal = true;
    let ctx = context_with_config(config);
    let query = "SELECT ID FROM T WHERE X = 1.5 AND CAST(Name AS VARCHAR(5)) = 'B'";
    let batches = ctx
        .adql(query, OPTIONS)
        .await
        .unwrap()
        .collect()
        .await
        .unwrap();
    let ids = batches[0].column(0).as_primitive::<Int64Type>().values();
    assert_eq!(ids.to_vec(), [2]);
    let types = ctx.adql("SELECT 1.5 FROM t", OPTIONS).await.unwrap();
    assert_eq!(
        types.schema().field(0).data_type(),
        &datafusion::arrow::datatypes::DataType::Float64
    );
}

/// Options of the session are copied only if they are not the ones ADQL requires.
#[test]
fn shared_options() {
    let ctx = context();
    let options = Arc::clone(ctx.state().config().options());
    assert!(Arc::ptr_eq(adql_state(&ctx).config().options(), &options));

    let mut config = SessionConfig::new();
    config.options_mut().sql_parser.parse_float_as_decimal = true;
    let ctx = context_with_config(config);
    let state = adql_state(&ctx);
    assert!(!Arc::ptr_eq(
        state.config().options(),
        ctx.state().config().options()
    ));
    assert!(!state.config().options().sql_parser.parse_float_as_decimal);
}

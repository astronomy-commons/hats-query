//! Planning of ADQL queries with DataFusion.

use crate::adql::lower::lower;
use crate::adql::options::AdqlOptions;
use crate::adql::parser::parse_adql;
use datafusion::common::Result as DFResult;
use datafusion::common::config::SqlParserOptions;
use datafusion::execution::SessionState;
use datafusion::logical_expr::LogicalPlan;
use datafusion::prelude::*;
use datafusion::sql::parser::Statement;
use datafusion::sql::sqlparser::ast::Statement as SqlStatement;

async fn adql_query_to_plan(
    session_context: &SessionContext,
    query: &str,
    options: AdqlOptions,
) -> DFResult<LogicalPlan> {
    let state = adql_state(session_context);
    let mut query = parse_adql(query, options)?;
    lower(&mut query)?;
    let statement = Statement::Statement(Box::new(SqlStatement::Query(Box::new(query))));
    // TODO: ADQL allows repeated names of output columns, like `SELECT a, a FROM t`, but
    // DataFusion requires unique ones
    let plan = state.statement_to_plan(statement).await?;
    // The ADQL grammar has nothing but queries, this is an additional safety check
    SQLOptions::new()
        .with_allow_ddl(false)
        .with_allow_dml(false)
        .with_allow_statements(false)
        .verify_plan(&plan)?;
    Ok(plan)
}

/// The state of the session, with the options of DataFusion's SQL planner which ADQL requires.
///
/// The options are shared by states of the session, so they are copied only if they change.
fn adql_state(session_context: &SessionContext) -> SessionState {
    let mut state = session_context.state();
    let options = &state.config().options().sql_parser;
    let required = adql_sql_parser_options(options);
    if *options != required {
        state.config_mut().options_mut().sql_parser = required;
    }
    state
}

/// The options of DataFusion's SQL planner which ADQL requires.
///
/// All of them are listed, so a new option of DataFusion is not missed.
fn adql_sql_parser_options(options: &SqlParserOptions) -> SqlParserOptions {
    let SqlParserOptions {
        // Set below
        parse_float_as_decimal: _,
        enable_ident_normalization: _,
        support_varchar_with_length: _,
        // Options of DataFusion's SQL parser, which is not used
        enable_options_value_normalization: _,
        dialect: _,
        recursion_limit: _,
        // They change how strings are stored, but not their values
        map_string_types_to_utf8view: _,
        // The places of plan nodes in the query, for diagnostics
        collect_spans: _,
        // ADQL doesn't define the order of nulls
        default_null_ordering: _,
        // Only orderings which can't change the result are removed
        enable_subquery_sort_elimination: _,
    } = options;
    SqlParserOptions {
        // ADQL 2.1 Section 2.1.5: regular identifiers are case-insensitive, DataFusion folds them
        // to lower case, see `fold_regular_identifier`
        enable_ident_normalization: true,
        // ADQL 2.1 Section 4.7: the length of CHAR and VARCHAR may be given in CAST
        support_varchar_with_length: true,
        // Numbers with a fraction are DOUBLE PRECISION, not decimals, which compute differently
        parse_float_as_decimal: false,
        ..options.clone()
    }
}

/// ADQL counterpart of [`SessionContext::sql`]
///
/// DataFusion's own SQL parser can't be replaced, so we parse ADQL ourselves and pass the syntax
/// tree to DataFusion's planner.
pub trait AdqlContext {
    /// Creates a DataFrame for the query.
    fn adql(
        &self,
        query: &str,
        options: AdqlOptions,
    ) -> impl Future<Output = DFResult<DataFrame>> + Send;
}

impl AdqlContext for SessionContext {
    async fn adql(&self, query: &str, options: AdqlOptions) -> DFResult<DataFrame> {
        let plan = adql_query_to_plan(self, query, options).await?;
        self.execute_logical_plan(plan).await
    }
}

#[cfg(test)]
#[path = "context_tests.rs"]
mod tests;

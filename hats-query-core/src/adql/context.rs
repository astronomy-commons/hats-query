//! Planning of ADQL queries with DataFusion.

use crate::adql::lower::lower;
use crate::adql::options::AdqlOptions;
use crate::adql::parser::parse_adql;
use datafusion::common::Result as DFResult;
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
/// The other options don't change what a query means: the order of nulls is not defined by ADQL,
/// and string types change only how strings are stored.
fn adql_state(session_context: &SessionContext) -> SessionState {
    let mut state = session_context.state();
    let options = &mut state.config_mut().options_mut().sql_parser;
    // ADQL 2.1 Section 2.1.5: regular identifiers are case-insensitive, DataFusion folds them to
    // lower case, see `fold_regular_identifier`
    options.enable_ident_normalization = true;
    // ADQL 2.1 Section 4.7: the length of CHAR and VARCHAR may be given in CAST
    options.support_varchar_with_length = true;
    // Numbers with a fraction are DOUBLE PRECISION, not decimals, which compute differently
    options.parse_float_as_decimal = false;
    state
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

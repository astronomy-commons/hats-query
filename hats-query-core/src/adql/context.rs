//! Planning of ADQL queries with DataFusion.

use super::options::AdqlOptions;
use super::parser::parse_adql;
use datafusion::common::Result as DFResult;
use datafusion::logical_expr::LogicalPlan;
use datafusion::prelude::*;
use datafusion::sql::parser::Statement;
use datafusion::sql::sqlparser::ast::Statement as SqlStatement;

async fn adql_query_to_plan(
    session_context: &SessionContext,
    query: &str,
    options: AdqlOptions,
) -> DFResult<LogicalPlan> {
    let state = session_context.state();
    let recursion_limit = state.config_options().sql_parser.recursion_limit.get();
    let query = parse_adql(query, options, recursion_limit)?;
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

/// ADQL counterpart of [`SessionContext::sql`]
///
/// DataFusion's own SQL parser can't be replaced, so we parse ADQL ourselves and pass the syntax
/// tree to DataFusion's planner.
pub trait AdqlContext {
    /// Creates a DataFrame for the query with the default options.
    fn adql(&self, query: &str) -> impl Future<Output = DFResult<DataFrame>> + Send {
        self.adql_with_options(query, AdqlOptions::default())
    }

    /// Creates a DataFrame for the query with the given options.
    fn adql_with_options(
        &self,
        query: &str,
        options: AdqlOptions,
    ) -> impl Future<Output = DFResult<DataFrame>> + Send;
}

impl AdqlContext for SessionContext {
    async fn adql_with_options(&self, query: &str, options: AdqlOptions) -> DFResult<DataFrame> {
        let plan = adql_query_to_plan(self, query, options).await?;
        self.execute_logical_plan(plan).await
    }
}

#[cfg(test)]
#[path = "context_tests.rs"]
mod tests;

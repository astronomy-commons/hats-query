//! Planning of ADQL queries with DataFusion.

use super::lower::lower;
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

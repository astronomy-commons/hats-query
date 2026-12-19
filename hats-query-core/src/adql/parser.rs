//! ADQL query parsing.
//!
//! [`AdqlDialect`] is an sqlparser dialect used with DataFusion's SQL parser. It is a minimal
//! implementation for now: besides identifiers, it relies on sqlparser defaults, so it still
//! accepts non-ADQL syntax (e.g. `LIMIT`), reserves non-ADQL keywords, and doesn't support
//! some ADQL syntax.

use crate::adql::top::TopToLimit;
use datafusion::common::{Result as DFResult, not_impl_err, plan_err};
use datafusion::execution::SessionState;
use datafusion::logical_expr::LogicalPlan;
use datafusion::prelude::*;
use datafusion::sql::parser::{DFParserBuilder, Statement};
use datafusion::sql::sqlparser::ast::VisitMut;
use datafusion::sql::sqlparser::dialect::Dialect;
use std::ops::ControlFlow;

/// sqlparser dialect for ADQL 2.1
#[derive(Debug, Default)]
pub(crate) struct AdqlDialect;

impl Dialect for AdqlDialect {
    /// ADQL 2.1 Section 2.1.3: delimited identifiers are enclosed in double quotes only
    fn is_delimited_identifier_start(&self, ch: char) -> bool {
        ch == '"'
    }

    /// ADQL 2.1 Section 2.1.3: regular identifiers start with a Latin letter
    fn is_identifier_start(&self, ch: char) -> bool {
        ch.is_ascii_alphabetic()
    }

    /// ADQL 2.1 Section 2.1.3: regular identifiers consist of Latin letters, digits and underscores
    fn is_identifier_part(&self, ch: char) -> bool {
        ch.is_ascii_alphanumeric() || ch == '_'
    }
}

/// Parses a single ADQL query into a statement.
fn parse_adql(state: &SessionState, query: &str) -> DFResult<Statement> {
    let recursion_limit = state.config_options().sql_parser.recursion_limit.get();
    let mut statements = DFParserBuilder::new(query)
        .with_dialect(&AdqlDialect)
        .with_recursion_limit(recursion_limit)
        .build()?
        .parse_statements()?;
    if statements.len() > 1 {
        return not_impl_err!("Only a single ADQL query is supported");
    }
    let mut statement = match statements.pop_front() {
        Some(statement) => statement,
        None => return plan_err!("No ADQL query was provided"),
    };
    if let Statement::Statement(sql_statement) = &mut statement
        && let ControlFlow::Break(err_msg) = sql_statement.visit(&mut TopToLimit)
    {
        return plan_err!("{err_msg}");
    }
    Ok(statement)
}

async fn adql_query_to_plan(
    session_context: &SessionContext,
    query: &str,
) -> DFResult<LogicalPlan> {
    let state = session_context.state();
    let statement = parse_adql(&state, query)?;
    let plan = state.statement_to_plan(statement).await?;
    SQLOptions::new()
        .with_allow_ddl(false)
        .with_allow_dml(false)
        .with_allow_statements(false)
        .verify_plan(&plan)?;
    Ok(plan)
}

/// ADQL counterpart of [`SessionContext::sql`]
///
/// DataFusion doesn't support registering custom parser dialects, so we parse with
/// [`AdqlDialect`] ourselves and pass the statement to DataFusion's planner.
pub trait AdqlContext {
    /// Creates a DataFrame for the ADQL query.
    ///
    /// Only read-only queries are allowed: DDL, DML and other statements are rejected.
    fn adql(&self, query: &str) -> impl Future<Output = DFResult<DataFrame>> + Send;
}

impl AdqlContext for SessionContext {
    async fn adql(&self, query: &str) -> DFResult<DataFrame> {
        let plan = adql_query_to_plan(self, query).await?;
        self.execute_logical_plan(plan).await
    }
}

#[cfg(test)]
#[path = "parser_tests.rs"]
mod tests;

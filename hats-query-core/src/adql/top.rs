use datafusion::sql::sqlparser::ast::{
    Expr, LimitClause, Query, SetExpr, TopQuantity, Value, VisitorMut,
};
use std::ops::ControlFlow;

/// An sqlparser AST visitor, which transforms TOP to LIMIT
pub(super) struct TopToLimit;

impl TopToLimit {
    fn set_limit(
        limit_clause: &mut Option<LimitClause>,
        quantity: u64,
    ) -> ControlFlow<&'static str> {
        let new_limit = Some(Expr::value(Value::Number(quantity.to_string(), false)));

        match limit_clause.as_mut() {
            // OFFSET is supported by ADQL, but not LIMIT. We skip the entire processing
            // we want this to be idempotent, and LIMIT must be caught by another visitor.
            Some(LimitClause::LimitOffset { limit: Some(_), .. }) => ControlFlow::Continue(()),
            // Set limit here
            Some(LimitClause::LimitOffset {
                limit: limit @ None,
                ..
            }) => {
                *limit = new_limit;
                ControlFlow::Continue(())
            }
            // Not supported by ADQL
            Some(LimitClause::OffsetCommaLimit { .. }) => ControlFlow::Break(
                "ADQL does not support OFFSET,LIMIT syntax (with comma), use 'SELECT TOP 10 ... FROM ... OFFSET 10' instead",
            ),
            None => {
                *limit_clause = Some(LimitClause::LimitOffset {
                    limit: new_limit,
                    offset: None,
                    limit_by: vec![],
                });
                ControlFlow::Continue(())
            }
        }
    }

    /// Wrap "SELECT TOP ..." with a subquery, so when TOP being converted to LIMIT it occurs in
    /// the right place.
    fn wrap_select_with_top(set_expr: &mut SetExpr) {
        match set_expr {
            SetExpr::SetOperation { left, right, .. } => {
                Self::wrap_select_with_top(left);
                Self::wrap_select_with_top(right);
            }
            // Replace the SELECT with a subquery containing it
            SetExpr::Select(select) if select.top.is_some() => {
                *set_expr = SetExpr::Query(Box::new(Query {
                    with: None,
                    body: Box::new(set_expr.clone()),
                    order_by: None,
                    limit_clause: None,
                    fetch: None,
                    locks: vec![],
                    for_clause: None,
                    settings: None,
                    format_clause: None,
                    pipe_operators: vec![],
                }));
            }
            // Parenthesized operands are queries, they are visited by the visitor
            _ => {}
        }
    }
}

impl VisitorMut for TopToLimit {
    type Break = &'static str;

    fn pre_visit_query(&mut self, query: &mut Query) -> ControlFlow<Self::Break> {
        // The visitor will visit the new subqueries later and convert their TOP
        if let SetExpr::SetOperation { left, right, .. } = query.body.as_mut() {
            Self::wrap_select_with_top(left);
            Self::wrap_select_with_top(right);
        }
        let top = match query.body.as_mut() {
            SetExpr::Select(select) => select.top.take(),
            _ => None,
        };
        // Set limit if given
        if let Some(top) = top {
            // ADQL doesn't support WITH TIES or PERCENT
            if top.with_ties || top.percent {
                return ControlFlow::Break(
                    "ADQL does not support WITH TIES or PERCENT in TOP clause",
                );
            }
            let quantity = match top.quantity {
                Some(TopQuantity::Constant(quantity)) => quantity,
                // ADQL doesn't support expressions in TOP
                Some(TopQuantity::Expr(_)) => {
                    return ControlFlow::Break(
                        "ADQL does not support expressions in TOP clause, specify a constant like TOP 10",
                    );
                }
                // TOP must specify a quantity
                None => {
                    return ControlFlow::Break("TOP clause must specify a quantity, like TOP 10");
                }
            };

            Self::set_limit(&mut query.limit_clause, quantity)
        } else {
            ControlFlow::Continue(())
        }
    }
}

#[cfg(test)]
#[path = "top_tests.rs"]
mod tests;

//! Changes of the syntax tree of an ADQL query, so DataFusion plans it as ADQL means it.
//!
//! The parser returns the syntax tree as SQL means it, these are the places where DataFusion
//! doesn't follow SQL.

use crate::adql::parser::error_at;
use datafusion::sql::sqlparser::ast::{
    CastKind, DataType, Expr, Function, FunctionArg, FunctionArgExpr, FunctionArgumentList,
    FunctionArguments, GroupByExpr, Ident, Join, JoinConstraint, JoinOperator, LimitClause,
    ObjectName, OrderByKind, Query, Select, SetExpr, SetOperator, SetQuantifier, Spanned,
    TableFactor, UnaryOperator, Value, ValueWithSpan, VisitMut, VisitorMut,
};
use datafusion::sql::sqlparser::parser::ParserError;
use std::ops::ControlFlow;

/// Changes the query and all its subqueries, returns an error if DataFusion can't plan it.
pub(super) fn lower(query: &mut Query) -> Result<(), ParserError> {
    match query.visit(&mut Lowering) {
        ControlFlow::Continue(()) => Ok(()),
        ControlFlow::Break(err) => Err(err),
    }
}

struct Lowering;

impl VisitorMut for Lowering {
    type Break = ParserError;

    fn post_visit_query(&mut self, query: &mut Query) -> ControlFlow<ParserError> {
        if let Err(err) = check_set_operations(&query.body) {
            return ControlFlow::Break(err);
        }
        // An unsigned integer in ORDER BY is a position of a column, as in SQL. Other constants are
        // cast, so they are constants whether DataFusion looks for positions before or after it
        // simplifies expressions, as it does in GROUP BY.
        if let Some(order_by) = &mut query.order_by
            && let OrderByKind::Expressions(terms) = &mut order_by.kind
        {
            for term in terms {
                if !is_unsigned_integer(&term.expr) {
                    cast_numeric_constant(&mut term.expr);
                }
            }
        }
        match check_row_counts(query.limit_clause.as_ref()) {
            Ok(()) => ControlFlow::Continue(()),
            Err(err) => ControlFlow::Break(err),
        }
    }

    fn post_visit_select(&mut self, select: &mut Select) -> ControlFlow<ParserError> {
        // DataFusion takes an integer in GROUP BY for a position of a column, which SQL doesn't
        if let GroupByExpr::Expressions(terms, _) = &mut select.group_by {
            terms.iter_mut().for_each(cast_numeric_constant);
        }
        match select
            .from
            .iter()
            .try_for_each(|table| check_joins(&table.joins))
        {
            Ok(()) => ControlFlow::Continue(()),
            Err(err) => ControlFlow::Break(err),
        }
    }

    fn post_visit_table_factor(&mut self, table: &mut TableFactor) -> ControlFlow<ParserError> {
        let TableFactor::NestedJoin {
            table_with_joins, ..
        } = table
        else {
            return ControlFlow::Continue(());
        };
        match check_joins(&table_with_joins.joins) {
            Ok(()) => ControlFlow::Continue(()),
            Err(err) => ControlFlow::Break(err),
        }
    }

    fn post_visit_expr(&mut self, expr: &mut Expr) -> ControlFlow<ParserError> {
        if let Expr::Like {
            pattern,
            escape_char: None,
            ..
        }
        | Expr::ILike {
            pattern,
            escape_char: None,
            ..
        } = expr
        {
            escape_backslashes(pattern);
        }
        ControlFlow::Continue(())
    }
}

/// DataFusion takes `\` in a pattern of LIKE for an escape character, but ADQL has none, so `\` is
/// an ordinary character. It is escaped by itself.
fn escape_backslashes(pattern: &mut Expr) {
    const BACKSLASH: &str = "\\";
    const ESCAPED: &str = "\\\\";

    if let Expr::Value(ValueWithSpan {
        value: Value::SingleQuotedString(string),
        ..
    }) = pattern
    {
        if string.contains(BACKSLASH) {
            *string = string.replace(BACKSLASH, ESCAPED);
        }
        return;
    }
    let string = |value: &str| {
        FunctionArg::Unnamed(FunctionArgExpr::Expr(Expr::value(
            Value::SingleQuotedString(value.to_owned()),
        )))
    };
    let value = std::mem::replace(pattern, Expr::value(Value::Null));
    *pattern = Expr::Function(Function {
        name: ObjectName::from(vec![Ident::new("replace")]),
        uses_odbc_syntax: false,
        parameters: FunctionArguments::None,
        args: FunctionArguments::List(FunctionArgumentList {
            duplicate_treatment: None,
            args: vec![
                FunctionArg::Unnamed(FunctionArgExpr::Expr(value)),
                string(BACKSLASH),
                string(ESCAPED),
            ],
            clauses: vec![],
        }),
        within_group: vec![],
        filter: None,
        null_treatment: None,
        over: None,
    });
}

/// DataFusion plans INTERSECT ALL and EXCEPT ALL as if each row of the left operand was there
/// once, so they return wrong numbers of duplicates.
///
/// Subqueries are visited on their own.
// TODO: count duplicates with ROW_NUMBER() in the logical plan, or fix DataFusion
fn check_set_operations(body: &SetExpr) -> Result<(), ParserError> {
    let SetExpr::SetOperation {
        op,
        set_quantifier,
        left,
        right,
    } = body
    else {
        return Ok(());
    };
    if let (SetOperator::Intersect | SetOperator::Except, SetQuantifier::All) = (op, set_quantifier)
    {
        return Err(error_at(
            format!("{op} ALL is not supported yet"),
            right.span().start,
        ));
    }
    check_set_operations(left)?;
    check_set_operations(right)
}

/// DataFusion doesn't coalesce the columns of USING and NATURAL in outer joins, the column of one
/// table is returned, which may be NULL when the other one is not.
// TODO: coalesce them in the logical plan, or fix DataFusion
fn check_joins(joins: &[Join]) -> Result<(), ParserError> {
    for join in joins {
        let (kind, constraint) = match &join.join_operator {
            JoinOperator::Left(constraint) | JoinOperator::LeftOuter(constraint) => {
                ("LEFT", constraint)
            }
            JoinOperator::Right(constraint) | JoinOperator::RightOuter(constraint) => {
                ("RIGHT", constraint)
            }
            JoinOperator::FullOuter(constraint) => ("FULL", constraint),
            _ => continue,
        };
        let condition = match constraint {
            JoinConstraint::Using(_) => "USING",
            JoinConstraint::Natural => "NATURAL",
            _ => continue,
        };
        return Err(error_at(
            format!("{kind} OUTER JOIN with {condition} is not supported yet, use ON instead"),
            join.relation.span().start,
        ));
    }
    Ok(())
}

/// Casts a numeric constant with any signs and parentheses, so it is not a position of a column.
fn cast_numeric_constant(expr: &mut Expr) {
    let mut inner = &*expr;
    while let Expr::Nested(nested)
    | Expr::UnaryOp {
        op: UnaryOperator::Plus | UnaryOperator::Minus,
        expr: nested,
    } = inner
    {
        inner = nested;
    }
    if !matches!(
        inner,
        Expr::Value(ValueWithSpan {
            value: Value::Number(..),
            ..
        })
    ) {
        return;
    }
    let constant = std::mem::replace(expr, Expr::value(Value::Null));
    *expr = Expr::Cast {
        kind: CastKind::Cast,
        expr: Box::new(constant),
        data_type: DataType::DoublePrecision,
        format: None,
    };
}

fn is_unsigned_integer(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Value(ValueWithSpan {
            value: Value::Number(number, _),
            ..
        }) if number.bytes().all(|byte| byte.is_ascii_digit())
    )
}

/// DataFusion has no larger numbers of rows than `i64::MAX`.
fn check_row_counts(limit_clause: Option<&LimitClause>) -> Result<(), ParserError> {
    let Some(LimitClause::LimitOffset { limit, offset, .. }) = limit_clause else {
        return Ok(());
    };
    for count in limit
        .iter()
        .chain(offset.iter().map(|offset| &offset.value))
    {
        if let Expr::Value(ValueWithSpan {
            value: Value::Number(number, _),
            span,
        }) = count
            && number.parse::<i64>().is_err()
        {
            return Err(error_at(
                format!("Expected: an integer up to {}, found: {number}", i64::MAX),
                span.start,
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "lower_tests.rs"]
mod tests;

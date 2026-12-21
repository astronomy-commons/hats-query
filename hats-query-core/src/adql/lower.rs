//! Changes of the syntax tree of an ADQL query, so DataFusion plans it as ADQL means it.
//!
//! The parser returns the syntax tree as SQL means it, these are the places where DataFusion
//! doesn't follow SQL.

use crate::adql::parser::error_at;
use datafusion::sql::sqlparser::ast::{
    CastKind, DataType, Expr, Function, FunctionArg, FunctionArgExpr, FunctionArgumentList,
    FunctionArguments, GroupByExpr, Ident, LimitClause, ObjectName, OrderByKind, Query, SetExpr,
    UnaryOperator, Value, ValueWithSpan, VisitMut, VisitorMut,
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
        lower_group_by(&mut query.body);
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

/// DataFusion takes an integer in GROUP BY for a position of a column, which SQL doesn't.
///
/// Subqueries are visited on their own.
fn lower_group_by(body: &mut SetExpr) {
    match body {
        SetExpr::Select(select) => {
            if let GroupByExpr::Expressions(terms, _) = &mut select.group_by {
                terms.iter_mut().for_each(cast_numeric_constant);
            }
        }
        SetExpr::SetOperation { left, right, .. } => {
            lower_group_by(left);
            lower_group_by(right);
        }
        _ => {}
    }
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

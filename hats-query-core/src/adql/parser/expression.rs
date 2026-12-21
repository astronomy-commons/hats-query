//! Value expressions.

use super::adql_parser::{AdqlParser, MAX_TABLE_NAME_PARTS, Result, error_at};
use crate::adql::version::AdqlVersion;
use datafusion::sql::sqlparser::ast::{BinaryOperator, Expr, UnaryOperator, Value};
use datafusion::sql::sqlparser::keywords::Keyword;
use datafusion::sql::sqlparser::tokenizer::{Location, Span, Token};

/// What an expression is in the ADQL grammar, it defines where the expression is allowed.
///
/// The type of column references, parenthesized expressions, etc. is not known
/// to the parser, so they are allowed as values of any type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ExpressionKind {
    /// NULL, which is a value expression, but can't be a part of another one without parentheses
    Null,
    /// `<column_reference>`
    Column,
    /// `<unsigned_literal>`, with or without parentheses
    Literal,
    /// Any other `<value_expression_primary>`
    Primary,
    /// `<numeric_value_expression>` which is not a primary
    Numeric,
    /// `<string_value_expression>` which is not a primary
    String,
}

impl ExpressionKind {
    /// Whether it is allowed as `<numeric_value_expression>`.
    pub(super) fn is_numeric(self) -> bool {
        matches!(
            self,
            Self::Column | Self::Literal | Self::Primary | Self::Numeric
        )
    }

    /// Whether it is allowed as `<string_value_expression>`.
    pub(super) fn is_string(self) -> bool {
        matches!(
            self,
            Self::Column | Self::Literal | Self::Primary | Self::String
        )
    }

    fn describe(self) -> &'static str {
        match self {
            Self::Null => "NULL",
            Self::Column => "a column",
            Self::Literal => "a literal",
            Self::Primary => "a value",
            Self::Numeric => "a numeric expression",
            Self::String => "a string expression",
        }
    }
}

/// A parsed expression.
///
/// The syntax tree can only be taken out by one of `into_*` methods, which check that the expression
/// is allowed where it is used.
#[derive(Debug)]
pub(super) struct Expression {
    expr: Expr,
    kind: ExpressionKind,
    /// Where the expression starts
    location: Location,
}

impl Expression {
    pub(super) fn new(expr: Expr, kind: ExpressionKind, location: Location) -> Self {
        Self {
            expr,
            kind,
            location,
        }
    }

    /// Returns an error unless the expression `is_allowed` here, `expected` describes what is.
    pub(super) fn check(&self, is_allowed: bool, expected: &str) -> Result<()> {
        if is_allowed {
            return Ok(());
        }
        Err(error_at(
            format!("Expected: {expected}, found: {}", self.kind.describe()),
            self.location,
        ))
    }

    /// `<value_expression>`
    fn into_value(self) -> Expr {
        self.expr
    }

    /// `<numeric_value_expression>`
    fn into_numeric(self) -> Result<Expr> {
        self.check(self.kind.is_numeric(), "a numeric expression")?;
        Ok(self.expr)
    }

    /// `<string_value_expression>`
    fn into_string(self) -> Result<Expr> {
        self.check(self.kind.is_string(), "a string expression")?;
        Ok(self.expr)
    }

    /// `self op right`, both must be numeric.
    fn join_numbers(self, op: BinaryOperator, right: Self) -> Result<Self> {
        let location = self.location;
        let expr = binary(self.into_numeric()?, op, right.into_numeric()?);
        Ok(Self::new(expr, ExpressionKind::Numeric, location))
    }
}

fn binary(left: Expr, op: BinaryOperator, right: Expr) -> Expr {
    Expr::BinaryOp {
        left: Box::new(left),
        op,
        right: Box::new(right),
    }
}

impl AdqlParser {
    /// `<value_expression>`
    pub(super) fn parse_value_expression(&mut self) -> Result<Expr> {
        Ok(self.parse_operand()?.into_value())
    }

    /// `<value_expression>`
    fn parse_operand(&mut self) -> Result<Expression> {
        let location = self.tokens.location();
        if self.tokens.consume_keyword(Keyword::NULL) {
            return Ok(Expression::new(
                Expr::value(Value::Null),
                ExpressionKind::Null,
                location,
            ));
        }
        let mut left = self.parse_numeric_expression()?;
        while self.tokens.consume(&Token::StringConcat) {
            self.count_operation()?;
            let string = left.into_string()?;
            let right = self.parse_primary()?.into_string()?;
            let expr = binary(string, BinaryOperator::StringConcat, right);
            left = Expression::new(expr, ExpressionKind::String, location);
        }
        Ok(left)
    }

    /// `<numeric_value_expression>` or any other primary
    fn parse_numeric_expression(&mut self) -> Result<Expression> {
        let mut left = self.parse_term()?;
        loop {
            let op = match self.tokens.peek().token {
                Token::Plus => BinaryOperator::Plus,
                Token::Minus => BinaryOperator::Minus,
                _ => return Ok(left),
            };
            self.tokens.advance();
            self.count_operation()?;
            let right = self.parse_term()?;
            left = left.join_numbers(op, right)?;
        }
    }

    /// `<term>` or any other primary
    fn parse_term(&mut self) -> Result<Expression> {
        let mut left = self.parse_factor()?;
        loop {
            let op = match self.tokens.peek().token {
                Token::Mul => BinaryOperator::Multiply,
                Token::Div => BinaryOperator::Divide,
                Token::Mod => {
                    return Err(error_at(
                        "ADQL has no % operator, use MOD(x, y) instead",
                        self.tokens.location(),
                    ));
                }
                _ => return Ok(left),
            };
            self.tokens.advance();
            self.count_operation()?;
            let right = self.parse_factor()?;
            left = left.join_numbers(op, right)?;
        }
    }

    /// `<factor>` or any other primary
    fn parse_factor(&mut self) -> Result<Expression> {
        let location = self.tokens.location();
        let op = match self.tokens.peek().token {
            Token::Plus => UnaryOperator::Plus,
            Token::Minus => UnaryOperator::Minus,
            _ => return self.parse_primary(),
        };
        self.tokens.advance();
        let expr = Expr::UnaryOp {
            op,
            expr: Box::new(self.parse_primary()?.into_numeric()?),
        };
        Ok(Expression::new(expr, ExpressionKind::Numeric, location))
    }

    /// `<value_expression_primary>`
    fn parse_primary(&mut self) -> Result<Expression> {
        let next = self.tokens.peek();
        match &next.token {
            Token::LParen => self.parse_parenthesized_expression(),
            // The flag is always false, see Tokens::new()
            Token::Number(number, long) => {
                let value = Value::Number(number.clone(), *long);
                let span = next.span;
                self.tokens.advance();
                Ok(literal(value, span))
            }
            Token::SingleQuotedString(string) => {
                let string = string.clone();
                let span = next.span;
                self.tokens.advance();
                Ok(self.parse_string_rest(string, span))
            }
            Token::Word(_) => self.parse_column_reference(),
            _ => self.tokens.unexpected("an expression"),
        }
    }

    /// `<value_expression>` in parentheses
    fn parse_parenthesized_expression(&mut self) -> Result<Expression> {
        let location = self.tokens.location();
        let inner = self.parenthesized(Self::parse_operand)?;
        let kind = match inner.kind {
            ExpressionKind::Literal => ExpressionKind::Literal,
            _ => ExpressionKind::Primary,
        };
        let expr = Expr::Nested(Box::new(inner.expr));
        Ok(Expression::new(expr, kind, location))
    }

    /// `<column_reference>`
    fn parse_column_reference(&mut self) -> Result<Expression> {
        let location = self.tokens.location();
        let mut name = self.parse_qualified_name("an expression", MAX_TABLE_NAME_PARTS + 1)?;
        let expr = if name.len() == 1 {
            Expr::Identifier(name.remove(0))
        } else {
            Expr::CompoundIdentifier(name)
        };
        Ok(Expression::new(expr, ExpressionKind::Column, location))
    }

    /// `<character_string_literal>` after its first part.
    ///
    /// ADQL 2.0 allows to split a literal: 'abc' 'def' is the same as 'abcdef'.
    fn parse_string_rest(&mut self, mut string: String, mut span: Span) -> Expression {
        while !self.since(AdqlVersion::V2_1)
            && let next = self.tokens.peek()
            && let Token::SingleQuotedString(part) = &next.token
        {
            string.push_str(part);
            span = span.union(&next.span);
            self.tokens.advance();
        }
        literal(Value::SingleQuotedString(string), span)
    }
}

fn literal(value: Value, span: Span) -> Expression {
    let location = span.start;
    let expr = Expr::Value(value.with_span(span));
    Expression::new(expr, ExpressionKind::Literal, location)
}

#[cfg(test)]
#[path = "expression_tests.rs"]
mod tests;

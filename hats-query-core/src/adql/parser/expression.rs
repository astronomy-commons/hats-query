//! Search conditions and value expressions.

use crate::adql::features::AdqlFeature;
use crate::adql::keywords::keyword;
use crate::adql::parser::adql_parser::{
    AdqlParser, MAX_TABLE_NAME_PARTS, Result, error_at, is_unsigned_decimal,
};
use crate::adql::version::AdqlVersion;
use datafusion::sql::sqlparser::ast::{BinaryOperator, Expr, UnaryOperator, Value, ValueWithSpan};
use datafusion::sql::sqlparser::tokenizer::{Location, Span, Token};

/// What an expression is in the ADQL grammar, it defines where the expression is allowed.
///
/// The type of column references, parenthesized expressions, aggregate functions, etc. is not known
/// to the parser, so they are allowed as values of any type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ExpressionKind {
    /// `<search_condition>`, ADQL has no boolean values, so it is not a value expression
    Condition,
    /// NULL, which is a value expression, but can't be a part of another one without parentheses
    Null,
    /// `<column_reference>`
    Column,
    /// `<unsigned_literal>`, with or without parentheses
    Literal,
    /// Any other `<value_expression_primary>`
    Primary,
    /// `<user_defined_function>`
    UserFunction,
    /// `<numeric_value_expression>` which is not a primary
    Numeric,
    /// `<string_value_expression>` which is not a primary
    String,
    /// `<point_value>`, a `<geometry_value_function>` returning a point
    Point,
    /// CENTROID, which may be used as `<point_value>` since ADQL 2.1 only
    Centroid,
    /// Any other `<geometry_value_function>`
    Geometry,
}

// Kinds are matched exhaustively, so a new one is placed in each of them.
impl ExpressionKind {
    /// Whether it is allowed as `<numeric_value_expression>`.
    pub(super) fn is_numeric(self) -> bool {
        match self {
            Self::Column | Self::Literal | Self::Primary | Self::UserFunction | Self::Numeric => {
                true
            }
            Self::Condition
            | Self::Null
            | Self::String
            | Self::Point
            | Self::Centroid
            | Self::Geometry => false,
        }
    }

    /// Whether it is allowed as `<string_value_expression>`.
    pub(super) fn is_string(self) -> bool {
        match self {
            Self::Column | Self::Literal | Self::Primary | Self::UserFunction | Self::String => {
                true
            }
            Self::Condition
            | Self::Null
            | Self::Numeric
            | Self::Point
            | Self::Centroid
            | Self::Geometry => false,
        }
    }

    /// Whether it is allowed as `<geometry_value_expression>`.
    pub(super) fn is_geometry(self, version: AdqlVersion) -> bool {
        match self {
            Self::Column
            | Self::Literal
            | Self::Primary
            | Self::Point
            | Self::Centroid
            | Self::Geometry => true,
            Self::UserFunction => version >= AdqlVersion::V2_1,
            Self::Condition | Self::Null | Self::Numeric | Self::String => false,
        }
    }

    /// Whether it is allowed as `<coord_value>`.
    ///
    /// The grammar has nothing but columns and functions returning points, but by the text of ADQL
    /// 2.1 it may be any expression returning a point, see Sections 4.2.14 and 4.2.16.
    pub(super) fn is_point(self, version: AdqlVersion) -> bool {
        match self {
            Self::Column | Self::Point => true,
            Self::Primary | Self::UserFunction | Self::Centroid => version >= AdqlVersion::V2_1,
            Self::Condition
            | Self::Null
            | Self::Literal
            | Self::Numeric
            | Self::String
            | Self::Geometry => false,
        }
    }

    fn describe(self) -> &'static str {
        match self {
            Self::Condition => "a condition",
            Self::Null => "NULL",
            Self::Column => "a column",
            Self::Literal => "a literal",
            Self::Primary => "a value",
            Self::UserFunction => "a user defined function",
            Self::Numeric => "a numeric expression",
            Self::String => "a string expression",
            Self::Point | Self::Centroid | Self::Geometry => "a geometry",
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

    fn condition(expr: Expr, location: Location) -> Self {
        Self::new(expr, ExpressionKind::Condition, location)
    }

    pub(super) fn kind(&self) -> ExpressionKind {
        self.kind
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

    /// `<search_condition>`
    fn into_condition(self) -> Result<Expr> {
        self.check(
            self.kind == ExpressionKind::Condition,
            "a condition, like CONTAINS(...) = 1, since ADQL has no boolean values",
        )?;
        Ok(self.expr)
    }

    /// `<value_expression>`
    pub(super) fn into_value(self) -> Result<Expr> {
        self.check(self.kind != ExpressionKind::Condition, "a value expression")?;
        Ok(self.expr)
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

    /// `<column_reference>`, `expected` describes it in the error message.
    fn into_column(self, expected: &str) -> Result<Expr> {
        self.check(self.kind == ExpressionKind::Column, expected)?;
        Ok(self.expr)
    }

    /// Whether it is a column without a table name.
    pub(super) fn is_unqualified_column(&self) -> bool {
        matches!(self.expr, Expr::Identifier(_))
    }

    /// Whether it is a `<character_string_literal>`.
    pub(super) fn is_string_literal(&self) -> bool {
        matches!(
            self.expr,
            Expr::Value(ValueWithSpan {
                value: Value::SingleQuotedString(_),
                ..
            })
        )
    }

    /// Whether it is an `<unsigned_decimal>`.
    pub(super) fn is_unsigned_integer(&self) -> bool {
        is_unsigned_integer_literal(&self.expr)
    }

    /// Whether it is a `<signed_integer>`.
    pub(super) fn is_signed_integer(&self) -> bool {
        match &self.expr {
            Expr::UnaryOp {
                op: UnaryOperator::Plus | UnaryOperator::Minus,
                expr,
            } => is_unsigned_integer_literal(expr),
            expr => is_unsigned_integer_literal(expr),
        }
    }

    /// `self op right`, both must be conditions.
    fn join_conditions(self, op: BinaryOperator, right: Self) -> Result<Self> {
        let location = self.location;
        let expr = binary(self.into_condition()?, op, right.into_condition()?);
        Ok(Self::condition(expr, location))
    }

    /// `self op right`, both must be numeric.
    fn join_numbers(self, op: BinaryOperator, right: Self) -> Result<Self> {
        let location = self.location;
        let expr = binary(self.into_numeric()?, op, right.into_numeric()?);
        Ok(Self::new(expr, ExpressionKind::Numeric, location))
    }
}

/// Whether the expression is an `<unsigned_decimal>` literal.
pub(in crate::adql) fn is_unsigned_integer_literal(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Value(ValueWithSpan {
            value: Value::Number(number, _),
            ..
        }) if is_unsigned_decimal(number)
    )
}

fn binary(left: Expr, op: BinaryOperator, right: Expr) -> Expr {
    Expr::BinaryOp {
        left: Box::new(left),
        op,
        right: Box::new(right),
    }
}

// Conditions and value expressions may both start with any number of parentheses, so it isn't
// known which one it is until it is parsed. Methods here return any of them and check the kind of
// the operands, instead of trying one rule after another, which is exponentially slow.
impl AdqlParser {
    /// `<search_condition>`
    pub(super) fn parse_search_condition(&mut self) -> Result<Expr> {
        self.parse_expression()?.into_condition()
    }

    /// `<value_expression>`
    pub(super) fn parse_value_expression(&mut self) -> Result<Expr> {
        self.parse_operand()?.into_value()
    }

    /// `<search_condition>` or `<value_expression>`
    fn parse_expression(&mut self) -> Result<Expression> {
        let first = self.parse_boolean_term()?;
        self.chain(
            first,
            |parser| {
                Ok(parser
                    .tokens
                    .consume_keyword(keyword!(OR))
                    .then_some(BinaryOperator::Or))
            },
            Self::parse_boolean_term,
            Expression::join_conditions,
        )
    }

    /// `<boolean_term>` or `<value_expression>`
    fn parse_boolean_term(&mut self) -> Result<Expression> {
        let first = self.parse_boolean_factor()?;
        self.chain(
            first,
            |parser| {
                Ok(parser
                    .tokens
                    .consume_keyword(keyword!(AND))
                    .then_some(BinaryOperator::And))
            },
            Self::parse_boolean_factor,
            Expression::join_conditions,
        )
    }

    /// `<boolean_factor>` or `<value_expression>`
    fn parse_boolean_factor(&mut self) -> Result<Expression> {
        let location = self.tokens.location();
        if !self.tokens.consume_keyword(keyword!(NOT)) {
            return self.parse_predicate();
        }
        let expr = match self.parse_predicate()?.into_condition()? {
            Expr::Exists {
                subquery,
                negated: false,
            } => Expr::Exists {
                subquery,
                negated: true,
            },
            expr => Expr::UnaryOp {
                op: UnaryOperator::Not,
                expr: Box::new(expr),
            },
        };
        Ok(Expression::condition(expr, location))
    }

    /// `<predicate>`, `<value_expression>` or `<search_condition>` in parentheses
    fn parse_predicate(&mut self) -> Result<Expression> {
        let location = self.tokens.location();
        if self.tokens.consume_keyword(keyword!(EXISTS)) {
            let expr = Expr::Exists {
                subquery: self.parse_subquery()?,
                negated: false,
            };
            return Ok(Expression::condition(expr, location));
        }
        let left = self.parse_operand()?;
        let expr = if let Some(op) = self.parse_comparison_operator() {
            binary(left.into_value()?, op, self.parse_value_expression()?)
        } else if self.tokens.consume_keyword(keyword!(IS)) {
            self.parse_is_null(left)?
        } else {
            let negated = self.tokens.consume_keyword(keyword!(NOT));
            if self.tokens.consume_keyword(keyword!(BETWEEN)) {
                self.parse_between(left, negated)?
            } else if self.tokens.consume_keyword(keyword!(IN)) {
                self.parse_in(left, negated)?
            } else if self.tokens.consume_keyword(keyword!(LIKE)) {
                let (expr, pattern) = self.parse_like_operands(left)?;
                Expr::Like {
                    negated,
                    any: false,
                    expr,
                    pattern,
                    escape_char: None,
                }
            } else if self.consume_feature(AdqlFeature::Ilike)? {
                let (expr, pattern) = self.parse_like_operands(left)?;
                Expr::ILike {
                    negated,
                    any: false,
                    expr,
                    pattern,
                    escape_char: None,
                }
            } else if negated {
                return self.tokens.unexpected("BETWEEN, IN or LIKE after NOT");
            } else {
                return Ok(left);
            }
        };
        Ok(Expression::condition(expr, location))
    }

    /// `<null_predicate>` after IS, only columns are allowed, unlike in SQL
    fn parse_is_null(&mut self, left: Expression) -> Result<Expr> {
        let column = Box::new(left.into_column("a column before IS")?);
        let negated = self.tokens.consume_keyword(keyword!(NOT));
        self.tokens.expect_keyword(keyword!(NULL))?;
        Ok(if negated {
            Expr::IsNotNull(column)
        } else {
            Expr::IsNull(column)
        })
    }

    /// `<between_predicate>` after BETWEEN
    fn parse_between(&mut self, left: Expression, negated: bool) -> Result<Expr> {
        let expr = Box::new(left.into_value()?);
        let low = Box::new(self.parse_value_expression()?);
        self.tokens.expect_keyword(keyword!(AND))?;
        let high = Box::new(self.parse_value_expression()?);
        Ok(Expr::Between {
            expr,
            negated,
            low,
            high,
        })
    }

    /// `<in_predicate>` after IN
    fn parse_in(&mut self, left: Expression, negated: bool) -> Result<Expr> {
        let expr = Box::new(left.into_value()?);
        if self.peek_subquery() {
            return Ok(Expr::InSubquery {
                expr,
                subquery: self.parse_subquery()?,
                negated,
            });
        }
        let list =
            self.parenthesized(|parser| parser.comma_separated(Self::parse_value_expression))?;
        Ok(Expr::InList {
            expr,
            list,
            negated,
        })
    }

    /// The string and the pattern of `<like_predicate>` after LIKE or ILIKE
    fn parse_like_operands(&mut self, left: Expression) -> Result<(Box<Expr>, Box<Expr>)> {
        let string = left.into_string()?;
        let pattern = self.parse_operand()?.into_string()?;
        Ok((Box::new(string), Box::new(pattern)))
    }

    /// `<comp_op>`
    fn parse_comparison_operator(&mut self) -> Option<BinaryOperator> {
        let op = match self.tokens.peek().token {
            Token::Eq => BinaryOperator::Eq,
            Token::Neq => BinaryOperator::NotEq,
            Token::Lt => BinaryOperator::Lt,
            Token::Gt => BinaryOperator::Gt,
            Token::LtEq => BinaryOperator::LtEq,
            Token::GtEq => BinaryOperator::GtEq,
            _ => return None,
        };
        self.tokens.advance();
        Some(op)
    }

    /// `<value_expression>` or `<search_condition>` in parentheses
    pub(super) fn parse_operand(&mut self) -> Result<Expression> {
        let location = self.tokens.location();
        if self.tokens.consume_keyword(keyword!(NULL)) {
            return Ok(Expression::new(
                Expr::value(Value::Null),
                ExpressionKind::Null,
                location,
            ));
        }
        let first = self.parse_numeric_expression()?;
        self.chain(
            first,
            |parser| Ok(parser.tokens.consume(&Token::StringConcat).then_some(())),
            Self::parse_primary,
            |left, (), right| {
                let expr = binary(
                    left.into_string()?,
                    BinaryOperator::StringConcat,
                    right.into_string()?,
                );
                Ok(Expression::new(expr, ExpressionKind::String, location))
            },
        )
    }

    /// `<numeric_value_expression>` or any other primary
    fn parse_numeric_expression(&mut self) -> Result<Expression> {
        let first = self.parse_term()?;
        self.chain(
            first,
            |parser| {
                Ok(parser.consume_operator(|token| match token {
                    Token::Plus => Some(BinaryOperator::Plus),
                    Token::Minus => Some(BinaryOperator::Minus),
                    _ => None,
                }))
            },
            Self::parse_term,
            Expression::join_numbers,
        )
    }

    /// `<term>` or any other primary
    fn parse_term(&mut self) -> Result<Expression> {
        let first = self.parse_factor()?;
        self.chain(
            first,
            |parser| {
                Ok(parser.consume_operator(|token| match token {
                    Token::Mul => Some(BinaryOperator::Multiply),
                    Token::Div => Some(BinaryOperator::Divide),
                    _ => None,
                }))
            },
            Self::parse_factor,
            Expression::join_numbers,
        )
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

    /// `<value_expression_primary>`, a function or `<search_condition>` in parentheses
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
            Token::Word(word)
                if word.quote_style.is_none() && *self.tokens.peek_nth(1) == Token::LParen =>
            {
                let name = word.clone().into_ident(next.span);
                self.tokens.advance();
                self.parse_function(name)
            }
            Token::Word(_) => self.parse_column_reference(),
            _ => self.tokens.unexpected("an expression"),
        }
    }

    /// `<value_expression>` or `<search_condition>` in parentheses
    fn parse_parenthesized_expression(&mut self) -> Result<Expression> {
        let location = self.tokens.location();
        if self.peek_parenthesized_select() {
            return Err(error_at(
                "ADQL has no scalar subqueries, they are allowed in FROM, IN and EXISTS only",
                location,
            ));
        }
        let inner = self.parenthesized(Self::parse_expression)?;
        let kind = match inner.kind {
            kind @ (ExpressionKind::Condition | ExpressionKind::Literal) => kind,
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

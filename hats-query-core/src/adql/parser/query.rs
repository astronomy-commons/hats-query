//! Queries, set operations and clauses of SELECT.

use super::adql_parser::{AdqlParser, MAX_TABLE_NAME_PARTS, Result, unquoted_word};
use super::expression::ExpressionKind;
use super::table::table_alias;
use crate::adql::keywords::{ReservedKeyword, keyword};
use crate::adql::version::AdqlVersion;
use datafusion::sql::sqlparser::ast::helpers::attached_token::AttachedToken;
use datafusion::sql::sqlparser::ast::{
    CastKind, Cte, DataType, Distinct, Expr, GroupByExpr, LimitClause, ObjectName, Offset,
    OffsetRows, OrderBy, OrderByExpr, OrderByKind, OrderByOptions, OrderBySort, Query, Select,
    SelectFlavor, SelectItem, SelectItemQualifiedWildcardKind, SetExpr, SetOperator, SetQuantifier,
    TableWithJoins, Value, WildcardAdditionalOptions, With,
};
use datafusion::sql::sqlparser::tokenizer::{Location, Token};

/// `<query_set_expression>` or a part of it.
pub(super) enum SetOperand {
    /// A single SELECT and the number of rows given by its TOP
    Select(Box<Select>, Option<u64>),
    /// `( <select_expression> )` and its location
    Parenthesized(Box<Query>, Location),
    /// A set operation
    Operation(Box<SetExpr>),
}

impl SetOperand {
    /// The operand as a part of a set operation.
    fn into_set_expr(self) -> Box<SetExpr> {
        match self {
            Self::Select(select, None) => Box::new(SetExpr::Select(select)),
            // TOP limits this SELECT only, so it must be in its own query
            Self::Select(select, top) => Box::new(SetExpr::Query(Box::new(query(
                Box::new(SetExpr::Select(select)),
                None,
                top,
                None,
            )))),
            Self::Parenthesized(query, _) => Box::new(SetExpr::Query(query)),
            Self::Operation(operation) => operation,
        }
    }
}

/// Keywords which start a query, WITH is here to report that it is not allowed in subqueries.
const SELECT_KEYWORDS: &[ReservedKeyword] = &[keyword!(SELECT), keyword!(WITH)];

impl AdqlParser {
    /// `<query_specification>`
    pub(super) fn parse_query_specification(&mut self) -> Result<Query> {
        let with = if self.consume_keyword_since(AdqlVersion::V2_1, keyword!(WITH))? {
            // RECURSIVE is not reserved, so it may also be a name
            if unquoted_word(&self.tokens.peek().token)
                .is_some_and(|word| word.eq_ignore_ascii_case("RECURSIVE"))
                && matches!(self.tokens.peek_nth(1), Token::Word(_))
                && !self.tokens.peek_nth_any_keyword(1, &[keyword!(AS)])
            {
                return self.tokens.unexpected(
                    "a name of the common table expression, since ADQL has no recursive ones",
                );
            }
            Some(With {
                with_token: AttachedToken::empty(),
                recursive: false,
                cte_tables: self.comma_separated(Self::parse_with_query)?,
            })
        } else {
            None
        };
        let query = self.parse_select_expression(None)?;
        Ok(Query { with, ..query })
    }

    /// `<with_query>`
    fn parse_with_query(&mut self) -> Result<Cte> {
        let name = self.parse_identifier("a name of the common table expression")?;
        self.tokens.expect_keyword(keyword!(AS))?;
        Ok(Cte {
            alias: table_alias(false, name),
            query: self.parse_parenthesized_select()?,
            from: None,
            materialized: None,
            closing_paren_token: AttachedToken::empty(),
        })
    }

    /// `( <select_expression> )`
    fn parse_parenthesized_select(&mut self) -> Result<Box<Query>> {
        let query = self.parenthesized(|parser| parser.parse_select_expression(None))?;
        Ok(Box::new(query))
    }

    /// The number of the next left parentheses.
    pub(super) fn count_parentheses(&self) -> usize {
        // Deeper expressions are rejected anyway, and looking too far ahead is slow
        (0..=self.remaining_depth)
            .take_while(|&n| *self.tokens.peek_nth(n) == Token::LParen)
            .count()
    }

    /// Whether the next tokens are parentheses followed by SELECT.
    pub(super) fn peek_parenthesized_select(&self) -> bool {
        let n_parentheses = self.count_parentheses();
        n_parentheses > 0
            && self
                .tokens
                .peek_nth_any_keyword(n_parentheses, SELECT_KEYWORDS)
    }

    /// Whether the next token is SELECT.
    pub(super) fn peek_select(&self) -> bool {
        self.tokens.peek_nth_any_keyword(0, SELECT_KEYWORDS)
    }

    /// `<select_expression>`, `first` is its first operand if it is already parsed.
    pub(super) fn parse_select_expression(&mut self, first: Option<SetOperand>) -> Result<Query> {
        let body = self.parse_query_set_expression(first)?;
        let order_by = self.parse_optional_order_by()?;
        let offset = self.parse_optional_offset()?;
        Ok(match body {
            // TOP is applied after ORDER BY and OFFSET, see ADQL 2.1 Section 4.10.1
            SetOperand::Select(select, top) => {
                query(Box::new(SetExpr::Select(select)), order_by, top, offset)
            }
            operand => query(operand.into_set_expr(), order_by, None, offset),
        })
    }

    /// `<query_set_expression>`
    fn parse_query_set_expression(&mut self, first: Option<SetOperand>) -> Result<SetOperand> {
        let first = self.parse_query_set_term(first)?;
        self.chain(
            first,
            |parser| {
                let op = if parser.consume_set_operator(keyword!(UNION))? {
                    SetOperator::Union
                } else if parser.consume_set_operator(keyword!(EXCEPT))? {
                    SetOperator::Except
                } else {
                    return Ok(None);
                };
                Ok(Some((op, parser.parse_set_quantifier())))
            },
            |parser| parser.parse_query_set_term(None),
            |left, (op, set_quantifier), right| Ok(set_operation(left, op, set_quantifier, right)),
        )
    }

    /// `<query_set_term>`, INTERSECT is evaluated before UNION and EXCEPT
    fn parse_query_set_term(&mut self, first: Option<SetOperand>) -> Result<SetOperand> {
        let left = match first {
            Some(operand) => operand,
            None => self.parse_query_set_primary()?,
        };
        if let SetOperand::Parenthesized(_, location) = left {
            self.require(AdqlVersion::V2_1, "A query in parentheses", location)?;
        }
        self.chain(
            left,
            |parser| {
                Ok(parser
                    .consume_set_operator(keyword!(INTERSECT))?
                    .then(|| parser.parse_set_quantifier()))
            },
            Self::parse_query_set_primary,
            |left, set_quantifier, right| {
                Ok(set_operation(
                    left,
                    SetOperator::Intersect,
                    set_quantifier,
                    right,
                ))
            },
        )
    }

    /// Consumes the next token if it is the given set operator, returns whether it is.
    fn consume_set_operator(&mut self, keyword: ReservedKeyword) -> Result<bool> {
        self.consume_keyword_since(AdqlVersion::V2_1, keyword)
    }

    /// `[ ALL ]` after a set operator
    fn parse_set_quantifier(&mut self) -> SetQuantifier {
        if self.tokens.consume_keyword(keyword!(ALL)) {
            SetQuantifier::All
        } else {
            SetQuantifier::None
        }
    }

    /// `<query_set_primary>`
    fn parse_query_set_primary(&mut self) -> Result<SetOperand> {
        let location = self.tokens.location();
        if self.tokens.peek().token == Token::LParen {
            return Ok(SetOperand::Parenthesized(
                self.parse_parenthesized_select()?,
                location,
            ));
        }
        if self.tokens.peek_keyword(keyword!(WITH)) {
            return self
                .tokens
                .unexpected("SELECT, since WITH is allowed at the start of the query only");
        }
        self.parse_select_query()
    }

    /// `<select_query>`
    fn parse_select_query(&mut self) -> Result<SetOperand> {
        self.tokens.expect_keyword(keyword!(SELECT))?;
        // ALL is the default
        let distinct = if self.tokens.consume_keyword(keyword!(DISTINCT)) {
            Some(Distinct::Distinct)
        } else {
            let _ = self.tokens.consume_keyword(keyword!(ALL));
            None
        };
        let top = if self.tokens.consume_keyword(keyword!(TOP)) {
            Some(self.parse_unsigned_decimal()?)
        } else {
            None
        };
        let projection = self.comma_separated(Self::parse_select_item)?;
        self.tokens.expect_keyword(keyword!(FROM))?;
        let from = self.parse_from()?;
        let selection = if self.tokens.consume_keyword(keyword!(WHERE)) {
            Some(self.parse_search_condition()?)
        } else {
            None
        };
        let group_by = if self.tokens.consume_keyword(keyword!(GROUP)) {
            self.tokens.expect_keyword(keyword!(BY))?;
            self.comma_separated(Self::parse_group_by_term)?
        } else {
            vec![]
        };
        let having = if self.tokens.consume_keyword(keyword!(HAVING)) {
            Some(self.parse_search_condition()?)
        } else {
            None
        };

        let select = Select {
            distinct,
            selection,
            group_by: GroupByExpr::Expressions(group_by, vec![]),
            having,
            ..select(projection, from)
        };
        Ok(SetOperand::Select(Box::new(select), top))
    }

    /// `<select_sublist>` or `*`
    fn parse_select_item(&mut self) -> Result<SelectItem> {
        if self.tokens.consume(&Token::Mul) {
            return Ok(SelectItem::Wildcard(WildcardAdditionalOptions::default()));
        }
        if self.peek_qualified_wildcard() {
            return self.parse_qualified_wildcard();
        }
        let expr = self.parse_value_expression()?;
        Ok(match self.parse_optional_alias()? {
            Some((_, alias)) => SelectItem::ExprWithAlias { expr, alias },
            None => SelectItem::UnnamedExpr(expr),
        })
    }

    /// Whether the next tokens are words separated by periods with an asterisk at the end.
    fn peek_qualified_wildcard(&self) -> bool {
        // One more part than allowed, to report it
        (1..=MAX_TABLE_NAME_PARTS + 1)
            .map(|n_parts| 2 * n_parts)
            .take_while(|&n| {
                matches!(self.tokens.peek_nth(n - 2), Token::Word(_))
                    && *self.tokens.peek_nth(n - 1) == Token::Period
            })
            .any(|n| *self.tokens.peek_nth(n) == Token::Mul)
    }

    /// `<qualifier>.*`
    fn parse_qualified_wildcard(&mut self) -> Result<SelectItem> {
        let mut qualifier = vec![];
        while !self.tokens.consume(&Token::Mul) {
            if qualifier.len() == MAX_TABLE_NAME_PARTS {
                return self
                    .tokens
                    .unexpected("* after a catalog, a schema and a table name");
            }
            qualifier.push(self.parse_identifier("a table name")?);
            self.tokens.expect(&Token::Period)?;
        }
        Ok(SelectItem::QualifiedWildcard(
            SelectItemQualifiedWildcardKind::ObjectName(ObjectName::from(qualifier)),
            WildcardAdditionalOptions::default(),
        ))
    }

    /// `<group_by_term>`
    fn parse_group_by_term(&mut self) -> Result<Expr> {
        let value = self.parse_operand()?;
        if !self.since(AdqlVersion::V2_1) {
            value.check(
                value.kind() == ExpressionKind::Column,
                "a column, since expressions in GROUP BY require ADQL 2.1",
            )?;
        }
        // Only ORDER BY has column positions, here an integer is just a constant
        if value.is_integer_constant() {
            return Ok(not_position(value.into_value()?));
        }
        value.into_value()
    }

    /// `[ <order_by_clause> ]`
    fn parse_optional_order_by(&mut self) -> Result<Option<OrderBy>> {
        if !self.tokens.consume_keyword(keyword!(ORDER)) {
            return Ok(None);
        }
        self.tokens.expect_keyword(keyword!(BY))?;
        let terms = self.comma_separated(Self::parse_order_by_term)?;
        Ok(Some(OrderBy {
            kind: OrderByKind::Expressions(terms),
            interpolate: None,
        }))
    }

    /// `<order_by_term>`, an unsigned integer is the position of a selected column
    fn parse_order_by_term(&mut self) -> Result<OrderByExpr> {
        let value = self.parse_operand()?;
        if !self.since(AdqlVersion::V2_1) {
            value.check(
                value.is_unqualified_column() || value.is_unsigned_integer(),
                "an unqualified column name or its position, \
                 since expressions in ORDER BY require ADQL 2.1",
            )?;
        }
        let expr = if value.is_numeric_literal() && !value.is_unsigned_integer() {
            not_position(value.into_value()?)
        } else {
            value.into_value()?
        };
        let sort = if self.tokens.consume_keyword(keyword!(ASC)) {
            Some(OrderBySort::Asc)
        } else if self.tokens.consume_keyword(keyword!(DESC)) {
            Some(OrderBySort::Desc)
        } else {
            None
        };
        Ok(OrderByExpr {
            expr,
            options: OrderByOptions {
                sort,
                nulls_first: None,
            },
            with_fill: None,
        })
    }

    /// `[ <offset_clause> ]`
    fn parse_optional_offset(&mut self) -> Result<Option<Offset>> {
        if !self.consume_keyword_since(AdqlVersion::V2_1, keyword!(OFFSET))? {
            return Ok(None);
        }
        Ok(Some(Offset {
            value: number(self.parse_unsigned_decimal()?),
            rows: OffsetRows::None,
        }))
    }
}

fn set_operation(
    left: SetOperand,
    op: SetOperator,
    set_quantifier: SetQuantifier,
    right: SetOperand,
) -> SetOperand {
    SetOperand::Operation(Box::new(SetExpr::SetOperation {
        op,
        set_quantifier,
        left: left.into_set_expr(),
        right: right.into_set_expr(),
    }))
}

/// Casts a numeric constant, so DataFusion doesn't take it for a position of a selected column.
fn not_position(constant: Expr) -> Expr {
    Expr::Cast {
        kind: CastKind::Cast,
        expr: Box::new(constant),
        data_type: DataType::DoublePrecision,
        format: None,
    }
}

fn number(number: u64) -> Expr {
    Expr::value(Value::Number(number.to_string(), false))
}

/// SELECT with no optional clauses.
fn select(projection: Vec<SelectItem>, from: Vec<TableWithJoins>) -> Select {
    Select {
        select_token: AttachedToken::empty(),
        optimizer_hints: vec![],
        distinct: None,
        select_modifiers: None,
        top: None,
        top_before_distinct: false,
        projection,
        exclude: None,
        into: None,
        from,
        lateral_views: vec![],
        prewhere: None,
        selection: None,
        connect_by: vec![],
        group_by: GroupByExpr::Expressions(vec![], vec![]),
        cluster_by: vec![],
        distribute_by: vec![],
        sort_by: vec![],
        having: None,
        named_window: vec![],
        qualify: None,
        window_before_qualify: false,
        value_table_mode: None,
        flavor: SelectFlavor::Standard,
    }
}

/// `SELECT * FROM table`
pub(super) fn select_all(table: TableWithJoins) -> Query {
    let projection = vec![SelectItem::Wildcard(WildcardAdditionalOptions::default())];
    let select = select(projection, vec![table]);
    query(
        Box::new(SetExpr::Select(Box::new(select))),
        None,
        None,
        None,
    )
}

/// A query with the given clauses.
fn query(
    body: Box<SetExpr>,
    order_by: Option<OrderBy>,
    limit: Option<u64>,
    offset: Option<Offset>,
) -> Query {
    let limit_clause = (limit.is_some() || offset.is_some()).then(|| LimitClause::LimitOffset {
        limit: limit.map(number),
        offset,
        limit_by: vec![],
    });
    Query {
        with: None,
        body,
        order_by,
        limit_clause,
        fetch: None,
        locks: vec![],
        for_clause: None,
        settings: None,
        format_clause: None,
        pipe_operators: vec![],
    }
}

#[cfg(test)]
#[path = "query_tests.rs"]
mod tests;

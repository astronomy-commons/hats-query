//! Queries and clauses of SELECT.

use super::adql_parser::{AdqlParser, MAX_TABLE_NAME_PARTS, Result};
use super::expression::ExpressionKind;
use crate::adql::version::AdqlVersion;
use datafusion::sql::sqlparser::ast::helpers::attached_token::AttachedToken;
use datafusion::sql::sqlparser::ast::{
    CastKind, DataType, Distinct, Expr, GroupByExpr, LimitClause, ObjectName, Offset, OffsetRows,
    OrderBy, OrderByExpr, OrderByKind, OrderByOptions, OrderBySort, Query, Select, SelectFlavor,
    SelectItem, SelectItemQualifiedWildcardKind, SetExpr, TableWithJoins, Value,
    WildcardAdditionalOptions,
};
use datafusion::sql::sqlparser::keywords::Keyword;
use datafusion::sql::sqlparser::tokenizer::Token;

impl AdqlParser {
    /// `<query_specification>`
    pub(super) fn parse_query_specification(&mut self) -> Result<Query> {
        let (select, top) = self.parse_select_query()?;
        let order_by = self.parse_optional_order_by()?;
        let offset = self.parse_optional_offset()?;
        // TOP is applied after ORDER BY and OFFSET, see ADQL 2.1 Section 4.10.1
        Ok(query(
            Box::new(SetExpr::Select(select)),
            order_by,
            top,
            offset,
        ))
    }

    /// `<select_query>`, returns it and the number of rows given by its TOP
    fn parse_select_query(&mut self) -> Result<(Box<Select>, Option<u64>)> {
        self.tokens.expect_keyword(Keyword::SELECT)?;
        // ALL is the default
        let distinct = if self.tokens.consume_keyword(Keyword::DISTINCT) {
            Some(Distinct::Distinct)
        } else {
            let _ = self.tokens.consume_keyword(Keyword::ALL);
            None
        };
        let top = if self.tokens.consume_keyword(Keyword::TOP) {
            Some(self.parse_unsigned_decimal()?)
        } else {
            None
        };
        let projection = self.comma_separated(Self::parse_select_item)?;
        self.tokens.expect_keyword(Keyword::FROM)?;
        let from = self.parse_from()?;
        let selection = if self.tokens.consume_keyword(Keyword::WHERE) {
            Some(self.parse_search_condition()?)
        } else {
            None
        };
        let group_by = if self.tokens.consume_keyword(Keyword::GROUP) {
            self.tokens.expect_keyword(Keyword::BY)?;
            self.comma_separated(Self::parse_group_by_term)?
        } else {
            vec![]
        };
        let having = if self.tokens.consume_keyword(Keyword::HAVING) {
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
        Ok((Box::new(select), top))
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
        if !self.tokens.consume_keyword(Keyword::ORDER) {
            return Ok(None);
        }
        self.tokens.expect_keyword(Keyword::BY)?;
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
        let sort = if self.tokens.consume_keyword(Keyword::ASC) {
            Some(OrderBySort::Asc)
        } else if self.tokens.consume_keyword(Keyword::DESC) {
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
        if !self.consume_keyword_since(AdqlVersion::V2_1, Keyword::OFFSET)? {
            return Ok(None);
        }
        Ok(Some(Offset {
            value: number(self.parse_unsigned_decimal()?),
            rows: OffsetRows::None,
        }))
    }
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

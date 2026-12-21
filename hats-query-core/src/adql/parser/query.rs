//! Queries and clauses of SELECT.

use super::adql_parser::{AdqlParser, MAX_TABLE_NAME_PARTS, Result};
use datafusion::sql::sqlparser::ast::helpers::attached_token::AttachedToken;
use datafusion::sql::sqlparser::ast::{
    Distinct, Expr, GroupByExpr, LimitClause, ObjectName, Query, Select, SelectFlavor, SelectItem,
    SelectItemQualifiedWildcardKind, SetExpr, TableWithJoins, Value, WildcardAdditionalOptions,
};
use datafusion::sql::sqlparser::keywords::Keyword;
use datafusion::sql::sqlparser::tokenizer::Token;

impl AdqlParser {
    /// `<query_specification>`
    pub(super) fn parse_query_specification(&mut self) -> Result<Query> {
        let (select, top) = self.parse_select_query()?;
        Ok(query(Box::new(SetExpr::Select(select)), top))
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
        let select = Select {
            distinct,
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

/// A query with the given number of rows.
fn query(body: Box<SetExpr>, limit: Option<u64>) -> Query {
    let limit_clause = limit.map(|limit| LimitClause::LimitOffset {
        limit: Some(number(limit)),
        offset: None,
        limit_by: vec![],
    });
    Query {
        with: None,
        body,
        order_by: None,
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

//! The FROM clause: tables, derived tables and joins.

use crate::adql::keywords::{ReservedKeyword, keyword};
use crate::adql::parser::adql_parser::{AdqlParser, MAX_TABLE_NAME_PARTS, Result, error_at};
use crate::adql::parser::query::{SetOperand, select_all};
use datafusion::sql::sqlparser::ast::{
    Ident, Join, JoinConstraint, JoinOperator, ObjectName, Query, TableAlias, TableFactor,
    TableWithJoins,
};
use datafusion::sql::sqlparser::tokenizer::Token;

/// Content of parentheses in the FROM clause.
enum Parenthesized {
    /// `<subquery>`
    Query(Box<Query>),
    /// `<joined_table>`
    JoinedTable(Box<TableWithJoins>),
}

/// Keywords which may follow the first table of a `<joined_table>`.
const JOIN_KEYWORDS: &[ReservedKeyword] = &[
    keyword!(NATURAL),
    keyword!(INNER),
    keyword!(LEFT),
    keyword!(RIGHT),
    keyword!(FULL),
    keyword!(JOIN),
];

impl AdqlParser {
    /// `<subquery>`: a query or a joined table, which is the same as `SELECT *` from it
    pub(super) fn parse_subquery(&mut self) -> Result<Box<Query>> {
        Ok(match self.parse_parenthesized_table()? {
            Parenthesized::Query(query) => query,
            Parenthesized::JoinedTable(table) => Box::new(select_all(*table)),
        })
    }

    /// Whether the next tokens are the start of a `<subquery>`, and not of a list of values.
    pub(super) fn peek_subquery(&self) -> bool {
        self.peek_parenthesized_select() || self.peek_parenthesized_join()
    }

    /// Whether the next tokens are parentheses followed by a table and a join.
    fn peek_parenthesized_join(&self) -> bool {
        // Names separated by periods, AS, an alias and the first keyword of the join
        const MAX_TOKENS: usize = (2 * MAX_TABLE_NAME_PARTS - 1) + 2 + 1;

        let n_parentheses = self.count_parentheses();
        n_parentheses > 0
            && (n_parentheses..)
                .take(MAX_TOKENS)
                .take_while(|&n| matches!(self.tokens.peek_nth(n), Token::Word(_) | Token::Period))
                .any(|n| self.tokens.peek_nth_any_keyword(n, JOIN_KEYWORDS))
    }

    /// `<from_clause>` after FROM
    pub(super) fn parse_from(&mut self) -> Result<Vec<TableWithJoins>> {
        self.comma_separated(Self::parse_table_reference)
    }

    /// `<table_reference>`
    fn parse_table_reference(&mut self) -> Result<TableWithJoins> {
        let relation = self.parse_table_factor()?;
        self.parse_joins(relation)
    }

    /// `<table_reference>` which is not a join, unless it is in parentheses
    fn parse_table_factor(&mut self) -> Result<TableFactor> {
        self.count_table()?;
        if self.tokens.peek().token != Token::LParen {
            return self.parse_table();
        }
        match self.parse_parenthesized_table()? {
            Parenthesized::Query(subquery) => self.parse_derived_table(subquery),
            Parenthesized::JoinedTable(table) => self.parse_nested_join(table),
        }
    }

    /// `<table_name> [ <correlation_specification> ]`
    fn parse_table(&mut self) -> Result<TableFactor> {
        let name = self.parse_qualified_name("a table name", MAX_TABLE_NAME_PARTS)?;
        Ok(TableFactor::Table {
            name: ObjectName::from(name),
            alias: self.parse_optional_table_alias()?,
            args: None,
            with_hints: vec![],
            version: None,
            with_ordinality: false,
            partitions: vec![],
            json_path: None,
            sample: None,
            index_hints: vec![],
        })
    }

    /// `( <query_expression> )`
    ///
    /// Both a subquery and a joined table may start with any number of parentheses, so it isn't
    /// known which one it is until the innermost ones are parsed.
    fn parse_parenthesized_table(&mut self) -> Result<Parenthesized> {
        self.parenthesized(Self::parse_parenthesized_table_content)
    }

    fn parse_parenthesized_table_content(&mut self) -> Result<Parenthesized> {
        if self.peek_select() {
            return Ok(Parenthesized::Query(Box::new(
                self.parse_select_expression(None)?,
            )));
        }

        let location = self.tokens.location();
        let table = if self.tokens.peek().token == Token::LParen {
            let relation = match self.parse_parenthesized_table()? {
                // A subquery without a name is not a table, so it must be a part of a bigger query
                Parenthesized::Query(query) if !self.peek_alias() => {
                    let operand = SetOperand::Parenthesized(query, location);
                    return Ok(Parenthesized::Query(Box::new(
                        self.parse_select_expression(Some(operand))?,
                    )));
                }
                Parenthesized::Query(query) => self.parse_derived_table(query)?,
                Parenthesized::JoinedTable(table) => self.parse_nested_join(table)?,
            };
            self.parse_joins(relation)?
        } else {
            self.parse_table_reference()?
        };

        let is_joined =
            !table.joins.is_empty() || matches!(table.relation, TableFactor::NestedJoin { .. });
        if !is_joined {
            return self
                .tokens
                .unexpected("JOIN, since a table in parentheses must be a join");
        }
        Ok(Parenthesized::JoinedTable(Box::new(table)))
    }

    /// `<derived_table> <correlation_specification>` after the subquery
    fn parse_derived_table(&mut self, subquery: Box<Query>) -> Result<TableFactor> {
        let Some(alias) = self.parse_optional_table_alias()? else {
            return self.tokens.unexpected("an alias of the subquery");
        };
        Ok(TableFactor::Derived {
            lateral: false,
            subquery,
            alias: Some(alias),
            sample: None,
        })
    }

    /// `( <joined_table> )` after the parentheses, which has no `<correlation_specification>`
    fn parse_nested_join(&mut self, table: Box<TableWithJoins>) -> Result<TableFactor> {
        if self.peek_alias() {
            return Err(error_at(
                "A join in parentheses has no alias, only a table or a subquery has one",
                self.tokens.location(),
            ));
        }
        Ok(TableFactor::NestedJoin {
            table_with_joins: table,
            alias: None,
        })
    }

    /// `[ <correlation_specification> ]`
    fn parse_optional_table_alias(&mut self) -> Result<Option<TableAlias>> {
        let alias = self.parse_optional_alias()?;
        Ok(alias.map(|(explicit, name)| table_alias(explicit, name)))
    }

    /// Joins following `relation`, if any.
    fn parse_joins(&mut self, relation: TableFactor) -> Result<TableWithJoins> {
        let mut joins = vec![];
        while self.peek_join() {
            joins.push(self.parse_join()?);
        }
        Ok(TableWithJoins { relation, joins })
    }

    fn peek_join(&self) -> bool {
        self.tokens.peek_nth_any_keyword(0, JOIN_KEYWORDS)
    }

    /// `<qualified_join>` after the first table
    fn parse_join(&mut self) -> Result<Join> {
        let is_natural = self.tokens.consume_keyword(keyword!(NATURAL));
        let join_operator = self.parse_join_type();
        self.tokens.expect_keyword(keyword!(JOIN))?;
        let mut relation = self.parse_table_factor()?;

        let constraint = if is_natural {
            // ON and USING may follow only if they belong to an outer join
            JoinConstraint::Natural
        } else {
            if self.peek_join() {
                // a JOIN b JOIN c ON ... ON ... is a JOIN (b JOIN c ON ...) ON ...
                let table = self.nested(|parser| parser.parse_joins(relation))?;
                relation = TableFactor::NestedJoin {
                    table_with_joins: Box::new(table),
                    alias: None,
                };
            }
            self.parse_join_specification()?
        };

        Ok(Join {
            relation,
            global: false,
            join_operator: join_operator(constraint),
        })
    }

    /// `[ <join_type> ]`, returns the constructor of the join operator.
    fn parse_join_type(&mut self) -> fn(JoinConstraint) -> JoinOperator {
        type Constructor = fn(JoinConstraint) -> JoinOperator;

        let (short, with_outer): (Constructor, Constructor) =
            if self.tokens.consume_keyword(keyword!(INNER)) {
                return JoinOperator::Inner;
            } else if self.tokens.consume_keyword(keyword!(LEFT)) {
                (JoinOperator::Left, JoinOperator::LeftOuter)
            } else if self.tokens.consume_keyword(keyword!(RIGHT)) {
                (JoinOperator::Right, JoinOperator::RightOuter)
            } else if self.tokens.consume_keyword(keyword!(FULL)) {
                (JoinOperator::FullOuter, JoinOperator::FullOuter)
            } else {
                return JoinOperator::Join;
            };
        if self.tokens.consume_keyword(keyword!(OUTER)) {
            with_outer
        } else {
            short
        }
    }

    /// `<join_specification>`
    fn parse_join_specification(&mut self) -> Result<JoinConstraint> {
        if self.tokens.consume_keyword(keyword!(ON)) {
            return Ok(JoinConstraint::On(self.parse_search_condition()?));
        }
        if self.tokens.consume_keyword(keyword!(USING)) {
            let columns = self.parenthesized(|parser| {
                parser.comma_separated(|parser| parser.parse_identifier("a column name"))
            })?;
            return Ok(JoinConstraint::Using(
                columns.into_iter().map(ObjectName::from).collect(),
            ));
        }
        self.tokens
            .unexpected("ON or USING, since a join which is not NATURAL must have a condition")
    }
}

/// An alias without a list of columns.
pub(super) fn table_alias(explicit: bool, name: Ident) -> TableAlias {
    TableAlias {
        explicit,
        name,
        columns: vec![],
        at: None,
    }
}

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;

//! ADQL parser.
//!
//! A recursive descent parser of the grammar given in Appendix A of the ADQL standard. From
//! sqlparser it takes the tokenizer, the cursor over tokens and the syntax tree, but none of the
//! SQL grammar, so nothing but ADQL is accepted, and only the words reserved by ADQL are reserved.
//!
//! Methods are named after the grammar rules they parse, differences between versions of the
//! standard are found by [`AdqlParser::since`](adql_parser::AdqlParser::since) and
//! [`AdqlParser::require`](adql_parser::AdqlParser::require).
//!
//! Where the grammar of ADQL 2.1 disagrees with its text or with SQL-92, which ADQL is based on:
//! - INTERSECT is evaluated before UNION and EXCEPT, by Section 4.6.6.
//! - Joins must have either NATURAL or a join condition, by SQL-92 and Lyonetia.
//! - There is no `%` operator, though an example in Section 4.5.1 has it. MOD is the same.
//!
//! What is allowed besides the grammar:
//! - `*` among other items of the select list, from Lyonetia.
//! - A semicolon at the end of the query.
//!
//! The size of a query is limited, see [`MAX_OPERATIONS`](adql_parser::MAX_OPERATIONS) and
//! [`parse_adql`](adql_parser::parse_adql).

mod adql_parser;
mod expression;
mod query;
mod table;
#[cfg(test)]
mod test_utils;
mod tokens;

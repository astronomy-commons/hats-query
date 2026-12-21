//! ADQL parser.
//!
//! A recursive descent parser of the grammar given in Appendix A of the ADQL standard. From
//! sqlparser it takes the tokenizer, the cursor over tokens and the syntax tree, but none of the
//! SQL grammar, so nothing but ADQL is accepted, and only the words reserved by ADQL are reserved.
//!
//! Methods are named after the grammar rules they parse, differences between versions of the
//! standard are found by [`AdqlParser::since`](adql_parser::AdqlParser::since) and
//! [`AdqlParser::require`](adql_parser::AdqlParser::require), optional features are checked by
//! [`AdqlParser::require_feature`](adql_parser::AdqlParser::require_feature).
//!
//! The parser knows the functions defined by the standard with their arguments. User defined
//! functions must have a prefix, which is a SHOULD of Section 4.3.1, the allowed ones are given in
//! [`AdqlOptions`](crate::adql::AdqlOptions). Which functions are implemented, as well as names
//! and data types, is checked when the query is planned.
//!
//! Where the grammar of ADQL 2.1 disagrees with its text or with SQL-92, which ADQL is based on:
//! - Any expression returning a point is allowed where a point is, by Sections 4.2.14 and 4.2.16,
//!   not only columns and functions.
//! - INTERSECT is evaluated before UNION and EXCEPT, by Section 4.6.6.
//! - Joins must have either NATURAL or a join condition, by SQL-92 and Lyonetia.
//! - There is no `%` operator, though an example in Section 4.5.1 has it. MOD is the same.
//! - Arguments of RAND and the second arguments of ROUND and TRUNCATE are literals, by the grammar.
//! - A string literal as the first argument of a geometry is always its coordinate system, though
//!   `POINT('1', 2)` may also be a point given by its coordinates.
//!
//! What is allowed besides the grammar:
//! - `*` among other items of the select list, from Lyonetia.
//! - NULL as the coordinate system of a geometry, from Lyonetia.
//! - A semicolon at the end of the query.
//!
//! The size of a query is limited, see [`AdqlLimits`](crate::adql::AdqlLimits).

mod adql_parser;
mod expression;
mod function;
mod query;
mod table;
mod tokens;

pub(super) use adql_parser::{error_at, parse_adql};
pub(super) use expression::is_unsigned_integer_literal;

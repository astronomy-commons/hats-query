//! Options of ADQL parsing.

use crate::adql::dialect::{is_identifier_part, is_identifier_start};
use crate::adql::features::AdqlFeatures;
use crate::adql::version::AdqlVersion;

/// What is allowed in ADQL queries.
///
/// There are no defaults, the service decides what it allows.
#[derive(Debug, Clone, Copy)]
pub struct AdqlOptions {
    pub version: AdqlVersion,
    /// Optional features, which the service supports.
    pub features: AdqlFeatures,
    /// Prefixes of user defined functions, if it is empty, there are no such functions.
    ///
    /// By the standard their names SHOULD have a prefix, so a function which is neither defined by
    /// the standard nor has one of these prefixes is an error. It also means that DataFusion's own
    /// functions, which are not a part of ADQL, can't be called, unless their names have one of
    /// the prefixes.
    pub function_prefixes: &'static [FunctionPrefix],
    pub limits: AdqlLimits,
}

/// Limits of the size of ADQL queries, which keep the parser and the planner within their stacks.
#[derive(Debug, Clone, Copy)]
pub struct AdqlLimits {
    /// The maximum length of the query in bytes.
    ///
    /// Time and memory of parsing and planning grow with the length, which the other limits don't
    /// bound, for example in a long list of `IN`. It is checked before anything else.
    pub max_length: usize,
    /// The maximum nesting of parentheses, including ones of subqueries and functions, and of
    /// joins with their conditions after later joins, like `a JOIN b JOIN c ON ... ON ...`.
    pub max_nesting: usize,
    /// The maximum total number of tables and operators joining expressions or queries in chains.
    ///
    /// Chains like `a + b + c` or `a JOIN b JOIN c` are not nested in the query, but are nested in
    /// its syntax tree and in its plan, so a too long one overflows the stack of the planner, or
    /// even of the destructor of the tree. In release builds DataFusion overflows the 2 MiB stack
    /// of a Tokio worker at some length between 1,000 and 2,000.
    pub max_operations: usize,
}

/// The prefix of user defined functions, it names the institute or project which created them.
///
/// For example, `gavo_` is for functions of the German Astrophysical Virtual Observatory, and
/// `ivo_` is reserved for functions defined by IVOA, like ones of the Catalogue of ADQL User Defined
/// Functions. See ADQL 2.1 Section 4.3.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FunctionPrefix(&'static str);

impl FunctionPrefix {
    /// Returns `None` unless the prefix may start a regular identifier and ends with an underscore.
    ///
    /// Unwrap it in a constant to check the prefix at compile time.
    pub const fn new(prefix: &'static str) -> Option<Self> {
        let Some((b'_', name)) = prefix.as_bytes().split_last() else {
            return None;
        };
        let Some((&first, mut rest)) = name.split_first() else {
            return None;
        };
        if !is_identifier_start(first) {
            return None;
        }
        while let Some((&byte, tail)) = rest.split_first() {
            if !is_identifier_part(byte) {
                return None;
            }
            rest = tail;
        }
        Some(Self(prefix))
    }

    pub const fn as_str(self) -> &'static str {
        self.0
    }

    /// Whether the function name, in any letter case, is a regular identifier with this prefix.
    pub(super) fn matches(self, function: &str) -> bool {
        function
            .split_at_checked(self.0.len())
            .is_some_and(|(prefix, name)| {
                prefix.eq_ignore_ascii_case(self.0)
                    && !name.is_empty()
                    && name.bytes().all(is_identifier_part)
            })
    }
}

#[cfg(test)]
#[path = "options_tests.rs"]
mod tests;

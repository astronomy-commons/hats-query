//! Function calls.
//!
//! Names and arguments of the functions defined by the standard are checked here. Any other function
//! is user defined and must have one of the prefixes given in the options, which tell who created
//! the function, see ADQL 2.1 Section 4.3.1. Its arguments are checked when the query is planned.

use crate::adql::features::AdqlFeature;
use crate::adql::functions::StandardFunction;
use crate::adql::keywords::{is_reserved_keyword, keyword};
use crate::adql::parser::adql_parser::{AdqlParser, Result, error_at, unquoted_word};
use crate::adql::parser::expression::{Expression, ExpressionKind};
use crate::adql::version::AdqlVersion;
use datafusion::sql::sqlparser::ast::{
    CastKind, CharacterLength, DataType, DuplicateTreatment, Expr, Function, FunctionArg,
    FunctionArgExpr, FunctionArgumentList, FunctionArguments, Ident, ObjectName, TimezoneInfo,
};
use datafusion::sql::sqlparser::tokenizer::{Location, Token};

/// Parameters and the result of a function defined by the standard.
#[derive(Clone, Copy)]
struct Signature {
    parameters: Parameters,
    result: ExpressionKind,
}

/// Parameters of a standard function.
#[derive(Clone, Copy)]
enum Parameters {
    /// Each of them is required
    Fixed(&'static [Parameter]),
    /// An optional unsigned integer literal
    Seed,
    /// A number and an optional number of decimal places
    Rounding,
    /// Two points or, since ADQL 2.1, four coordinates
    Distance,
    /// A coordinate system and two coordinates
    Coordinates,
    /// A coordinate system, a center and sizes
    CenteredShape { n_sizes: usize },
    /// A coordinate system and vertices
    Vertices,
    /// One or more values
    Values,
}

/// A required parameter.
#[derive(Clone, Copy)]
enum Parameter {
    Numeric,
    String,
    StringLiteral,
    Geometry,
    Point,
    /// A string with a region description, must be a literal since ADQL 2.1
    Region,
}

impl Signature {
    fn of(function: StandardFunction) -> Self {
        use ExpressionKind as Kind;
        use Parameter as P;
        use Parameters::{
            CenteredShape, Coordinates, Distance, Fixed, Rounding, Seed, Values, Vertices,
        };
        use StandardFunction as F;

        let (parameters, result) = match function {
            F::Abs
            | F::Acos
            | F::Asin
            | F::Atan
            | F::Ceiling
            | F::Cos
            | F::Cot
            | F::Degrees
            | F::Exp
            | F::Floor
            | F::Log
            | F::Log10
            | F::Radians
            | F::Sin
            | F::Sqrt
            | F::Tan => (Fixed(&[P::Numeric]), Kind::Numeric),
            F::Atan2 | F::Mod | F::Power => (Fixed(&[P::Numeric, P::Numeric]), Kind::Numeric),
            F::Pi => (Fixed(&[]), Kind::Numeric),
            F::Rand => (Seed, Kind::Numeric),
            F::Round | F::Truncate => (Rounding, Kind::Numeric),

            F::Area => (Fixed(&[P::Geometry]), Kind::Numeric),
            F::Box => (CenteredShape { n_sizes: 2 }, Kind::Geometry),
            F::Centroid => (Fixed(&[P::Geometry]), Kind::Centroid),
            F::Circle => (CenteredShape { n_sizes: 1 }, Kind::Geometry),
            F::Contains | F::Intersects => (Fixed(&[P::Geometry, P::Geometry]), Kind::Numeric),
            F::Coord1 | F::Coord2 => (Fixed(&[P::Point]), Kind::Numeric),
            F::Coordsys => (Fixed(&[P::Geometry]), Kind::String),
            F::Distance => (Distance, Kind::Numeric),
            F::Point => (Coordinates, Kind::Point),
            F::Polygon => (Vertices, Kind::Geometry),
            F::Region => (Fixed(&[P::Region]), Kind::Geometry),

            F::Coalesce => (Values, Kind::Primary),
            F::InUnit => (Fixed(&[P::Numeric, P::StringLiteral]), Kind::Numeric),
            F::Lower | F::Upper => (Fixed(&[P::String]), Kind::String),
        };
        Self { parameters, result }
    }
}

/// Parsed arguments of a standard function, with everything needed to check them.
struct Arguments<'a> {
    /// The function name in upper case
    function: &'a str,
    args: &'a [Expression],
    version: AdqlVersion,
    /// Location of the function name
    location: Location,
}

impl<'a> Arguments<'a> {
    fn check(&self, parameters: Parameters) -> Result<()> {
        let since_2_1 = self.version >= AdqlVersion::V2_1;
        match parameters {
            Parameters::Fixed(parameters) => {
                if self.args.len() != parameters.len() {
                    return self.wrong_count(&parameters.len().to_string());
                }
                self.args
                    .iter()
                    .zip(parameters)
                    .try_for_each(|(arg, &parameter)| self.check_one(arg, parameter))
            }
            Parameters::Seed => match self.args {
                [] => Ok(()),
                [seed] => seed.check(seed.is_unsigned_integer(), "an unsigned integer literal"),
                _ => self.wrong_count("0 or 1"),
            },
            Parameters::Rounding => match self.args {
                [number] => self.check_one(number, Parameter::Numeric),
                [number, places] => {
                    self.check_one(number, Parameter::Numeric)?;
                    places.check(places.is_signed_integer(), "an integer literal")
                }
                _ => self.wrong_count("1 or 2"),
            },
            Parameters::Distance => match self.args {
                [_, _] => self.check_all(self.args, Parameter::Point),
                [_, _, _, _] if since_2_1 => self.check_all(self.args, Parameter::Numeric),
                _ => self.wrong_count(if since_2_1 { "2 or 4" } else { "2" }),
            },
            Parameters::Coordinates => match self.without_coordinate_system()? {
                coordinates @ [_, _] => self.check_all(coordinates, Parameter::Numeric),
                other => self.error(&format!("two coordinates, found: {}", other.len())),
            },
            Parameters::CenteredShape { n_sizes } => self.check_centered_shape(n_sizes),
            Parameters::Vertices => self.check_vertices(),
            Parameters::Values => match self.args {
                [] => self.error("at least one argument"),
                _ => Ok(()),
            },
        }
    }

    fn check_one(&self, arg: &Expression, parameter: Parameter) -> Result<()> {
        let kind = arg.kind();
        match parameter {
            Parameter::Numeric => arg.check(kind.is_numeric(), "a numeric expression"),
            Parameter::String => arg.check(kind.is_string(), "a string expression"),
            Parameter::StringLiteral => arg.check(arg.is_string_literal(), "a string literal"),
            Parameter::Geometry => arg.check(kind.is_geometry(self.version), "a geometry"),
            Parameter::Point => arg.check(kind.is_point(self.version), "a point"),
            Parameter::Region => {
                let parameter = if self.version >= AdqlVersion::V2_1 {
                    Parameter::StringLiteral
                } else {
                    Parameter::String
                };
                self.check_one(arg, parameter)
            }
        }
    }

    fn check_all(&self, args: &[Expression], parameter: Parameter) -> Result<()> {
        args.iter()
            .try_for_each(|arg| self.check_one(arg, parameter))
    }

    /// Arguments after the coordinate system: a literal, which is optional since ADQL 2.1.
    ///
    /// ADQL 2.0 allowed any string expression, but its erratum 3 requires a literal.
    fn without_coordinate_system(&self) -> Result<&'a [Expression]> {
        match self.args {
            [first, rest @ ..]
                if first.is_string_literal() || first.kind() == ExpressionKind::Null =>
            {
                Ok(rest)
            }
            args if self.version >= AdqlVersion::V2_1 => Ok(args),
            _ => self.error("a coordinate system string as the first argument"),
        }
    }

    /// A center, given by two coordinates or, since ADQL 2.1, a point, and `n_sizes` numbers.
    fn check_centered_shape(&self, n_sizes: usize) -> Result<()> {
        let args = self.without_coordinate_system()?;
        match args {
            _ if args.len() == 2 + n_sizes => self.check_all(args, Parameter::Numeric),
            [center, sizes @ ..] if sizes.len() == n_sizes && self.version >= AdqlVersion::V2_1 => {
                self.check_one(center, Parameter::Point)?;
                self.check_all(sizes, Parameter::Numeric)
            }
            _ => self.error(&format!(
                "a center and {n_sizes} size(s), found: {} argument(s) \
                 besides the coordinate system",
                args.len()
            )),
        }
    }

    /// Three or more vertices, given by coordinate pairs or, since ADQL 2.1, points.
    fn check_vertices(&self) -> Result<()> {
        let args = self.without_coordinate_system()?;
        let count = args.len();
        // Columns could be both numbers and points, so six columns are valid in both ways
        if self.version >= AdqlVersion::V2_1
            && count >= 3
            && args.iter().all(|arg| arg.kind().is_point(self.version))
        {
            return Ok(());
        }
        if count >= 6 && count.is_multiple_of(2) {
            return self.check_all(args, Parameter::Numeric);
        }
        self.error(&format!(
            "three or more vertices, found: {count} argument(s) besides the coordinate system"
        ))
    }

    fn wrong_count<T>(&self, expected: &str) -> Result<T> {
        self.error(&format!(
            "{expected} argument(s), found: {}",
            self.args.len()
        ))
    }

    fn error<T>(&self, expected: &str) -> Result<T> {
        Err(error_at(
            format!("Expected: {} to have {expected}", self.function),
            self.location,
        ))
    }
}

impl AdqlParser {
    /// Any function after its `name`, the next token must be a left parenthesis.
    pub(super) fn parse_function(&mut self, name: Ident) -> Result<Expression> {
        match name.value.to_ascii_uppercase().as_str() {
            "COUNT" => self.parse_count(name),
            "AVG" | "MAX" | "MIN" | "SUM" => self.parse_aggregate(name),
            "CAST" => self.parse_cast(name.span.start),
            function => self.parse_scalar_function(name, function),
        }
    }

    /// Any function with usual arguments, `function` is its name in upper case.
    fn parse_scalar_function(&mut self, name: Ident, function: &str) -> Result<Expression> {
        let location = name.span.start;
        let standard = self.find_standard_function(function, location)?;
        let args = self.parenthesized(|parser| {
            if parser.tokens.peek().token == Token::RParen {
                return Ok(vec![]);
            }
            parser.comma_separated(Self::parse_operand)
        })?;
        let kind = match standard {
            Some(standard) => {
                let signature = Signature::of(standard);
                let arguments = Arguments {
                    function,
                    args: &args,
                    version: self.version,
                    location,
                };
                arguments.check(signature.parameters)?;
                signature.result
            }
            None => ExpressionKind::UserFunction,
        };
        let args = args
            .into_iter()
            .map(|arg| Ok(FunctionArgExpr::Expr(arg.into_value()?)))
            .collect::<Result<_>>()?;
        Ok(function_call(name, None, args, kind))
    }

    /// Finds the function by its name in upper case, `None` is for user defined ones.
    ///
    /// Returns an error if the function is not allowed.
    fn find_standard_function(
        &self,
        function: &str,
        location: Location,
    ) -> Result<Option<StandardFunction>> {
        if let Some(standard) = StandardFunction::find(function) {
            self.require(standard.since(), function, location)?;
            if let Some(feature) = standard.feature() {
                self.require_feature(feature, location)?;
            }
            return Ok(Some(standard));
        }
        if is_reserved_keyword(function, self.version) {
            return Err(error_at(
                format!(
                    "{function} is a reserved word of {}, but not a function",
                    self.version
                ),
                location,
            ));
        }
        if self
            .function_prefixes
            .iter()
            .any(|prefix| prefix.matches(function))
        {
            return Ok(None);
        }
        let prefixes = self.function_prefixes.iter().map(|prefix| prefix.as_str());
        let prefixes = prefixes.collect::<Vec<_>>().join(", ");
        let user_defined = if prefixes.is_empty() {
            "there are no user defined functions".to_owned()
        } else {
            format!("names of user defined functions start with: {prefixes}")
        };
        Err(error_at(
            format!(
                "{function} is not a function of {}, {user_defined}",
                self.version
            ),
            location,
        ))
    }

    /// `<set_function_specification>` after COUNT: `(*)` or the same as of any other one
    fn parse_count(&mut self, name: Ident) -> Result<Expression> {
        if *self.tokens.peek_nth(1) != Token::Mul {
            return self.parse_aggregate(name);
        }
        self.parenthesized(|parser| parser.tokens.expect(&Token::Mul))?;
        let args = vec![FunctionArgExpr::Wildcard];
        Ok(function_call(name, None, args, ExpressionKind::Primary))
    }

    /// `<general_set_function>` after its name: `([ DISTINCT | ALL ] value)`
    fn parse_aggregate(&mut self, name: Ident) -> Result<Expression> {
        let (duplicate_treatment, value) = self.parenthesized(|parser| {
            let duplicate_treatment = if parser.tokens.consume_keyword(keyword!(DISTINCT)) {
                Some(DuplicateTreatment::Distinct)
            } else if parser.tokens.consume_keyword(keyword!(ALL)) {
                Some(DuplicateTreatment::All)
            } else {
                None
            };
            Ok((duplicate_treatment, parser.parse_value_expression()?))
        })?;
        let args = vec![FunctionArgExpr::Expr(value)];
        Ok(function_call(
            name,
            duplicate_treatment,
            args,
            ExpressionKind::Primary,
        ))
    }

    /// `<cast_specification>` after CAST, which is at the given `location`
    fn parse_cast(&mut self, location: Location) -> Result<Expression> {
        self.require_feature(AdqlFeature::Cast, location)?;
        let expr = self.parenthesized(|parser| {
            let value = parser.parse_value_expression()?;
            parser.tokens.expect_keyword(keyword!(AS))?;
            Ok(Expr::Cast {
                kind: CastKind::Cast,
                expr: Box::new(value),
                data_type: parser.parse_cast_target()?,
                format: None,
            })
        })?;
        Ok(Expression::new(expr, ExpressionKind::Primary, location))
    }

    /// `<cast_target>`
    fn parse_cast_target(&mut self) -> Result<DataType> {
        const EXPECTED: &str = "one of CHAR, VARCHAR, SMALLINT, INTEGER, BIGINT, REAL, \
                                DOUBLE PRECISION, TIMESTAMP, POINT, CIRCLE, POLYGON";
        let next = self.tokens.peek();
        let span = next.span;
        let Some(target) = unquoted_word(&next.token).map(str::to_ascii_uppercase) else {
            return self.tokens.unexpected(EXPECTED);
        };
        let simple = match target.as_str() {
            "CHAR" => {
                self.tokens.advance();
                return Ok(DataType::Char(self.parse_optional_length()?));
            }
            "VARCHAR" => {
                self.tokens.advance();
                return Ok(DataType::Varchar(self.parse_optional_length()?));
            }
            "DOUBLE" => {
                self.tokens.advance();
                self.tokens.expect_keyword(keyword!(PRECISION))?;
                return Ok(DataType::DoublePrecision);
            }
            "SMALLINT" => DataType::SmallInt(None),
            "INTEGER" => DataType::Integer(None),
            "BIGINT" => DataType::BigInt(None),
            "REAL" => DataType::Real,
            "TIMESTAMP" => DataType::Timestamp(None, TimezoneInfo::None),
            // sqlparser has no types for spherical geometries
            "POINT" | "CIRCLE" | "POLYGON" => {
                DataType::Custom(ObjectName::from(Ident::with_span(span, target)), vec![])
            }
            _ => return self.tokens.unexpected(EXPECTED),
        };
        self.tokens.advance();
        Ok(simple)
    }

    /// `[ ( <length> ) ]`, the length is greater than 0 by SQL-92 Section 6.1.
    fn parse_optional_length(&mut self) -> Result<Option<CharacterLength>> {
        if self.tokens.peek().token != Token::LParen {
            return Ok(None);
        }
        let length = self.parenthesized(Self::parse_unsigned_decimal)?;
        if length.value == 0 {
            return Err(error_at(
                "Expected: a length greater than 0, found: 0",
                length.span.start,
            ));
        }
        Ok(Some(CharacterLength::IntegerLength {
            length: length.value,
            unit: None,
        }))
    }
}

/// A call of the function with nothing but the arguments.
fn function_call(
    name: Ident,
    duplicate_treatment: Option<DuplicateTreatment>,
    args: Vec<FunctionArgExpr>,
    kind: ExpressionKind,
) -> Expression {
    let location = name.span.start;
    let function = Function {
        name: ObjectName::from(name),
        uses_odbc_syntax: false,
        parameters: FunctionArguments::None,
        args: FunctionArguments::List(FunctionArgumentList {
            duplicate_treatment,
            args: args.into_iter().map(FunctionArg::Unnamed).collect(),
            clauses: vec![],
        }),
        within_group: vec![],
        filter: None,
        null_treatment: None,
        over: None,
    };
    Expression::new(Expr::Function(function), kind, location)
}

#[cfg(test)]
#[path = "function_tests.rs"]
mod tests;

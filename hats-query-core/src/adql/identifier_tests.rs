//! Unit tests of [`crate::adql::identifier`].

use super::*;

#[test]
fn schema_of_unqualified() {
    assert!(schema_of("unqualified").is_err());
}

#[test]
fn schema_of_qualified() {
    for (table_name, expected) in [
        ("schema.table", "schema"),
        ("MySchema.table", "MySchema"),
        (r#""my schema".table"#, "my schema"),
        ("catalog.schema.table", "schema"),
    ] {
        assert_eq!(schema_of(table_name).unwrap(), expected, "{table_name}");
    }
}

#[test]
fn regular() {
    for name in ["ra", "ra_error", "mag2", "x", "coord"] {
        assert!(
            matches!(delimit_if_needed(name), Cow::Borrowed(n) if n == name),
            "{name}"
        );
    }
}

#[test]
fn delimited() {
    for (name, expected) in [
        ("_healpix_29", r#""_healpix_29""#),
        ("2mass", r#""2mass""#),
        ("RA", r#""RA""#),
        ("Ra", r#""Ra""#),
        ("INTERSECTS12", r#""INTERSECTS12""#),
        ("a b", r#""a b""#),
        (r#"a"b"#, r#""a""b""#),
        ("", r#""""#),
    ] {
        assert_eq!(delimit_if_needed(name), expected, "{name}");
    }
}

#[test]
fn reserved() {
    for (name, expected) in [
        ("size", r#""size""#),
        ("SIZE", r#""SIZE""#),
        ("absolute", r#""absolute""#),
        ("zone", r#""zone""#),
        ("select", r#""select""#),
        ("point", r#""point""#),
        ("intersects", r#""intersects""#),
        ("top", r#""top""#),
        ("in_unit", r#""in_unit""#),
    ] {
        assert_eq!(delimit_if_needed(name), expected, "{name}");
    }
}

#[test]
fn regular_identifiers() {
    for name in ["ra", "RA", "Mag_2", "x", "coord", "intersects12"] {
        assert!(is_regular_identifier(name), "{name}");
    }
    for name in [
        "", "_ra", "2mass", "a b", "a-b", "s.t", "ä", "select", "SIZE", "point",
    ] {
        assert!(!is_regular_identifier(name), "{name}");
    }
}

#[test]
fn not_reserved() {
    for name in ["coord", "intersects12", "value_", "sizes"] {
        assert!(!is_reserved_keyword(name, AdqlVersion::V2_1), "{name}");
    }
}

#[test]
fn reserved_since_adql21() {
    for name in ["BIGINT", "cot", "Ilike", "IN_UNIT", "offset"] {
        assert!(!is_reserved_keyword(name, AdqlVersion::V2_0), "{name}");
        assert!(is_reserved_keyword(name, AdqlVersion::V2_1), "{name}");
    }
}

//! Unit tests of [`crate::adql::keywords`].

use super::*;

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

#[test]
fn reserved_in_any_case() {
    let first_and_last = |list: &[&'static str]| [list[0], list[list.len() - 1]];
    let lists = [
        SQL_RESERVED_KEYWORDS,
        ADQL_RESERVED_KEYWORDS,
        ADQL21_RESERVED_KEYWORDS,
    ];
    for name in lists
        .into_iter()
        .flat_map(first_and_last)
        .chain(["select", "Char_Length", "log10"])
    {
        assert!(is_reserved_keyword(name, AdqlVersion::V2_1), "{name}");
        assert!(
            is_reserved_keyword(&name.to_ascii_lowercase(), AdqlVersion::V2_1),
            "{name}"
        );
    }
    for name in ["", "selec", "selects", "char_lengt", "absolutely", "zone_"] {
        assert!(!is_reserved_keyword(name, AdqlVersion::V2_1), "{name}");
    }
}

#[test]
fn keyword_versions() {
    assert_eq!(keyword!(SELECT).since(), AdqlVersion::V2_0);
    assert_eq!(keyword!(OFFSET).since(), AdqlVersion::V2_1);
    assert_eq!(keyword!(OFFSET).keyword(), Keyword::OFFSET);
    assert_eq!(keyword!(OFFSET).name(), "OFFSET");
    assert_eq!(keyword!(CURRENT_DATE).name(), "CURRENT_DATE");
}

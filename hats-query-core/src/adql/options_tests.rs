//! Unit tests of [`crate::adql::options`].

use super::*;

#[test]
fn valid_prefixes() {
    for prefix in ["ivo_", "IVO_", "h2_", "my_project_"] {
        assert!(FunctionPrefix::new(prefix).is_some(), "{prefix}");
    }
    for prefix in [
        "",
        "_",
        "ivo",
        "2mass_",
        "_ivo_",
        "my-project_",
        "ivo_ ",
        "é_",
    ] {
        assert!(FunctionPrefix::new(prefix).is_none(), "{prefix}");
    }
}

#[test]
fn matches() {
    const PREFIX: FunctionPrefix = FunctionPrefix::new("ivo_").unwrap();
    for function in ["ivo_f", "IVO_F", "Ivo_hasword2", "ivo_2mass", "ivo__f"] {
        assert!(PREFIX.matches(function), "{function}");
    }
    for function in ["ivo_", "ivo", "ivof", "my_ivo_f", "ivo_f-g", "ivo_é", ""] {
        assert!(!PREFIX.matches(function), "{function}");
    }
}

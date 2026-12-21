//! Unit tests of [`crate::adql::register`].

use super::*;

/// Functions are registered unless they are not implemented, so DataFusion's functions of the same
/// names can't be called instead.
#[test]
fn implemented_functions_are_registered() {
    let ctx = SessionContext::new();
    register_adql(&ctx);
    let state = ctx.state();
    for &function in StandardFunction::ALL {
        let name = function.name().to_ascii_lowercase();
        let implemented = !matches!(Implementation::of(function), Implementation::Missing);
        assert_eq!(
            state.scalar_functions().contains_key(&name),
            implemented,
            "{name}"
        );
    }
}

//! Unit tests of [`crate::adql::features`].

use super::*;

#[test]
fn sets() {
    let set = AdqlFeatures::of(&[AdqlFeature::Union, AdqlFeature::Offset]);
    assert!(set.contains(AdqlFeature::Union) && set.contains(AdqlFeature::Offset));
    assert!(!set.contains(AdqlFeature::Except));
    assert_eq!(
        set.without(AdqlFeature::Union).with(AdqlFeature::Union),
        set
    );
    for &feature in AdqlFeature::ALL {
        assert!(AdqlFeatures::ALL.contains(feature), "{feature:?}");
        assert!(!AdqlFeatures::NONE.contains(feature), "{feature:?}");
        assert!(
            !AdqlFeatures::ALL.without(feature).contains(feature),
            "{feature:?}"
        );
    }
}

/// The capabilities of ADQL 2.1 Appendix B.
#[test]
fn capabilities() {
    assert_eq!(
        AdqlFeature::Contains.type_ivoid(),
        "ivo://ivoa.net/std/tapregext#features-adqlgeo"
    );
    assert_eq!(
        AdqlFeature::Offset.type_ivoid(),
        "ivo://ivoa.net/std/tapregext#features-adql-offset"
    );
    assert_eq!(AdqlFeature::InUnit.name(), "IN_UNIT");
}

#[test]
fn debug() {
    let features = AdqlFeatures::of(&[AdqlFeature::Offset, AdqlFeature::Area]);
    assert_eq!(format!("{features:?}"), r#"{"AREA", "OFFSET"}"#);
    assert_eq!(format!("{:?}", AdqlFeatures::NONE), "{}");
}

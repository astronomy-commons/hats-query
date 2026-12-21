//! Unit tests of [`crate::error`].

use super::*;

/// Plan error, as DataFusion gives for an unknown table.
fn plan() -> DataFusionError {
    DataFusionError::Plan("table 'x' not found".to_owned())
}

#[test]
fn kind_of_datafusion_errors() {
    let not_found = object_store::Error::NotFound {
        path: "x".to_owned(),
        source: "missing".into(),
    };
    let cases = [
        (plan(), CoreErrorKind::InvalidInput),
        (plan().context("Planning"), CoreErrorKind::InvalidInput),
        (
            DataFusionError::Shared(Arc::new(DataFusionError::NotImplemented("x".to_owned()))),
            CoreErrorKind::NotSupported,
        ),
        (
            DataFusionError::Collection(vec![
                DataFusionError::ResourcesExhausted("x".to_owned()),
                plan(),
            ]),
            CoreErrorKind::ResourcesExhausted,
        ),
        (
            DataFusionError::ArrowError(Box::new(ArrowError::DivideByZero), None),
            CoreErrorKind::InvalidInput,
        ),
        (
            DataFusionError::Configuration("x".to_owned()),
            CoreErrorKind::InvalidData,
        ),
        (
            DataFusionError::ObjectStore(Box::new(not_found)),
            CoreErrorKind::NotFound,
        ),
        (
            DataFusionError::IoError(std::io::Error::other("x")),
            CoreErrorKind::Io,
        ),
        (
            DataFusionError::Execution("x".to_owned()),
            CoreErrorKind::Internal,
        ),
        (
            DataFusionError::External(Box::new(std::fmt::Error)),
            CoreErrorKind::Internal,
        ),
        (
            DataFusionError::External(Box::new(CoreError::from(plan()))).context("Running"),
            CoreErrorKind::InvalidInput,
        ),
    ];
    for (error, expected) in cases {
        let message = error.to_string();
        assert_eq!(CoreError::from(error).kind(), expected, "{message}");
    }
}

#[test]
fn context_chain() {
    let error = CoreError::from(plan().context("Planning"));
    assert_eq!(error.to_string(), "Planning");
    let source = std::error::Error::source(&error).expect("Context has a source");
    assert_eq!(source.to_string(), plan().to_string());
    assert!(std::error::Error::source(source).is_none());
}

#[test]
fn unwraps_datafusion_wrappers() {
    let inner = CoreError::from(plan().context("Planning"));
    let wrapped = DataFusionError::Shared(Arc::new(
        DataFusionError::External(Box::new(inner)).context("Running"),
    ));
    let error = CoreError::from(wrapped);
    let CoreError::Context {
        message, source, ..
    } = &error
    else {
        panic!("Not a context: {error:?}");
    };
    assert_eq!(message, "Running");
    assert!(matches!(source.as_ref(), CoreError::Context { message, .. } if message == "Planning"));
}

#[test]
fn round_trip_through_datafusion() {
    let error = CoreError::from(DataFusionError::External(Box::new(CoreError::from(
        plan().context("Planning"),
    ))));
    let datafusion = DataFusionError::from(error);
    assert!(matches!(
        &datafusion,
        DataFusionError::Context(message, inner)
            if message == "Planning" && matches!(**inner, DataFusionError::Plan(_))
    ));
    assert!(matches!(
        CoreError::from(datafusion),
        CoreError::Context { source, .. } if matches!(*source, CoreError::DataFusion { .. })
    ));
}

#[test]
fn location_of_question_mark() {
    fn fails() -> CoreResult<()> {
        Err(plan())?
    }
    let line = line!() - 2;
    match fails() {
        Err(CoreError::DataFusion { location, .. }) => {
            assert_eq!(location.file(), file!());
            assert_eq!(location.line(), line);
        }
        other => panic!("Not a DataFusion error: {other:?}"),
    }
}

#[test]
fn report() {
    let error = CoreError::from(plan().context("Planning").context("Running"));
    assert_eq!(
        error.report().to_string(),
        "Running: Planning: Error during planning: table 'x' not found"
    );
}

#[test]
fn report_without_repeated_cause() {
    // Like third-party errors with the source in their message, e.g. object_store's
    let error = CoreError::from(plan().context(format!("Planning: {}", plan())));
    assert_eq!(
        error.report().to_string(),
        "Planning: Error during planning: table 'x' not found"
    );
}

#[test]
fn report_of_cause_only() {
    let error = CoreError::from(plan().context(plan().to_string()));
    assert_eq!(
        error.report().to_string(),
        "Error during planning: table 'x' not found"
    );
}

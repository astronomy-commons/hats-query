//! Unit tests of [`crate::error`].

use super::*;
use axum::body::to_bytes;
use datafusion::error::DataFusionError;

/// Body of `response` as text.
async fn body(response: Response) -> String {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// Server failure: a DataFusion execution error with a context.
fn server_failure() -> ApiError {
    CoreError::from(DataFusionError::Execution("boom".to_owned()).context("Running")).into()
}

#[tokio::test]
async fn client_error_shows_report() {
    let error: ApiError =
        CoreError::from(DataFusionError::Plan("no table".to_owned()).context("Planning")).into();
    let response = error.into_response();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body(response).await,
        "Planning: Error during planning: no table"
    );
}

#[tokio::test]
async fn server_error_hidden() {
    let response = developer_details(server_failure().into_response(), false).await;
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body(response).await, "Internal Server Error");
}

#[tokio::test]
async fn server_error_shown_in_developer_mode() {
    let response = developer_details(server_failure().into_response(), true).await;
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body(response).await, "Running: Execution error: boom");
}

#[tokio::test]
async fn other_responses_kept_in_developer_mode() {
    let response = developer_details(ApiError::InvalidHost.into_response(), true).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body(response).await, "Missing or invalid Host header");
}

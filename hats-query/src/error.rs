//! Errors of the HTTP handlers, and the responses they give.

use axum::body::Body;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use hats_query_core::tap::TapQueryParamsError;
use hats_query_core::{CoreError, CoreErrorKind, CoreErrorReport};
use snafu::Snafu;
use tokio::task::JoinError;

/// Failure to handle a request: invalid by the client, 4xx, or of the server, 5xx.
#[derive(Debug, Snafu)]
#[snafu(visibility(pub(crate)))]
pub(crate) enum ApiError {
    /// Invalid TAP query parameters, transparent.
    #[snafu(transparent)]
    TapParams { source: TapQueryParamsError },
    /// Host header which is missing or not a "host[:port]".
    #[snafu(display("Missing or invalid Host header"))]
    InvalidHost,
    /// Error of the core library, transparent.
    #[snafu(transparent)]
    Core { source: CoreError },
    /// Failure to render a page.
    #[snafu(display("Cannot render {page}"))]
    Render {
        page: &'static str,
        source: askama::Error,
        #[snafu(implicit)]
        location: snafu::Location,
    },
    /// Failure of a blocking task.
    #[snafu(display("Blocking task failed"))]
    Join {
        source: JoinError,
        #[snafu(implicit)]
        location: snafu::Location,
    },
}

impl ApiError {
    /// HTTP status of the response, 400 for invalid requests and 500 for failures of the server.
    pub(crate) fn status(&self) -> StatusCode {
        match self {
            Self::TapParams { .. } | Self::InvalidHost => StatusCode::BAD_REQUEST,
            Self::Core { source } => match source.kind() {
                CoreErrorKind::InvalidInput | CoreErrorKind::NotSupported => {
                    StatusCode::BAD_REQUEST
                }
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            },
            Self::Render { .. } | Self::Join { .. } => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

/// Message of a server failure, which the 500 response carries as an extension, for
/// [developer_details] to show it.
#[derive(Clone, Debug)]
struct ServerErrorReport(String);

impl IntoResponse for ApiError {
    /// Plain-text response with the message of the error and its causes, server failures are
    /// logged and answered with a generic message.
    fn into_response(self) -> Response {
        let status = self.status();
        let report = CoreErrorReport::new(&self).to_string();
        if status.is_server_error() {
            tracing::error!(error = ?self, "{report}");
            let mut response = (status, "Internal Server Error").into_response();
            response.extensions_mut().insert(ServerErrorReport(report));
            response
        } else {
            (status, report).into_response()
        }
    }
}

/// Shows the message of a server failure in the response body, in `developer_mode` only.
pub(crate) async fn developer_details(response: Response, developer_mode: bool) -> Response {
    if !developer_mode {
        return response;
    }
    let Some(ServerErrorReport(report)) = response.extensions().get().cloned() else {
        return response;
    };
    let (parts, _body) = response.into_parts();
    Response::from_parts(parts, Body::from(report))
}

#[cfg(test)]
#[path = "error_tests.rs"]
mod tests;

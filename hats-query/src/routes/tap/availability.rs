//! VOSI availability endpoint.

use crate::error::{ApiError, RenderSnafu};
use crate::reposnses::xml_response;
use askama::Template;
use axum::extract::State;
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use hats_query_core::dali::DateTimeToIvoa as _;
use snafu::ResultExt as _;

/// VOSI availability template.
#[derive(Template)]
#[template(path = "tap/availability.xml")]
struct Tmpl {
    /// Server start time as a DALI timestamp.
    up_since: String,
}

/// VOSI availability document saying the service is up.
pub(super) async fn availability_handler(
    State(up_since): State<DateTime<Utc>>,
) -> Result<impl IntoResponse, ApiError> {
    let template = Tmpl {
        up_since: up_since.to_ivoa(),
    };
    let body = template.render().context(RenderSnafu {
        page: "VOSI availability",
    })?;
    Ok(xml_response(body).await)
}

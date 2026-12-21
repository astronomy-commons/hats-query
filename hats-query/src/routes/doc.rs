//! Documentation page.

use crate::error::{ApiError, RenderSnafu};
use crate::routes::TAP_PATH;
use askama::Template;
use axum::response::Html;
use snafu::ResultExt as _;

/// Documentation page template.
#[derive(Template)]
#[template(path = "doc.html")]
struct Tmpl {
    /// URL path of the TAP service.
    tap_path: &'static str,
}

/// Human-readable page describing where the services live.
pub(super) async fn doc_handler() -> Result<Html<String>, ApiError> {
    let body = Tmpl { tap_path: TAP_PATH }.render().context(RenderSnafu {
        page: "documentation",
    })?;
    Ok(Html(body))
}

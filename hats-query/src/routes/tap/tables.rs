//! VOSI tables endpoint.

use crate::error::{ApiError, RenderSnafu};
use crate::reposnses::xml_response;
use askama::Template;
use axum::extract::State;
use axum::http::header;
use axum::response::IntoResponse;
use hats_query_core::Engine;
use hats_query_core::tables::TableSet;
use snafu::ResultExt as _;
use std::sync::Arc;

/// VOSI tables template.
#[derive(Template)]
#[template(path = "tap/tables.xml")]
struct Tmpl<'a> {
    /// Known and TAP_SCHEMA tables, grouped by schema.
    table_set: &'a TableSet,
}

/// VOSI tables document describing the known tables and TAP_SCHEMA.
pub(super) async fn tables_handler(
    State(engine): State<Arc<Engine>>,
) -> Result<impl IntoResponse, ApiError> {
    let table_set = engine.table_set().await?;
    let template = Tmpl {
        table_set: &table_set,
    };
    let body = template.render().context(RenderSnafu {
        page: "VOSI tables",
    })?;
    // The tables follow the server configuration, so caches must not keep them across restarts
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        xml_response(body).await,
    ))
}

//! TAP synchronous query endpoint.

use crate::error::{ApiError, JoinSnafu};
use axum::extract::{RawForm, State};
use axum::http::header;
use axum::response::IntoResponse;
use datafusion::execution::SendableRecordBatchStream;
use datafusion::physical_plan::common::collect;
use hats_query_core::arrow_votable::write_votable;
use hats_query_core::tap::TapQueryParams;
use hats_query_core::{CoreError, Engine};
use snafu::ResultExt as _;
use std::sync::Arc;

/// MIME type of VOTable documents.
const VOTABLE_MIME: &str = "application/x-votable+xml";

/// Query results as a VOTable document, parameters come from the query string of GET or the
/// form-encoded body of POST.
///
/// Invalid parameters and queries give 400, failures of the server 500, see [ApiError]. Errors
/// are plain text for now.
pub(super) async fn sync_handler(
    State(engine): State<Arc<Engine>>,
    RawForm(form): RawForm,
) -> Result<impl IntoResponse, ApiError> {
    let params = TapQueryParams::from_pairs(form_urlencoded::parse(&form))?;
    // DALI asks to keep RUNID in the service logs
    if let Some(runid) = params.runid() {
        tracing::info!(runid, "sync query");
    }
    let stream = engine.query(params.query()).await?;
    let document = votable_document(stream).await?;
    Ok(([(header::CONTENT_TYPE, VOTABLE_MIME)], document))
}

/// Runs the query `stream` to the end, returns its results as a VOTable document.
async fn votable_document(stream: SendableRecordBatchStream) -> Result<Vec<u8>, ApiError> {
    let schema = stream.schema();
    let batches = collect(stream).await.map_err(CoreError::from)?;
    let document = tokio::task::spawn_blocking(move || {
        let mut document = Vec::new();
        write_votable(&schema, &batches, &mut document).map(|()| document)
    })
    .await
    .context(JoinSnafu)?
    .map_err(CoreError::from)?;
    Ok(document)
}

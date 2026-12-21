//! TAP synchronous query endpoint.

use axum::extract::{RawForm, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use datafusion::common::{DataFusionError, Result as DFResult};
use datafusion::execution::SendableRecordBatchStream;
use datafusion::physical_plan::common::collect;
use hats_query_core::Engine;
use hats_query_core::arrow_votable::write_votable;
use hats_query_core::configuration::Configuration;
use hats_query_core::tap::TapQueryParams;
use std::sync::Arc;

/// MIME type of VOTable documents.
const VOTABLE_MIME: &str = "application/x-votable+xml";

/// Query results as a VOTable document, parameters come from the query string of GET or the
/// form-encoded body of POST.
///
/// Invalid parameters and queries that fail to plan give 400, failures while running the query
/// or writing its results give 500. Errors are plain text for now.
pub(super) async fn sync_handler(
    State(engine): State<Arc<Engine>>,
    State(config): State<Arc<Configuration>>,
    RawForm(form): RawForm,
) -> Response {
    let params = match TapQueryParams::from_pairs(form_urlencoded::parse(&form)) {
        Ok(params) => params,
        Err(err) => return (StatusCode::BAD_REQUEST, err.to_string()).into_response(),
    };
    // DALI asks to keep RUNID in the service logs
    if let Some(runid) = params.runid() {
        tracing::info!(runid, "sync query");
    }
    let stream = match engine.query(params.query()).await {
        Ok(stream) => stream,
        Err(err) => return (StatusCode::BAD_REQUEST, err.report().to_string()).into_response(),
    };
    match votable_document(stream).await {
        Ok(document) => ([(header::CONTENT_TYPE, VOTABLE_MIME)], document).into_response(),
        Err(err) => {
            tracing::error!("sync query failed: {err}");
            let body = if config.server.developer_mode {
                err.to_string()
            } else {
                "Internal Server Error".to_owned()
            };
            (StatusCode::INTERNAL_SERVER_ERROR, body).into_response()
        }
    }
}

/// Runs the query `stream` to the end, returns its results as a VOTable document.
async fn votable_document(stream: SendableRecordBatchStream) -> DFResult<Vec<u8>> {
    let schema = stream.schema();
    let batches = collect(stream).await?;
    tokio::task::spawn_blocking(move || {
        let mut document = Vec::new();
        write_votable(&schema, &batches, &mut document)?;
        Ok(document)
    })
    .await
    .map_err(|err| DataFusionError::ExecutionJoin(Box::new(err)))?
}

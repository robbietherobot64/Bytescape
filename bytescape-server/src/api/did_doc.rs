use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;

use crate::AppState;
use crate::pds::did_doc::build_did_document;

/// GET /{handle}/.well-known/did.json
///
/// Resolves a Bytescape handle to its did:web DID document.
/// Returns 404 for unknown handles. Never exposes key material.
pub async fn get_did_document(
    Path(handle): Path<String>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    let domain = &state.config.domain;

    // Look up the PDS account by handle
    let account = match crate::db::pds::PdsAccountRow::find_by_handle(&state.db, &handle).await {
        Ok(Some(account)) => account,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({"error": "not_found", "message": "handle not found"})),
            )
                .into_response();
        }
        Err(e) => {
            tracing::error!(error = %e, handle = %handle, "database error resolving handle");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": "internal_error", "message": "internal server error"})),
            )
                .into_response();
        }
    };

    let doc = build_did_document(&account.did, &handle, domain, &account.signing_key_public);

    (StatusCode::OK, Json(doc)).into_response()
}

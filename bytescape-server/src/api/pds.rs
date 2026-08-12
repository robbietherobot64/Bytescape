//! PDS identity endpoints: native signup and DID document hosting.

use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::pds::account;
use crate::pds::did_doc::DidDocument;
use crate::pds::storage::SqlxPostgresStorage;
use crate::AppState;

/// Build the PDS API router. Mounted at `/api`; the DID document route lives
/// at the domain root (`/{handle}/.well-known/did.json`) and is registered
/// separately by [`pds_routes`].
pub fn router() -> Router<AppState> {
    Router::new().route("/pds/signup", post(signup_native))
}

/// DID-document routes, mounted at the server root (NOT under `/api`) so the
/// well-known path matches the did:web resolution spec.
pub fn pds_routes() -> Router<AppState> {
    Router::new().route("/{handle}/.well-known/did.json", get(get_did_document))
}

/// Request body for native user signup.
#[derive(Debug, Deserialize)]
pub struct SignupNativeRequest {
    /// The local part of the did:web identity (e.g. `alice`).
    handle: String,
}

/// Public identity of a newly created native user. Contains no key material.
#[derive(Debug, Serialize)]
pub struct SignupNativeResponse {
    pub user_id: String,
    pub handle: String,
    pub did: String,
    /// The URL where the user's DID document is hosted.
    pub did_document_url: String,
}

/// Create a native (Bytescape-hosted) user with a did:web identity.
///
/// The invite-code gate is a later story; this endpoint currently allows
/// self-service signup for local development.
async fn signup_native(
    State(state): State<AppState>,
    Json(req): Json<SignupNativeRequest>,
) -> AppResult<Json<SignupNativeResponse>> {
    let storage = SqlxPostgresStorage::new(state.db.clone());
    let handle = account::normalize_handle(&req.handle);
    account::validate_handle(&handle).map_err(AppError::BadRequest)?;

    // Check for a conflicting handle before creating the user row so we can
    // return a clean 409 rather than a partial user with no PDS identity.
    if storage.find_account_by_handle(&handle).await?.is_some() {
        return Err(AppError::Conflict(format!("handle {handle} is already registered")));
    }

    // TODO(follow-up): verify email + enforce the invite-code gate when the
    // auth story lands. Password is not required for a bare identity.
    let user = crate::db::users::UserRow::create(
        &state.db,
        &handle,
        None,
        None,
        "bytescape",
    )
    .await?;

    let pds_account = account::create_native_account(&storage, &user, &handle).await?;

    let did_document_url = crate::pds::did_doc::did_doc_url(&pds_account.handle);

    tracing::info!(
        user_id = %user.id,
        did = %pds_account.did,
        handle = %pds_account.handle,
        "created native PDS account"
    );

    Ok(Json(SignupNativeResponse {
        user_id: user.id.to_string(),
        handle: pds_account.handle,
        did: pds_account.did,
        did_document_url,
    }))
}

/// Serve the did:web DID document for a handle at
/// `/{handle}/.well-known/did.json`. 404 for unknown handles.
async fn get_did_document(
    State(state): State<AppState>,
    Path(handle): Path<String>,
) -> AppResult<Json<DidDocument>> {
    let storage = SqlxPostgresStorage::new(state.db.clone());
    let handle = account::normalize_handle(&handle);

    let account = storage
        .find_account_by_handle(&handle)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("no DID document for handle {handle}")))?;

    Ok(Json(DidDocument::from_account(&account)))
}

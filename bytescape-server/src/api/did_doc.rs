use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use serde::Deserialize;

use crate::AppState;
use crate::pds::did_doc::build_did_document;
use crate::pds::account::{create_pds_account, PdsAccountResponse};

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

/// Request body for account creation.
#[derive(Deserialize)]
pub struct CreateAccountRequest {
    pub username: String,
    pub email: Option<String>,
}

/// POST /api/accounts
///
/// Creates a native Bytescape user with a did:web identity.
/// Generates secp256k1 signing keys and persists to pds_accounts.
/// Invite-code gate is a later story — stubbed here.
pub async fn create_account(
    State(state): State<AppState>,
    Json(req): Json<CreateAccountRequest>,
) -> impl IntoResponse {
    let domain = &state.config.domain;

    // Basic validation
    if req.username.is_empty() || req.username.len() > 63 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": "bad_request", "message": "username must be 1-63 characters"})),
        )
            .into_response();
    }

    // Validate handle: lowercase alphanumeric + hyphens, no leading/trailing hyphen
    if !req.username.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        || req.username.starts_with('-')
        || req.username.ends_with('-')
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": "bad_request", "message": "username must be lowercase alphanumeric with hyphens"})),
        )
            .into_response();
    }

    // TODO: invite-code gate (later story)

    // Check for duplicate username
    if let Ok(Some(_)) = crate::db::users::UserRow::find_by_username(&state.db, &req.username).await {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({"error": "conflict", "message": "username already taken"})),
        )
            .into_response();
    }

    // Check for duplicate email if provided
    if let Some(email) = &req.email {
        if let Ok(Some(_)) = crate::db::users::UserRow::find_by_email(&state.db, email).await {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({"error": "conflict", "message": "email already registered"})),
            )
                .into_response();
        }
    }

    // Create user row
    let user = match crate::db::users::UserRow::create(
        &state.db,
        &req.username,
        req.email.as_deref(),
        None, // no password yet — will be set in auth flow
        "bytescape",
    )
    .await
    {
        Ok(u) => u,
        Err(e) => {
            tracing::error!(error = %e, "failed to create user");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": "internal_error", "message": "failed to create account"})),
            )
                .into_response();
        }
    };

    // Create PDS account (generates signing keys, inserts pds_accounts row)
    let pds_account = match create_pds_account(&state.db, user.id, &req.username, domain).await {
        Ok(a) => a,
        Err(e) => {
            tracing::error!(error = %e, user_id = %user.id, "failed to create PDS account");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": "internal_error", "message": "failed to create PDS identity"})),
            )
                .into_response();
        }
    };

    // Activate user
    if let Err(e) = crate::db::users::UserRow::update_status(&state.db, user.id, "active").await {
        tracing::error!(error = %e, user_id = %user.id, "failed to activate user");
    }

    // Return safe response (no key material)
    let response = PdsAccountResponse::from(&pds_account);
    (StatusCode::CREATED, Json(serde_json::to_value(response).unwrap())).into_response()
}

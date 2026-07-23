//! API — Settings routes.
//!
//! GET  /api/settings/posting-identities  — list posting identities for the authenticated user
//! POST /api/settings/posting-identity    — update a posting identity (switch between bytescape and linked)

use axum::{
    extract::State,
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{auth, error::AppError, oauth, AppState};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/settings/posting-identities", get(get_posting_identities))
        .route("/api/settings/posting-identity", post(update_posting_identity))
}

fn extract_user_id(headers: &HeaderMap, secret: &str) -> Result<Uuid, AppError> {
    let auth = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Missing or invalid Authorization header".into()))?;

    let claims = auth::validate_token(auth, secret)?;
    Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("Invalid user ID in token".into()))
}

// ---------------------------------------------------------------------------
// GET /api/settings/posting-identities
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct PostingIdentityView {
    protocol: String,
    identity_type: String,
    linked_account_id: Option<String>,
    external_username: Option<String>,
}

#[derive(sqlx::FromRow)]
struct PostingIdentityWithUsername {
    protocol: String,
    identity_type: String,
    linked_account_id: Option<Uuid>,
    external_username: Option<String>,
}

async fn get_posting_identities(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<PostingIdentityView>>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let rows: Vec<PostingIdentityWithUsername> = sqlx::query_as(
        r#"
        SELECT
            pi.protocol,
            pi.identity_type,
            pi.linked_account_id,
            la.external_username
        FROM posting_identities pi
        LEFT JOIN linked_accounts la ON la.id = pi.linked_account_id
        WHERE pi.user_id = $1
        ORDER BY pi.protocol
        "#,
    )
    .bind(user_id)
    .fetch_all(&state.db)
    .await
    .map_err(AppError::Database)?;

    let identities = rows
        .into_iter()
        .map(|r| PostingIdentityView {
            protocol: r.protocol,
            identity_type: r.identity_type,
            linked_account_id: r.linked_account_id.map(|id| id.to_string()),
            external_username: r.external_username,
        })
        .collect();

    Ok(Json(identities))
}

// ---------------------------------------------------------------------------
// POST /api/settings/posting-identity
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct UpdatePostingIdentityRequest {
    protocol: String,
    identity_type: String,
    linked_account_id: Option<Uuid>,
}

async fn update_posting_identity(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpdatePostingIdentityRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    // Validate protocol
    if req.protocol != "atproto" && req.protocol != "activitypub" {
        return Err(AppError::BadRequest(format!(
            "Invalid protocol '{}'. Must be 'atproto' or 'activitypub'",
            req.protocol
        )));
    }

    // Validate identity_type
    if req.identity_type != "bytescape" && req.identity_type != "linked" {
        return Err(AppError::BadRequest(format!(
            "Invalid identity_type '{}'. Must be 'bytescape' or 'linked'",
            req.identity_type
        )));
    }

    // If identity_type is 'linked', linked_account_id is required
    if req.identity_type == "linked" && req.linked_account_id.is_none() {
        return Err(AppError::BadRequest(
            "linked_account_id is required when identity_type is 'linked'".into(),
        ));
    }

    // If identity_type is 'bytescape', linked_account_id must be None
    // (the DB CHECK constraint enforces this too, but we validate early for a better error message)
    if req.identity_type == "bytescape" && req.linked_account_id.is_some() {
        return Err(AppError::BadRequest(
            "linked_account_id must be null when identity_type is 'bytescape'".into(),
        ));
    }

    // If switching to a linked account, validate it belongs to the user and matches the protocol
    if let Some(linked_account_id) = req.linked_account_id {
        let account = crate::db::accounts::LinkedAccountRow::find_by_id(&state.db, linked_account_id)
            .await
            .map_err(AppError::Database)?;

        let account = match account {
            Some(a) if a.user_id == user_id => a,
            Some(_) => {
                return Err(AppError::BadRequest(
                    "linked_account_id does not belong to the authenticated user".into(),
                ));
            }
            None => {
                return Err(AppError::BadRequest(
                    "linked_account_id not found".into(),
                ));
            }
        };

        // Validate provider matches protocol
        let expected_protocol = match account.provider.as_str() {
            "bluesky" => "atproto",
            "mastodon" => "activitypub",
            _ => {
                return Err(AppError::BadRequest(format!(
                    "Unsupported provider '{}' for posting identity",
                    account.provider
                )));
            }
        };

        if expected_protocol != req.protocol {
            return Err(AppError::BadRequest(format!(
                "Provider '{}' maps to protocol '{}', not '{}'",
                account.provider, expected_protocol, req.protocol
            )));
        }

        // Token freshness check
        match account.provider.as_str() {
            "bluesky" => {
                validate_bluesky_token(&state, &account).await?;
            }
            "mastodon" => {
                validate_mastodon_token(&account).await?;
            }
            _ => {}
        }
    }

    // Upsert the posting identity
    let identity = crate::db::posting_identities::PostingIdentityRow::upsert(
        &state.db,
        user_id,
        &req.protocol,
        &req.identity_type,
        req.linked_account_id,
    )
    .await
    .map_err(AppError::Database)?;

    Ok(Json(serde_json::json!({
        "ok": true,
        "posting_identity": {
            "protocol": identity.protocol,
            "identity_type": identity.identity_type,
            "linked_account_id": identity.linked_account_id.map(|id| id.to_string()),
        }
    })))
}

/// Validate a Bluesky linked account token. If expired, attempt refresh.
async fn validate_bluesky_token(
    state: &AppState,
    account: &crate::db::accounts::LinkedAccountRow,
) -> Result<(), AppError> {
    let now = chrono::Utc::now();

    // Check if token is expired
    let is_expired = match account.token_expires_at {
        Some(expires_at) => expires_at <= now,
        None => false, // No expiry set — assume valid
    };

    if !is_expired {
        return Ok(()); // Token still valid
    }

    // Token expired — attempt refresh
    let refresh_token = account.refresh_token.as_ref().ok_or_else(|| {
        AppError::BadRequest("re-link required: no refresh token available".into())
    })?;

    if refresh_token.is_empty() {
        return Err(AppError::BadRequest(
            "re-link required: refresh token is empty".into(),
        ));
    }

    let http = reqwest::Client::new();
    match oauth::bluesky::refresh_session(&http, &state.db, account).await {
        Ok(_) => Ok(()),
        Err(e) => {
            tracing::warn!(
                "Bluesky token refresh failed for account {}: {}",
                account.id,
                e
            );
            Err(AppError::BadRequest(format!(
                "re-link required: token refresh failed: {}",
                e
            )))
        }
    }
}

/// Validate a Mastodon linked account token by calling verify_credentials.
async fn validate_mastodon_token(
    account: &crate::db::accounts::LinkedAccountRow,
) -> Result<(), AppError> {
    let instance = account
        .metadata
        .get("instance")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    if instance.is_empty() {
        return Err(AppError::BadRequest(
            "re-link required: no instance URL in linked account metadata".into(),
        ));
    }

    let client = oauth::mastodon::MastodonApiClient::new(&account.access_token, instance);

    match client.verify_credentials().await {
        Ok(_) => Ok(()),
        Err(e) => {
            tracing::warn!(
                "Mastodon token verification failed for account {}: {}",
                account.id,
                e
            );
            Err(AppError::BadRequest(
                "re-link required: Mastodon token verification failed".into(),
            ))
        }
    }
}

//! Auth API handlers — Bluesky OAuth, session management, account info.

use axum::extract::{Query, State};
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::AppState;

// ── Bluesky OAuth ───────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct AuthorizeParams {
    pub redirect_after: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AuthorizeResponse {
    pub authorization_url: String,
    pub state: String,
}

/// GET /api/auth/bluesky/authorize
///
/// Starts the Bluesky OAuth flow. Returns the authorization URL and state param.
pub async fn bluesky_authorize(
    State(_state): State<AppState>,
    Query(_params): Query<AuthorizeParams>,
) -> AppResult<Json<AuthorizeResponse>> {
    // Generate PKCE + state, store session, return redirect URL
    let state_param = uuid::Uuid::new_v4().to_string();
    let auth_url = format!(
        "{}?state={}",
        _state.config.bluesky_authorize_url, state_param
    );

    Ok(Json(AuthorizeResponse {
        authorization_url: auth_url,
        state: state_param,
    }))
}

#[derive(Debug, Deserialize)]
pub struct CallbackParams {
    pub code: Option<String>,
    pub state: Option<String>,
}

/// GET /api/auth/bluesky/callback
///
/// Handles the OAuth callback from Bluesky. Exchanges the code for tokens.
pub async fn bluesky_callback(
    State(_state): State<AppState>,
    Query(_params): Query<CallbackParams>,
) -> AppResult<Json<serde_json::Value>> {
    // TODO: full OAuth callback implementation (code exchange, DPoP, user creation)
    Err(AppError::Internal("OAuth callback not yet implemented".into()))
}

// ── Session management ─────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

#[derive(Debug, Serialize)]
pub struct AuthResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub user: AuthUser,
}

#[derive(Debug, Serialize)]
pub struct AuthUser {
    pub id: String,
    pub username: String,
    pub did: Option<String>,
    pub user_type: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
}

/// POST /api/auth/refresh
///
/// Refresh an expired session using a refresh token.
pub async fn refresh_session(
    State(_state): State<AppState>,
    Json(_req): Json<RefreshRequest>,
) -> AppResult<Json<AuthResponse>> {
    // TODO: validate refresh token, rotate token pair
    Err(AppError::Auth("Session refresh not yet implemented".into()))
}

/// GET /api/auth/me
///
/// Returns the current authenticated user.
pub async fn get_current_user(
    State(_state): State<AppState>,
) -> AppResult<Json<AuthUser>> {
    // TODO: extract user from JWT bearer token
    Err(AppError::Auth("Not authenticated".into()))
}

/// GET /oauth/client-metadata.json
///
/// Returns the OAuth client metadata (required for AT Protocol OAuth).
pub async fn client_metadata(
    State(state): State<AppState>,
) -> Json<serde_json::Value> {
    let domain = &state.config.domain;
    Json(serde_json::json!({
        "client_id": format!("https://{domain}/oauth/client-metadata.json"),
        "client_name": "Bytescape",
        "redirect_uris": [state.config.bluesky_redirect_uri],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "scope": state.config.bluesky_scope,
        "token_endpoint_auth_method": "none",
        "application_type": "web",
        "dpop_bound_access_tokens": true,
    }))
}

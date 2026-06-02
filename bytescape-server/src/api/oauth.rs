//! OAuth routes for Bluesky and Mastodon account linking.
//!
//! Flow:
//!   1. Frontend GET /api/auth/{provider}/authorize → returns { url: "..." }
//!   2. Frontend redirects user to that URL
//!   3. User authorizes on external platform
//!   4. External platform redirects to {provider}/callback
//!   5. Server exchanges code for tokens, stores in linked_accounts
//!   6. Server redirects frontend to /oauth/success?provider={p}
//!
//! For unauthenticated contexts (signup), the server also provides
//! a separate /api/auth/bluesky/signup flow.

use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Redirect},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{oauth, AppState, auth, error::AppError};

pub fn routes() -> Router<AppState> {
    Router::new()
        // Bluesky
        .route("/api/auth/bluesky/authorize", get(bluesky_authorize))
        .route("/api/auth/bluesky/callback", get(bluesky_callback))
        .route("/api/oauth/bluesky/check", get(bluesky_check))
        // Mastodon
        .route("/api/auth/mastodon/app", get(mastodon_app))
        .route("/api/auth/mastodon/authorize", get(mastodon_authorize))
        .route("/api/auth/mastodon/callback", get(mastodon_callback))
        .route("/api/oauth/mastodon/check", get(mastodon_check))
        // Fediverse (unified OAuth start)
        .route("/api/auth/fediverse/authorize", post(fediverse_authorize))
        // OAuth client metadata (required by AT Protocol)
        .route("/oauth/client-metadata.json", get(client_metadata))
}

// ---------------------------------------------------------------------------
// Auth header helpers
// ---------------------------------------------------------------------------
fn extract_user_id(headers: &axum::http::HeaderMap, secret: &str) -> Result<Uuid, AppError> {
    let auth = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Missing or invalid Authorization header".into()))?;

    let claims = auth::validate_token(auth, secret)?;
    Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("Invalid user ID in token".into()))
}

fn extract_user_id_optional(headers: &axum::http::HeaderMap, secret: &str) -> Option<Uuid> {
    let auth = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))?;
    let claims = auth::validate_token(auth, secret).ok()?;
    Uuid::parse_str(&claims.sub).ok()
}

fn get_or_temp_user_id(headers: &axum::http::HeaderMap, secret: &str) -> Uuid {
    extract_user_id_optional(headers, secret).unwrap_or_else(Uuid::new_v4)
}

// ---------------------------------------------------------------------------
// Bluesky OAuth
// ---------------------------------------------------------------------------
#[derive(Serialize)]
struct AuthorizeResponse {
    url: String,
}

/// Forward the user to Bluesky's OAuth authorization page.
/// Bluesky requires PAR (Pushed Authorization Request) + DPoP.
async fn bluesky_authorize(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<AuthorizeResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let (state_token, dpop_sk, code_verifier) = oauth::bluesky::register_pending(user_id);

    let code_challenge = {
        use sha2::{Digest, Sha256};
        let hash = Sha256::digest(code_verifier.as_bytes());
        crate::oauth::base64_url_encode(&hash)
    };

    // Step 1: Send PAR request to get a request_uri
    let http = reqwest::Client::new();
    let request_uri = oauth::bluesky::send_par_request(
        &http,
        &state.config.bluesky_client_id,
        &state.config.bluesky_redirect_uri,
        &state_token,
        &code_challenge,
        &dpop_sk,
    )
    .await
    .map_err(|e| AppError::Internal(format!("Bluesky PAR failed: {}", e)))?;

    // Step 2: Build authorize URL with the PAR-obtained request_uri
    let url = oauth::bluesky::authorize_url_par(
        &state.config.bluesky_client_id,
        &request_uri,
    );

    tracing::info!(user_id = %user_id, "Bluesky OAuth authorize initiated via PAR");
    Ok(Json(AuthorizeResponse { url }))
}

#[derive(Deserialize)]
struct BlueskyCallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

/// Handle the OAuth callback from Bluesky.
async fn bluesky_callback(
    State(state): State<AppState>,
    Query(query): Query<BlueskyCallbackQuery>,
) -> Result<impl IntoResponse, AppError> {
    // Check for OAuth error
    if let Some(err) = query.error {
        tracing::error!("Bluesky OAuth error: {} — {}", err, query.error_description.as_deref().unwrap_or(""));
        return Ok(Redirect::to(&format!("/oauth/error?error={}", err)));
    }

    let code = query.code.ok_or_else(|| AppError::BadRequest("Missing authorization code".into()))?;
    let state_token = query.state.ok_or_else(|| AppError::BadRequest("Missing state parameter".into()))?;

    // Consume pending auth
    let pending = oauth::bluesky::consume_pending(&state_token)
        .ok_or_else(|| AppError::BadRequest("Invalid or expired OAuth state".into()))?;

    // Reconstruct DPoP signing key
    let dpop_sk = ed25519_dalek::SigningKey::from_bytes(
        &pending.dpop_private_key[..32].try_into().map_err(|_| AppError::Internal("Invalid DPoP key".into()))?,
    );

    let http = reqwest::Client::new();
    let token_url = format!("{}/oauth/token", oauth::bluesky::BSKY_AUTH);

    // Exchange code for token
    let token = oauth::bluesky::exchange_code(
        &http,
        &token_url,
        &code,
        &pending.code_verifier,
        &state.config.bluesky_redirect_uri,
        &state.config.bluesky_client_id,
        &dpop_sk,
    )
    .await
    .map_err(|e| AppError::Internal(format!("Bluesky token exchange failed: {}", e)))?;

    let did = token.sub.as_deref().unwrap_or("unknown");

    // Store as linked account
    crate::db::accounts::LinkedAccountRow::create(
        &state.db,
        pending.user_id,
        "bluesky",
        did,
        did, // external_username is DID for now; we can update later
        &token.access_token,
        token.refresh_token.as_deref(),
        token.expires_in.map(|exp| chrono::Utc::now() + chrono::Duration::seconds(exp)),
        Some(&hex::encode(&pending.dpop_private_key)),
        &serde_json::json!({}),
    )
    .await
    .map_err(|e| AppError::Database(e))?;

    tracing::info!(user_id = %pending.user_id, did = %did, "Bluesky account linked");

    // Redirect frontend to success page
    let frontend_url = state.config.frontend_url.clone();
    Ok(Redirect::to(&format!("{}/?provider=bluesky&success=true", frontend_url)))
}

/// Check if a Bluesky account is linked (called by frontend after OAuth redirect).
async fn bluesky_check(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "bluesky")
        .await
        .map_err(|e| AppError::Database(e))?;

    Ok(Json(serde_json::json!({
        "linked": !accounts.is_empty(),
        "accounts": accounts.iter().map(|a| serde_json::json!({
            "id": a.id,
            "external_username": a.external_username,
            "provider": a.provider,
            "created_at": a.created_at,
        })).collect::<Vec<_>>(),
    })))
}

// ---------------------------------------------------------------------------
// Mastodon OAuth
// ---------------------------------------------------------------------------

/// Register a Mastodon app on the given instance. Returns client_id + authorize URL.
#[derive(Deserialize)]
struct MastodonAppQuery {
    instance: String,
}

async fn mastodon_app(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(query): Query<MastodonAppQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let http = reqwest::Client::new();

    let app = oauth::mastodon::register_app(
        &http,
        &query.instance,
        &state.config.mastodon_redirect_uri,
        "read write follow",
    )
    .await
    .map_err(|e| AppError::Internal(e))?;

    let state_token = oauth::mastodon::register_pending(
        user_id,
        &query.instance,
        &app.client_id,
        &app.client_secret,
    );

    let url = oauth::mastodon::authorize_url(
        &query.instance,
        &app.client_id,
        &state.config.mastodon_redirect_uri,
        &state_token,
        "read write follow",
    );

    Ok(Json(serde_json::json!({
        "url": url,
        "state": state_token,
        "client_id": app.client_id,
    })))
}

/// The authorize endpoint is a simpler version: just register and return URL.
#[derive(Deserialize)]
struct MastodonAuthorizeQuery {
    instance: String,
}

async fn mastodon_authorize(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(query): Query<MastodonAuthorizeQuery>,
) -> Result<Json<AuthorizeResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let http = reqwest::Client::new();

    let app = oauth::mastodon::register_app(
        &http,
        &query.instance,
        &state.config.mastodon_redirect_uri,
        "read write follow",
    )
    .await
    .map_err(|e| AppError::Internal(e))?;

    let state_token = oauth::mastodon::register_pending(
        user_id,
        &query.instance,
        &app.client_id,
        &app.client_secret,
    );

    let url = oauth::mastodon::authorize_url(
        &query.instance,
        &app.client_id,
        &state.config.mastodon_redirect_uri,
        &state_token,
        "read",
    );

    tracing::info!(user_id = %user_id, instance = %query.instance, "Mastodon OAuth authorize");
    Ok(Json(AuthorizeResponse { url }))
}

#[derive(Deserialize)]
struct MastodonCallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

async fn mastodon_callback(
    State(state): State<AppState>,
    Query(query): Query<MastodonCallbackQuery>,
) -> Result<impl IntoResponse, AppError> {
    eprintln!("[mastodon_callback] Query params: code={:?}, state={:?}, error={:?}", query.code, query.state, query.error);
    if let Some(err) = query.error {
        tracing::error!("Mastodon OAuth error: {}", err);
        let frontend_url = state.config.frontend_url.clone();
        return Ok(Redirect::to(&format!("{}/?provider=mastodon&success=false&error={}", frontend_url, err)));
    }

    let code = query.code.ok_or_else(|| AppError::BadRequest("Missing authorization code".into()))?;
    let state_token = query.state.ok_or_else(|| AppError::BadRequest("Missing state parameter".into()))?;

    eprintln!("[mastodon_callback] Consuming pending auth for state: {}", &state_token[..state_token.len().min(8)]);
    let pending = oauth::mastodon::consume_pending(&state_token)
        .ok_or_else(|| AppError::BadRequest("Invalid or expired OAuth state".into()))?;

    eprintln!("[mastodon_callback] Pending auth found: instance={}, user_id={}", pending.instance, pending.user_id);
    let http = reqwest::Client::new();

    let token = oauth::mastodon::exchange_code(
        &http,
        &pending.instance,
        &code,
        &pending.client_id,
        &pending.client_secret,
        &state.config.mastodon_redirect_uri,
    )
    .await
    .map_err(|e| AppError::Internal(format!("Mastodon token exchange failed: {}", e)))?;

    // Get user info
    let client = oauth::mastodon::MastodonApiClient::new(&token.access_token, &pending.instance);
    let user_info = client.verify_credentials().await.map_err(|e| AppError::Internal(e))?;
    let acct = user_info["acct"].as_str().unwrap_or("unknown");
    let external_id = user_info["id"].as_str().unwrap_or("unknown");
    let followers = user_info["followers_count"].as_u64().unwrap_or(0);
    let following = user_info["following_count"].as_u64().unwrap_or(0);
    let posts = user_info["statuses_count"].as_u64().unwrap_or(0);

    crate::db::accounts::LinkedAccountRow::create(
        &state.db,
        pending.user_id,
        "mastodon",
        external_id,
        &format!("@{}@{}", acct, pending.instance),
        &token.access_token,
        None,
        None,
        None,
        &serde_json::json!({
            "instance": pending.instance,
            "followers": followers,
            "following": following,
            "posts_count": posts,
        }),
    )
    .await
    .map_err(|e| AppError::Database(e))?;

    // Populate follow subscriptions from newly linked Mastodon account
    let client = oauth::mastodon::MastodonApiClient::new(&token.access_token, &pending.instance);
    match client.get_follows(external_id, 0).await {
        Ok(follows) => {
            let mut count = 0usize;
            for (fid, fhandle, fdisplay, _favatar) in &follows {
                let label = if fdisplay.is_empty() { fhandle } else { fdisplay };
                let _ = crate::db::subscriptions::SubscriptionRow::create(
                    &state.db, pending.user_id,
                    "mastodon", fid, label, "👤", "follows",
                ).await;
                count += 1;
            }
            tracing::info!("OAuth callback: populated {} mastodon follows", count);
        }
        Err(e) => { tracing::warn!("OAuth callback: failed fetch mastodon follows: {}", e); }
    }

    // Import followed hashtags
    match client.get_followed_hashtags().await {
        Ok(tags) => {
            for tag in &tags {
                let _ = crate::db::subscriptions::SubscriptionRow::create(
                    &state.db, pending.user_id,
                    "hashtag",
                    &format!("mastodon:{}", tag),
                    &format!("#{}", tag),
                    "#",
                    "hashtags",
                ).await;
            }
            tracing::info!("OAuth callback: imported {} mastodon hashtags", tags.len());
        }
        Err(e) => { tracing::warn!("OAuth callback: failed fetch mastodon hashtags: {}", e); }
    }

    tracing::info!(user_id = %pending.user_id, acct = %acct, instance = %pending.instance, "Mastodon account linked");

    let frontend_url = state.config.frontend_url.clone();
    let redirect_url = format!("{}/?provider=mastodon&success=true", frontend_url);
    eprintln!("[mastodon_callback] Redirecting to: {}", redirect_url);
    Ok(Redirect::to(&redirect_url))
}

/// Check if a Mastodon account is linked.
async fn mastodon_check(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "mastodon")
        .await
        .map_err(|e| AppError::Database(e))?;

    Ok(Json(serde_json::json!({
        "linked": !accounts.is_empty(),
        "accounts": accounts.iter().map(|a| serde_json::json!({
            "id": a.id,
            "external_username": a.external_username,
            "provider": a.provider,
            "created_at": a.created_at,
        })).collect::<Vec<_>>(),
    })))
}

// ---------------------------------------------------------------------------
// AT Protocol OAuth client metadata (served at /oauth/client-metadata.json)
// ---------------------------------------------------------------------------
async fn client_metadata(
    State(state): State<AppState>,
) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "client_id": state.config.bluesky_client_id,
        "client_name": "Bytescape",
        "client_uri": "https://bytescape.social",
        "logo_uri": "https://bytescape.social/logo.png",
        "tos_uri": "https://bytescape.social/tos",
        "policy_uri": "https://bytescape.social/privacy",
        "redirect_uris": [state.config.bluesky_redirect_uri],
        "scope": "atproto transition:generic:basic",
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
        "application_type": "web",
        "dpop_bound_access_tokens": true,
    }))
}

// ---------------------------------------------------------------------------
// Fediverse unified OAuth start
// ---------------------------------------------------------------------------
#[derive(Deserialize)]
struct FediverseAuthorizeReq {
    instance: String,
}

#[derive(Serialize)]
struct FediverseAuthorizeResponse {
    auth_url: Option<String>,
    platform: String,
    requires_credentials: bool,
}

async fn fediverse_authorize(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(req): Json<FediverseAuthorizeReq>,
) -> Result<Json<FediverseAuthorizeResponse>, AppError> {
    let user_id = get_or_temp_user_id(&headers, &state.config.jwt_secret);
    let http = reqwest::Client::new();

    let platform = oauth::nodeinfo::detect_platform(&http, &req.instance).await
        .map_err(|e| AppError::BadRequest(e))?;

    eprintln!("[fediverse_authorize] Detected platform: {:?} for instance: {}", platform, req.instance);

    match platform {
        oauth::nodeinfo::FediversePlatform::Mastodon |
        oauth::nodeinfo::FediversePlatform::Pixelfed => {
            eprintln!("[fediverse_authorize] Detected Mastodon/Pixelfed for instance: {}", req.instance);
            match oauth::mastodon::start_oauth_flow(
                &http, &req.instance, user_id, &state.config.mastodon_redirect_uri,
            ).await {
                Ok((auth_url, _state)) => {
                    eprintln!("[fediverse_authorize] OAuth URL generated: {}", &auth_url[..auth_url.len().min(80)]);
                    Ok(Json(FediverseAuthorizeResponse {
                        auth_url: Some(auth_url),
                        platform: "mastodon".into(),
                        requires_credentials: false,
                    }))
                }
                Err(e) => {
                    eprintln!("[fediverse_authorize] OAuth setup failed: {}", e);
                    if e.contains("App registration failed") || e.contains("403") || e.contains("404") {
                        Err(AppError::BadRequest(format!(
                            "This instance ({}) does not allow third-party app registration. \
                             Try a different instance, or use Mastodon's built-in OAuth if available.",
                            req.instance
                        )))
                    } else {
                        Err(AppError::BadRequest(format!("OAuth setup failed: {}", e)))
                    }
                }
            }
        }
        oauth::nodeinfo::FediversePlatform::Lemmy => {
            Ok(Json(FediverseAuthorizeResponse {
                auth_url: None,
                platform: "lemmy".into(),
                requires_credentials: true,
            }))
        }
        oauth::nodeinfo::FediversePlatform::PieFed => {
            Err(AppError::BadRequest(format!(
                "PieFed does not support third-party app registration. \
                 Please use a Mastodon or Lemmy instance instead."
            )))
        }
        _ => Err(AppError::BadRequest(format!("Unsupported platform: {:?}. Please try a different instance.", platform))),
    }
}

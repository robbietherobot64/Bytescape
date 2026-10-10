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
    response::Redirect,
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
        // OAuth-only signup (no auth required)
        .route("/api/auth/oauth-signup/bluesky", post(oauth_signup_bluesky))
        .route("/api/auth/oauth-signup/mastodon", post(oauth_signup_mastodon))
        .route("/api/auth/oauth-complete", post(oauth_complete))
        // OAuth token status check
        .route("/api/auth/oauth-status", get(oauth_status))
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

pub fn extract_user_id_optional(headers: &axum::http::HeaderMap, secret: &str) -> Option<Uuid> {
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

fn normalize_instance_url(input: &str) -> String {
    let trimmed = input.trim().trim_end_matches('/');
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{}", trimmed)
    }
}

fn instance_domain(normalized: &str) -> &str {
    normalized.strip_prefix("https://")
        .or_else(|| normalized.strip_prefix("http://"))
        .unwrap_or(normalized)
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
    let user_id = get_or_temp_user_id(&headers, &state.config.jwt_secret);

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
) -> Result<Redirect, AppError> {
    if let Some(err) = query.error {
        tracing::error!("Bluesky OAuth error: {} — {}", err, query.error_description.as_deref().unwrap_or(""));
        let err_msg = format!("BLUESKY_AUTH_ERROR: Bluesky returned: {}", err);
        let msg = urlencoding::encode(&err_msg);
        let redirect_url = format!("{}/?oauth_error={}", state.config.frontend_url, msg);
        return Ok(Redirect::to(&redirect_url));
    }

    let code = query.code.ok_or_else(|| AppError::BadRequest("Missing authorization code".into()))?;
    let state_token = query.state.ok_or_else(|| AppError::BadRequest("Missing state parameter".into()))?;

    let pending = match oauth::bluesky::consume_pending(&state_token) {
        Some(p) => p,
        None => {
            // State already consumed — likely a duplicate callback (browser prefetch, etc.)
            let redirect_url = format!("{}/?oauth_signup=true&provider=bluesky&success=true", state.config.frontend_url);
            return Ok(Redirect::to(&redirect_url));
        }
    };

    let dpop_sk = ed25519_dalek::SigningKey::from_bytes(
        &pending.dpop_private_key[..32].try_into().map_err(|_| AppError::Internal("Invalid DPoP key".into()))?,
    );

    let http = reqwest::Client::new();
    let token_url = format!("{}/oauth/token", oauth::bluesky::BSKY_AUTH);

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
    .map_err(|e| AppError::OAuth(format!("BLUESKY_TOKEN_EXPIRED: Token exchange failed: {}", e)))?;

    let did = token.sub.as_deref().unwrap_or("unknown");
    eprintln!("[bluesky_callback] token exchange OK — DID: {}, dpop_key_len: {}, access_token_len: {}",
        did, pending.dpop_private_key.len(), token.access_token.len());

    // Resolve the user's actual PDS endpoint from their DID document.
    // OAuth tokens are PDS-specific — they only work on the user's PDS, NOT on bsky.social.
    let pds_url = match oauth::bluesky::resolve_pds_endpoint(&http, did).await {
        Ok(url) => {
            eprintln!("[bluesky_callback] resolved PDS endpoint for {}: {}", did, url);
            url
        }
        Err(e) => {
            eprintln!("[bluesky_callback] WARN: could not resolve PDS for {}: {} — falling back to bsky.social", did, e);
            "https://bsky.social".to_string()
        }
    };

    let existing_user = crate::db::users::UserRow::find_by_id(&state.db, pending.user_id).await?;

    // Use the resolved PDS URL (not bsky.social) for authenticated API calls
    let bsky = oauth::bluesky::BlueskyApiClient::new(
        &token.access_token,
        &pending.dpop_private_key,
        &pds_url,
    ).map_err(|e| AppError::Internal(format!("Bluesky client creation failed: {}", e)))?;

    let handle = match bsky.resolve_handle_from_did(did).await {
        Ok(h) => {
            eprintln!("[bluesky_callback] resolved handle: {} → {}", did, h);
            h
        }
        Err(e) => {
            eprintln!("[bluesky_callback] FAILED to resolve handle for DID {}: {}", did, e);
            did.to_string()
        }
    };

    // Check if a user with this Bluesky DID already exists (returning user)
    let existing_user_by_did: Option<uuid::Uuid> = sqlx::query_as::<_, (uuid::Uuid,)>(
        "SELECT user_id FROM linked_accounts WHERE provider = 'bluesky' AND external_id = $1"
    )
    .bind(did)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten()
    .map(|(id,)| id);

    if let Some(user_id) = existing_user_by_did {
        // Returning user — update their Bluesky tokens and issue JWT directly
        crate::db::accounts::LinkedAccountRow::create(
            &state.db,
            user_id,
            "bluesky",
            did,
            &handle,
            &token.access_token,
            token.refresh_token.as_deref(),
            token.expires_in.map(|exp| chrono::Utc::now() + chrono::Duration::seconds(exp)),
            Some(&hex::encode(&pending.dpop_private_key)),
            &serde_json::json!({
                "pds_url": pds_url,
                "client_id": state.config.bluesky_client_id,
                "did": did,
            }),
        )
        .await
        .map_err(AppError::Database)?;

        // Fetch and update Bluesky profile data (avatar, banner, bio, display_name)
        match bsky.get_profile_dpop(did).await {
            Ok(bsky_profile) => {
                let display_name = if bsky_profile.display_name.is_empty() { handle.clone() } else { bsky_profile.display_name };
                let _ = sqlx::query(
                    "UPDATE users SET display_name = $1, bio = $2, avatar_url = $3, header_url = $4 WHERE id = $5"
                )
                .bind(&display_name)
                .bind(&bsky_profile.description)
                .bind(&bsky_profile.avatar_url)
                .bind(&bsky_profile.banner_url)
                .bind(user_id)
                .execute(&state.db)
                .await;
                eprintln!("[bluesky_callback] Updated Bluesky profile for returning user {}", user_id);
            }
            Err(e) => {
                eprintln!("[bluesky_callback] WARN: Failed to fetch Bluesky profile for returning user {}: {}", user_id, e);
            }
        }

        // Clean up old Bluesky imports before importing fresh follows
        let _ = sqlx::query("DELETE FROM follows WHERE follower_id = $1 AND follow_type = 'bluesky_import'")
            .bind(user_id)
            .execute(&state.db)
            .await;

        // Import follows from Bluesky (same as first-time link)
        eprintln!("[bluesky_callback] importing follows for returning user {} DID {} handle {}", user_id, did, handle);
        match bsky.import_follows(&state.db, user_id, did).await {
            Ok(count) => {
                eprintln!("[bluesky_callback] SUCCESS: imported {} Bluesky follows for returning user {}", count, user_id);
                tracing::info!(user_id = %user_id, count, "Bluesky follows imported on re-login");
            }
            Err(e) => {
                eprintln!("[bluesky_callback] FAILED to import Bluesky follows for returning user {}: {}", user_id, e);
                tracing::warn!(user_id = %user_id, error = %e, "Failed to import Bluesky follows on re-login");
            }
        }

        let user = crate::db::users::UserRow::find_by_id(&state.db, user_id).await?
            .ok_or_else(|| AppError::Internal("User from linked account not found".into()))?;
        let manager = auth::RefreshTokenManager { db: state.db.clone() };
        let access_token = auth::create_token(user.id, &user.username, &state.config.jwt_secret)?;
        let (refresh_token, _family) = manager.create(user.id).await?;

        let encoded_access = urlencoding::encode(&access_token);
        let encoded_refresh = urlencoding::encode(&refresh_token);

        tracing::info!(user_id = %user.id, did = %did, handle = %handle, "Bluesky OAuth returning user logged in");

        Ok(Redirect::to(&format!(
            "{}/?oauth_complete=true&access_token={}&refresh_token={}&username={}",
            state.config.frontend_url, encoded_access, encoded_refresh, urlencoding::encode(&user.username)
        )))
    } else if let Some(_user) = crate::db::users::UserRow::find_by_id(&state.db, pending.user_id).await? {
        crate::db::accounts::LinkedAccountRow::create(
            &state.db,
            pending.user_id,
            "bluesky",
            did,
            &handle,
            &token.access_token,
            token.refresh_token.as_deref(),
            token.expires_in.map(|exp| chrono::Utc::now() + chrono::Duration::seconds(exp)),
            Some(&hex::encode(&pending.dpop_private_key)),
            &serde_json::json!({
                "pds_url": pds_url,
                "client_id": state.config.bluesky_client_id,
                "did": did,
            }),
        )
        .await
        .map_err(AppError::Database)?;

        // Clean up old Bluesky imports before importing fresh follows
        let _ = sqlx::query("DELETE FROM follows WHERE follower_id = $1 AND follow_type = 'bluesky_import'")
            .bind(pending.user_id)
            .execute(&state.db)
            .await;

        // Import follows from Bluesky
        eprintln!("[bluesky_callback] importing follows for user {} DID {} handle {}", pending.user_id, did, handle);
        match bsky.import_follows(&state.db, pending.user_id, did).await {
            Ok(count) => {
                eprintln!("[bluesky_callback] SUCCESS: imported {} Bluesky follows for user {}", count, pending.user_id);
                tracing::info!(user_id = %pending.user_id, count, "Bluesky follows imported");
            }
            Err(e) => {
                eprintln!("[bluesky_callback] FAILED to import Bluesky follows for user {}: {}", pending.user_id, e);
                tracing::warn!(user_id = %pending.user_id, error = %e, "Failed to import Bluesky follows");
            }
        }

        tracing::info!(user_id = %pending.user_id, did = %did, handle = %handle, "Bluesky account linked");
        Ok(Redirect::to(&format!("{}/?provider=bluesky&success=true", state.config.frontend_url)))
    } else {
        // New user — auto-complete signup with handle-derived username
        // Bluesky OAuth is the sole auth method, no username picker needed
        let base_username = handle
            .split('.')
            .next()
            .unwrap_or("user")
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
            .collect::<String>();

        // Ensure username uniqueness
        let mut username = base_username.clone();
        let mut suffix = 1;
        while crate::db::users::UserRow::find_by_username(&state.db, &username).await?.is_some() {
            username = format!("{}{}", base_username, suffix);
            suffix += 1;
        }

        // Generate a random signing key (OAuth-only account, no password login)
        let random_key = uuid::Uuid::new_v4().to_string();
        let public_key_hex = hex::encode(random_key.as_bytes());

        let (user, _linked) = auth::oauth_signup::consume_temp_token(
            &state.db,
            &auth::oauth_signup::create_temp_token(
                &state.config.jwt_secret,
                "bluesky",
                did,
                &token.access_token,
                token.refresh_token.clone(),
                None,
                serde_json::json!({"did": did, "display_name": handle, "handle": handle, "pds_url": pds_url}),
            )?,
            &username,
            &public_key_hex,
            &state.config.jwt_secret,
        ).await?;

        // Fetch and import Bluesky profile data (avatar, banner, bio, display_name, stats)
        match bsky.get_profile_dpop(did).await {
            Ok(bsky_profile) => {
                let display_name = if bsky_profile.display_name.is_empty() { handle.clone() } else { bsky_profile.display_name };
                let _ = sqlx::query(
                    "UPDATE users SET display_name = $1, bio = $2, avatar_url = $3, header_url = $4 WHERE id = $5"
                )
                .bind(&display_name)
                .bind(&bsky_profile.description)
                .bind(&bsky_profile.avatar_url)
                .bind(&bsky_profile.banner_url)
                .bind(user.id)
                .execute(&state.db)
                .await;
                eprintln!("[bluesky_callback] Imported Bluesky profile for new user {}: display_name={}", user.id, display_name);
            }
            Err(e) => {
                eprintln!("[bluesky_callback] WARN: Failed to fetch Bluesky profile for new user {}: {}", user.id, e);
            }
        }

        // Issue Bytescape JWT tokens directly
        let manager = auth::RefreshTokenManager { db: state.db.clone() };
        let access_token = auth::create_token(user.id, &user.username, &state.config.jwt_secret)?;
        let (refresh_token, _family) = manager.create(user.id).await?;

        let encoded_access = urlencoding::encode(&access_token);
        let encoded_refresh = urlencoding::encode(&refresh_token);
        let encoded_username = urlencoding::encode(&user.username);

        tracing::info!(user_id = %user.id, did = %did, handle = %handle, username = %user.username, "Bluesky OAuth signup completed (auto-username)");

        Ok(Redirect::to(&format!(
            "{}/?oauth_complete=true&access_token={}&refresh_token={}&username={}",
            state.config.frontend_url, encoded_access, encoded_refresh, encoded_username
        )))
    }
}

/// Check if a Bluesky account is linked (called by frontend after OAuth redirect).
async fn bluesky_check(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "bluesky")
        .await
        .map_err(AppError::Database)?;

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
    let user_id = get_or_temp_user_id(&headers, &state.config.jwt_secret);
    let instance = normalize_instance_url(&query.instance);
    let http = reqwest::Client::new();

    let app = oauth::mastodon::register_app(
        &http,
        &instance,
        &state.config.mastodon_redirect_uri,
        "read write follow",
    )
    .await
    .map_err(AppError::Internal)?;

    let state_token = oauth::mastodon::register_pending(
        user_id,
        &instance,
        &app.client_id,
        &app.client_secret,
    );

    let url = oauth::mastodon::authorize_url(
        &instance,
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
    let instance = normalize_instance_url(&query.instance);
    let parsed = url::Url::parse(&instance)
        .map_err(|_| AppError::OAuth("INVALID_INSTANCE_URL: The provided instance URL is not valid".into()))?;
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return Err(AppError::OAuth("INVALID_INSTANCE_URL: Instance URL must start with http:// or https://".into()));
    }

    let user_id = get_or_temp_user_id(&headers, &state.config.jwt_secret);
    let http = reqwest::Client::new();

    let app = oauth::mastodon::register_app(
        &http,
        &instance,
        &state.config.mastodon_redirect_uri,
        "read write follow",
    )
    .await
    .map_err(AppError::Internal)?;

    let state_token = oauth::mastodon::register_pending(
        user_id,
        &instance,
        &app.client_id,
        &app.client_secret,
    );

    let url = oauth::mastodon::authorize_url(
        &instance,
        &app.client_id,
        &state.config.mastodon_redirect_uri,
        &state_token,
        "read",
    );

    tracing::info!(user_id = %user_id, instance = %instance, "Mastodon OAuth authorize");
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
) -> Result<Redirect, AppError> {
    eprintln!("[mastodon_callback] Query params: code={:?}, state={:?}, error={:?}", query.code, query.state, query.error);
    if let Some(err) = query.error {
        tracing::error!("Mastodon OAuth error: {}", err);
        let err_msg = format!("MASTODON_AUTH_ERROR: {}", err);
        let msg = urlencoding::encode(&err_msg);
        let redirect_url = format!("{}/?oauth_error={}", state.config.frontend_url, msg);
        return Ok(Redirect::to(&redirect_url));
    }

    let code = query.code.ok_or_else(|| AppError::BadRequest("Missing authorization code".into()))?;
    let state_token = query.state.ok_or_else(|| AppError::BadRequest("Missing state parameter".into()))?;

    eprintln!("[mastodon_callback] Consuming pending auth for state: {}", &state_token[..state_token.len().min(8)]);
    let pending = match oauth::mastodon::consume_pending(&state_token) {
        Some(p) => p,
        None => {
            // State already consumed — likely a duplicate callback (browser prefetch, etc.)
            let redirect_url = format!("{}/?oauth_signup=true&provider=mastodon&success=true", state.config.frontend_url);
            return Ok(Redirect::to(&redirect_url));
        }
    };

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
    .map_err(|e| AppError::OAuth(format!("MASTODON_TOKEN_EXPIRED: Token exchange failed: {}", e)))?;

    let client = oauth::mastodon::MastodonApiClient::new(&token.access_token, &pending.instance);
    let user_info = client.verify_credentials().await.map_err(|e| AppError::OAuth(format!("MASTODON_VERIFY_FAILED: {}", e)))?;
    let acct = user_info["acct"].as_str().unwrap_or("unknown");
    let external_id = user_info["id"].as_str().unwrap_or("unknown");
    let followers = user_info["followers_count"].as_u64().unwrap_or(0);
    let following = user_info["following_count"].as_u64().unwrap_or(0);
    let posts = user_info["statuses_count"].as_u64().unwrap_or(0);

    let existing_user = crate::db::users::UserRow::find_by_id(&state.db, pending.user_id).await?;

    if let Some(_user) = existing_user {
        crate::db::accounts::LinkedAccountRow::create(
            &state.db,
            pending.user_id,
            "mastodon",
            external_id,
            &format!("@{}@{}", acct, instance_domain(&pending.instance)),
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
        .map_err(AppError::Database)?;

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
        Ok(Redirect::to(&format!("{}/?provider=mastodon&success=true", state.config.frontend_url)))
    } else {
        let temp_token = auth::oauth_signup::create_temp_token(
            &state.config.jwt_secret,
            "mastodon",
            external_id,
            &token.access_token,
            None,
            Some(pending.instance.clone()),
            serde_json::json!({
                "instance": pending.instance,
                "acct": acct,
                "display_name": format!("@{}@{}", acct, instance_domain(&pending.instance)),
                "followers": followers,
                "following": following,
                "posts_count": posts,
            }),
        )?;

        let encoded_token = urlencoding::encode(&temp_token);
        let encoded_id = urlencoding::encode(external_id);
        Ok(Redirect::to(&format!(
            "{}/?oauth_signup=true&provider=mastodon&temp_token={}&external_id={}",
            state.config.frontend_url, encoded_token, encoded_id
        )))
    }
}

/// Check if a Mastodon account is linked.
async fn mastodon_check(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "mastodon")
        .await
        .map_err(AppError::Database)?;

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
// OAuth-Only Signup (no auth required)
// ---------------------------------------------------------------------------

/// POST /api/auth/oauth-signup/bluesky — Start Bluesky OAuth flow for new signup.
async fn oauth_signup_bluesky(
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, AppError> {
    let http = reqwest::Client::new();
    let temp_user_id = uuid::Uuid::new_v4(); // Temporary — real user created at oauth-complete

    let (state_token, dpop_sk, code_verifier) = oauth::bluesky::register_pending(temp_user_id);

    let code_challenge = {
        use sha2::{Digest, Sha256};
        let hash = Sha256::digest(code_verifier.as_bytes());
        crate::oauth::base64_url_encode(&hash)
    };

    let request_uri = oauth::bluesky::send_par_request(
        &http,
        &state.config.bluesky_client_id,
        &state.config.bluesky_redirect_uri,
        &state_token,
        &code_challenge,
        &dpop_sk,
    )
    .await
    .map_err(|e| AppError::OAuth(format!("Bluesky PAR failed: {}", e)))?;

    let url = oauth::bluesky::authorize_url_par(
        &state.config.bluesky_client_id,
        &request_uri,
    );

    Ok(Json(serde_json::json!({
        "url": url,
        "state": state_token,
    })))
}

/// POST /api/auth/oauth-signup/mastodon — Start Mastodon OAuth flow for new signup.
#[derive(Deserialize)]
struct OauthSignupMastodonReq {
    instance: String,
}

async fn oauth_signup_mastodon(
    State(state): State<AppState>,
    Json(req): Json<OauthSignupMastodonReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let instance = normalize_instance_url(&req.instance);
    let parsed = url::Url::parse(&instance)
        .map_err(|_| AppError::OAuth("INVALID_INSTANCE_URL: The provided instance URL is not valid".into()))?;
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return Err(AppError::OAuth("INVALID_INSTANCE_URL: Instance URL must start with http:// or https://".into()));
    }

    let http = reqwest::Client::new();
    let temp_user_id = uuid::Uuid::new_v4();

    let app = oauth::mastodon::register_app(
        &http,
        &instance,
        &state.config.mastodon_redirect_uri,
        "read write follow",
    )
    .await
    .map_err(|e| AppError::OAuth(format!("Mastodon app registration failed: {}", e)))?;

    let state_token = oauth::mastodon::register_pending(
        temp_user_id,
        &instance,
        &app.client_id,
        &app.client_secret,
    );

    let url = oauth::mastodon::authorize_url(
        &instance,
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

/// POST /api/auth/oauth-complete — Complete OAuth signup with temp token and chosen username.
#[derive(Deserialize)]
struct OauthCompleteReq {
    temp_token: String,
    username: String,
    public_key: String,
}

async fn oauth_complete(
    State(state): State<AppState>,
    Json(req): Json<OauthCompleteReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    if req.public_key.len() != 64 {
        return Err(AppError::BadRequest("Public key must be 64 hex characters (32 bytes)".into()));
    }

    let (user, linked) = auth::oauth_signup::consume_temp_token(
        &state.db,
        &req.temp_token,
        &req.username,
        &req.public_key,
        &state.config.jwt_secret,
    )
    .await?;

    let manager = auth::RefreshTokenManager { db: state.db.clone() };
    let access_token = auth::create_token(user.id, &user.username, &state.config.jwt_secret)?;
    let (refresh_token, _family) = manager.create(user.id).await?;

    Ok(Json(serde_json::json!({
        "access_token": access_token,
        "refresh_token": refresh_token,
        "expires_in": 900,
        "token_type": "Bearer",
        "user_id": user.id.to_string(),
        "username": user.username,
        "actor_url": format!("https://{}/@{}", state.config.domain, user.username),
        "linked_provider": linked.provider,
        "linked_external_id": linked.external_id,
    })))
}

/// GET /api/auth/oauth-status — Check if a linked token is still valid.
async fn oauth_status(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await
        .map_err(AppError::Database)?;

    let mut results = Vec::new();
    for acct in &accounts {
        let valid = match acct.provider.as_str() {
            "bluesky" => {
                // Simple check: try a lightweight API call to see if token is valid
                let http = reqwest::Client::builder()
                    .timeout(std::time::Duration::from_secs(5))
                    .build()
                    .unwrap_or_else(|_| reqwest::Client::new());
                let pds_url = oauth::bluesky::get_pds_url(&acct.metadata);
                let resp = http
                    .get(format!("{}/xrpc/com.atproto.server.getSession", pds_url))
                    .bearer_auth(&acct.access_token)
                    .send()
                    .await;
                resp.is_ok_and(|r| r.status().is_success())
            }
            "mastodon" => {
                let instance = acct.metadata["instance"].as_str().unwrap_or("mastodon.social");
                let client = oauth::mastodon::MastodonApiClient::new(&acct.access_token, instance);
                client.verify_credentials().await.is_ok()
            }
            _ => true,
        };

        results.push(serde_json::json!({
            "provider": acct.provider,
            "external_id": acct.external_id,
            "valid": valid,
        }));
    }

    Ok(Json(serde_json::json!({ "accounts": results })))
}

// ---------------------------------------------------------------------------
// AT Protocol OAuth client metadata (served at /oauth/client-metadata.json)
// ---------------------------------------------------------------------------
async fn client_metadata(
    State(state): State<AppState>,
) -> Json<serde_json::Value> {
    // Same-origin guarantee: client_uri/logo/tos/policy must share the
    // client_id origin or Bluesky's PAR rejects the client. Derive them from
    // the config's client_id so they track whatever origin it is served from.
    let base = state
        .config
        .bluesky_client_id
        .rsplit_once("/oauth/client-metadata.json")
        .map(|(b, _)| b.to_string())
        .unwrap_or_else(|| format!("https://{}", state.config.domain));
    Json(serde_json::json!({
        "client_id": state.config.bluesky_client_id,
        "client_name": "Bytescape",
        "client_uri": base,
        "logo_uri": format!("{}/logo.png", base),
        "tos_uri": format!("{}/tos", base),
        "policy_uri": format!("{}/privacy", base),
        "redirect_uris": [state.config.bluesky_redirect_uri],
        "scope": oauth::bluesky::BSKY_OAUTH_SCOPES,
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
        "application_type": "native",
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
    let instance = normalize_instance_url(&req.instance);
    let http = reqwest::Client::new();

    let platform = oauth::nodeinfo::detect_platform(&http, &instance).await
        .map_err(AppError::BadRequest)?;

    eprintln!("[fediverse_authorize] Detected platform: {:?} for instance: {}", platform, instance);

    match platform {
        oauth::nodeinfo::FediversePlatform::Mastodon |
        oauth::nodeinfo::FediversePlatform::Pixelfed => {
            eprintln!("[fediverse_authorize] Detected Mastodon/Pixelfed for instance: {}", instance);
            match oauth::mastodon::start_oauth_flow(
                &http, &instance, user_id, &state.config.mastodon_redirect_uri,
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
                            instance
                        )))
                    } else {
                        Err(AppError::BadRequest(format!("OAuth setup failed: {}", e)))
                    }
                }
            }
        }
        oauth::nodeinfo::FediversePlatform::Lemmy => {
            // Lemmy OAuth removed — Sprint 1 (Lemmy deletion)
            Err(AppError::BadRequest("Lemmy is not supported. Please use a Mastodon instance instead.".to_string()))
        }
        oauth::nodeinfo::FediversePlatform::PieFed => {
            Err(AppError::BadRequest("PieFed does not support third-party app registration. \
                 Please use a Mastodon or Lemmy instance instead.".to_string()))
        }
        _ => Err(AppError::BadRequest(format!("Unsupported platform: {:?}. Please try a different instance.", platform))),
    }
}

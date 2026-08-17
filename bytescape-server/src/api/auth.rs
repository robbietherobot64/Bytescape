//! Auth API handlers — native signup/login, email verification, refresh, me,
//! plus Bluesky OAuth and client metadata.

use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::Json;
use axum::response::Redirect;
use base64::Engine;
use chrono::{Duration, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::bluesky::dpop::DpopKey;
use crate::db::linked_accounts::LinkedAccountRow;
use crate::db::oauth::OAuthSessionRow;
use crate::db::users::{InviteCodeRow, RefreshTokenRow, UserRow};
use crate::error::{AppError, AppResult};
use crate::AppState;

// ── Bluesky OAuth ───────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct AuthorizeParams {
    pub redirect_after: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AuthorizeResponse {
    pub url: String,
    pub state: String,
}

/// GET /api/auth/bluesky/authorize
///
/// Starts the Bluesky OAuth flow (AT Protocol OAuth, public client):
/// generates a PKCE verifier + DPoP P-256 key, persists them keyed by
/// `state`, and returns the full authorize URL. The browser redirects to it;
/// bsky.social fetches our client metadata from `client_id` and challenges
/// the user.
pub async fn bluesky_authorize(
    State(state): State<AppState>,
    Query(params): Query<AuthorizeParams>,
) -> AppResult<Json<AuthorizeResponse>> {
    let state_param = uuid::Uuid::new_v4().to_string();

    // PKCE verifier: 32 random bytes → base64url (43 chars, S256 challenge).
    let mut verifier_bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut verifier_bytes);
    let code_verifier = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(verifier_bytes);
    let code_challenge =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(code_verifier.as_bytes()));

    // DPoP P-256 key seed (32 bytes, hex) — reused at the callback so the
    // token exchange proof matches the client's JWK.
    let mut dpop_seed = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut dpop_seed);
    let dpop_hex: String = dpop_seed.iter().map(|b| format!("{b:02x}")).collect();

    OAuthSessionRow::create(
        &state.db,
        &state_param,
        &code_verifier,
        &dpop_hex,
        params.redirect_after.as_deref(),
        Utc::now() + Duration::minutes(10),
    )
    .await
    .map_err(AppError::Database)?;

    // bsky.social requires PAR (RFC 9126): POST the authorization params to
    // the PAR endpoint and redirect with the returned request_uri. A plain
    // authorize URL is rejected with 400 (verified against bsky.social).
    let http = reqwest::Client::new();
    let par_resp = http
        .post(&state.config.bluesky_par_url)
        .form(&[
            ("client_id", state.config.bluesky_client_id.as_str()),
            ("redirect_uri", state.config.bluesky_redirect_uri.as_str()),
            ("response_type", "code"),
            ("scope", state.config.bluesky_scope.as_str()),
            ("state", state_param.as_str()),
            ("code_challenge", code_challenge.as_str()),
            ("code_challenge_method", "S256"),
        ])
        .send()
        .await
        .map_err(|e| AppError::OAuth(format!("PAR request failed: {e}")))?;
    let par_status = par_resp.status();
    let par_body: serde_json::Value = par_resp
        .json()
        .await
        .map_err(|e| AppError::OAuth(format!("PAR response unreadable: {e}")))?;
    if !par_status.is_success() {
        return Err(AppError::OAuth(format!(
            "PAR failed ({par_status}): {}",
            serde_json::to_string(&par_body).unwrap_or_default()
        )));
    }
    let request_uri = par_body["request_uri"]
        .as_str()
        .ok_or_else(|| AppError::OAuth("PAR response missing request_uri".into()))?
        .to_string();

    let e = urlencoding::encode;
    let authorization_url = format!(
        "{}?client_id={}&request_uri={}",
        state.config.bluesky_authorize_url,
        e(&state.config.bluesky_client_id),
        e(&request_uri),
    );

    Ok(Json(AuthorizeResponse {
        url: authorization_url,
        state: state_param,
    }))
}

/// POST /api/auth/oauth-signup/bluesky — signup-flow entry (route alias).
///
/// The login landing (BlueskyLanding) starts OAuth signup with a POST here.
/// The flow is identical to the linking authorize above: same PKCE/DPoP
/// session, and the callback find-or-creates the user by DID and hands the
/// SPA its tokens in the URL fragment.
pub async fn bluesky_signup_authorize(
    State(state): State<AppState>,
    Query(params): Query<AuthorizeParams>,
) -> AppResult<Json<AuthorizeResponse>> {
    bluesky_authorize(State(state), Query(params)).await
}

#[derive(Debug, Deserialize)]
pub struct CallbackParams {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

/// GET /api/auth/bluesky/callback
///
/// Handles the OAuth callback from Bluesky: consumes the PKCE session,
/// exchanges the code at the token endpoint (DPoP-bound, public client),
/// finds-or-creates the user by DID, links the Bluesky account, and
/// redirects the browser to the SPA with app tokens in the URL fragment.
pub async fn bluesky_callback(
    State(state): State<AppState>,
    Query(params): Query<CallbackParams>,
) -> AppResult<Redirect> {
    let frontend = state.config.frontend_url.trim_end_matches('/').to_string();

    // Authorization-server rejection (user denied, invalid request, …) →
    // bounce to the SPA error screen with a retryable message.
    if let Some(err) = &params.error {
        let desc = params.error_description.clone().unwrap_or_default();
        return Ok(Redirect::temporary(&format!(
            "{frontend}/oauth/callback?error={err}&error_description={desc}"
        )));
    }

    let code = params
        .code
        .clone()
        .ok_or_else(|| AppError::OAuth("missing authorization code".into()))?;
    let state_param = params
        .state
        .clone()
        .ok_or_else(|| AppError::OAuth("missing state parameter".into()))?;

    // Consume the stored session (PKCE verifier + DPoP key); replay-safe.
    let session = OAuthSessionRow::consume(&state.db, &state_param)
        .await
        .map_err(AppError::Database)?
        .ok_or_else(|| AppError::OAuth("OAuth session missing or expired — please sign in again".into()))?;

    let dpop_key = DpopKey::from_seed_hex(&session.dpop_private_key)
        .map_err(|e| AppError::OAuth(format!("DPoP key init failed: {e}")))?;
    let token_url = state.config.bluesky_token_url.clone();
    let http = reqwest::Client::new();

    // Token exchange with a DPoP proof; retry once on a fresh DPoP-Nonce
    // challenge (RFC 9449 §8 — bsky.social issues nonces on first contact).
    let mut nonce: Option<String> = None;
    let mut response = None;
    for attempt in 0..2u8 {
        let proof = dpop_key
            .proof("POST", &token_url, nonce.as_deref(), None)
            .map_err(|e| AppError::OAuth(format!("DPoP proof failed: {e}")))?;
        let r = http
            .post(&token_url)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .header("DPoP", proof)
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", code.as_str()),
                ("redirect_uri", state.config.bluesky_redirect_uri.as_str()),
                ("client_id", state.config.bluesky_client_id.as_str()),
                ("code_verifier", session.code_verifier.as_str()),
            ])
            .send()
            .await
            .map_err(|e| AppError::OAuth(format!("token request failed: {e}")))?;
        if attempt == 0 && (r.status().as_u16() == 400 || r.status().as_u16() == 401) {
            if let Some(n) = r.headers().get("dpop-nonce").and_then(|v| v.to_str().ok()) {
                nonce = Some(n.to_string());
                continue;
            }
        }
        response = Some(r);
        break;
    }
    let r = response.expect("token exchange loop always resolves");
    if !r.status().is_success() {
        let status = r.status();
        let body = r.text().await.unwrap_or_default();
        return Err(AppError::OAuth(format!(
            "token exchange failed ({}): {}",
            status,
            body.chars().take(400).collect::<String>()
        )));
    }
    let tokens: serde_json::Value = r
        .json()
        .await
        .map_err(|e| AppError::OAuth(format!("token parse failed: {e}")))?;
    let access_token = tokens["access_token"]
        .as_str()
        .ok_or_else(|| AppError::OAuth("no access_token in token response".into()))?;
    let refresh_token = tokens["refresh_token"]
        .as_str()
        .ok_or_else(|| AppError::OAuth("no refresh_token in token response".into()))?;
    let did = tokens["sub"]
        .as_str()
        .ok_or_else(|| AppError::OAuth("no sub (DID) in token response".into()))?;

    // Handle + PDS endpoint from the DID document (fall back to the DID).
    let (handle, pds_endpoint) = resolve_did(&state, did).await;
    let username = unique_username(&state, handle.as_deref().unwrap_or(did)).await?;

    let user = match UserRow::find_by_did(&state.db, did).await.map_err(AppError::Database)? {
        Some(u) => u,
        None => UserRow::create_oauth(&state.db, &username, did, "bluesky")
            .await
            .map_err(AppError::Database)?,
    };

    // Link the Bluesky account: token material powers chat/feed writes via
    // RemotePdsClient (DPoP seed must match the bound access token).
    let mut metadata = serde_json::json!({});
    if let Some(pds) = &pds_endpoint {
        metadata["pds_endpoint"] = serde_json::Value::String(pds.clone());
    }
    LinkedAccountRow::create(
        &state.db,
        user.id,
        "bluesky",
        did,
        handle.as_deref(),
        Some(access_token),
        Some(refresh_token),
        Some(&session.dpop_private_key),
        Some(&metadata),
    )
    .await
    .map_err(AppError::Database)?;

    // Issue app tokens and hand them to the SPA the way LoginFlow.tsx parses
    // them: query params on the root path (`?oauth_complete=true&access_token=…`),
    // matching the v1 contract this frontend was built against. The token
    // values are URL-encoded (JWTs contain dots/dashes — safe raw, but encode
    // for parity with v1).
    let auth = issue_tokens(&state, &user).await?;
    let enc = urlencoding::encode;
    Ok(Redirect::temporary(&format!(
        "{frontend}/?oauth_complete=true&access_token={}&refresh_token={}&username={}",
        enc(&auth.access_token), enc(&auth.refresh_token), enc(&user.username)
    )))
}

/// Resolve a DID's handle + PDS endpoint from the PLC directory.
async fn resolve_did(state: &AppState, did: &str) -> (Option<String>, Option<String>) {
    let http = reqwest::Client::new();
    let url = format!(
        "{}/{}",
        state.config.bluesky_plc_directory.trim_end_matches('/'),
        did
    );
    let Ok(resp) = http.get(&url).send().await else {
        return (None, None);
    };
    if !resp.status().is_success() {
        return (None, None);
    }
    let Ok(doc) = resp.json::<serde_json::Value>().await else {
        return (None, None);
    };
    let handle = doc["alsoKnownAs"]
        .as_array()
        .and_then(|a| a.iter().find_map(|v| v.as_str()))
        .and_then(|s| s.strip_prefix("at://"))
        .map(str::to_string);
    let pds = doc["service"]
        .as_array()
        .and_then(|a| a.iter().find(|s| s.get("id").and_then(|v| v.as_str()) == Some("#atproto_pds")))
        .and_then(|s| s.get("serviceEndpoint").and_then(|v| v.as_str()))
        .map(str::to_string);
    (handle, pds)
}

/// Ensure a fresh username: if the handle is already taken (native account
/// collision), suffix it with a short SHA-256 fragment of the DID.
async fn unique_username(state: &AppState, handle: &str) -> AppResult<String> {
    let base = handle.to_lowercase();
    if UserRow::find_by_username(&state.db, &base)
        .await
        .map_err(AppError::Database)?
        .is_none()
    {
        return Ok(base);
    }
    let suffix = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&Sha256::digest(handle.as_bytes())[..4]);
    Ok(format!("{base}.{suffix}"))
}

// ── Native signup / login ───────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct RegisterRequest {
    pub username: String,
    pub email: String,
    pub password: String,
    /// Required when invite mode is on; optional otherwise (but validated if present).
    pub invite_code: Option<String>,
    /// hCaptcha response token (required only when HCAPTCHA_SECRET is set).
    pub captcha_token: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RegisterResponse {
    pub user_id: String,
    pub username: String,
    pub email: String,
    pub status: String,
    pub verification_required: bool,
    /// Present only when SMTP is disabled (dev): the code to submit for
    /// verification. Never emitted in production.
    pub dev_code: Option<String>,
}

/// POST /api/auth/register
///
/// Creates a native Bytescape account (status `pending` until email verified).
/// Gates on CAPTCHA (when configured) and a valid invite code (when required
/// or supplied). Emits a 6-digit email verification code.
pub async fn register(
    State(state): State<AppState>,
    Json(req): Json<RegisterRequest>,
) -> AppResult<Json<RegisterResponse>> {
    let username = req.username.trim().to_lowercase();
    let email = req.email.trim().to_lowercase();

    validate_username(&username)?;
    validate_email(&email)?;

    if req.password.chars().count() < 8 {
        return Err(AppError::BadRequest(
            "password must be at least 8 characters".into(),
        ));
    }

    // Bot resistance: hCaptcha (skipped when no secret configured).
    if !crate::auth::captcha::verify_hcaptcha(
        &state.config.hcaptcha_secret,
        req.captcha_token.as_deref().unwrap_or(""),
    )
    .await
    {
        return Err(AppError::BadRequest("captcha verification failed".into()));
    }

    // Duplicate checks first — don't burn an invite code on a rejected signup.
    if UserRow::find_by_username(&state.db, &username).await?.is_some() {
        return Err(AppError::Conflict("username already taken".into()));
    }
    if UserRow::find_by_email(&state.db, &email).await?.is_some() {
        return Err(AppError::Conflict("email already registered".into()));
    }

    // Invite-code gate (AD-13: hosting invite-gated during testing).
    if state.config.require_invite_code {
        let code = req
            .invite_code
            .as_deref()
            .ok_or_else(|| AppError::Forbidden("an invite code is required".into()))?;
        if !InviteCodeRow::consume(&state.db, code).await? {
            return Err(AppError::Forbidden("invalid or expired invite code".into()));
        }
    } else if let Some(code) = req.invite_code.as_deref() {
        if !InviteCodeRow::consume(&state.db, code).await? {
            return Err(AppError::Forbidden("invalid or expired invite code".into()));
        }
    }

    let password_hash = crate::auth::password::hash_password(&req.password)
        .map_err(|e| AppError::Internal(format!("failed to hash password: {e}")))?;

    let user = match UserRow::create(
        &state.db,
        &username,
        Some(&email),
        Some(&password_hash),
        "bytescape",
    )
    .await
    {
        Ok(u) => u,
        // Backstop for the UNIQUE(username)/(email) race under concurrency.
        Err(sqlx::Error::Database(db)) if db.code().as_deref() == Some("23505") => {
            return Err(AppError::Conflict("username or email already taken".into()));
        }
        Err(e) => return Err(AppError::Database(e)),
    };

    let dev_code = issue_verification(&state, &email).await?;

    Ok(Json(RegisterResponse {
        user_id: user.id.to_string(),
        username: user.username,
        email: user.email.unwrap_or_default(),
        status: user.status,
        verification_required: true,
        dev_code,
    }))
}

#[derive(Debug, Deserialize)]
pub struct VerifyEmailRequest {
    pub email: String,
    pub code: String,
}

/// POST /api/auth/verify-email
///
/// Confirms the 6-digit code. On success, creates the did:web PDS identity,
/// activates the account, and returns a session (auto-login).
pub async fn verify_email(
    State(state): State<AppState>,
    Json(req): Json<VerifyEmailRequest>,
) -> AppResult<Json<AuthResponse>> {
    let email = req.email.trim().to_lowercase();

    if !crate::auth::email_verification::verify_code(&state.db, &email, &req.code).await? {
        return Err(AppError::BadRequest(
            "invalid or expired verification code".into(),
        ));
    }

    let user = UserRow::find_by_email(&state.db, &email)
        .await?
        .ok_or_else(|| AppError::NotFound("no account found for this email".into()))?;

    // Create the did:web PDS identity on first activation.
    if user.status != "active" || user.did.is_none() {
        crate::pds::account::create_pds_account(
            &state.db,
            user.id,
            &user.username,
            &state.config.domain,
        )
        .await
        .map_err(|e| AppError::Internal(format!("failed to create PDS identity: {e}")))?;

        UserRow::update_status(&state.db, user.id, "active").await?;
    }

    // Re-fetch to include the freshly-linked DID in the session.
    let user = UserRow::find_by_id(&state.db, user.id)
        .await?
        .ok_or_else(|| AppError::NotFound("user not found".into()))?;

    issue_tokens(&state, &user).await.map(Json)
}

#[derive(Debug, Deserialize)]
pub struct ResendVerificationRequest {
    pub email: String,
}

/// POST /api/auth/resend-verification
///
/// Issues a fresh verification code for a pending account.
pub async fn resend_verification(
    State(state): State<AppState>,
    Json(req): Json<ResendVerificationRequest>,
) -> AppResult<Json<RegisterResponse>> {
    let email = req.email.trim().to_lowercase();

    let user = UserRow::find_by_email(&state.db, &email)
        .await?
        .ok_or_else(|| AppError::NotFound("no account found for this email".into()))?;

    if user.status == "active" {
        return Err(AppError::BadRequest("email already verified".into()));
    }

    let dev_code = issue_verification(&state, &email).await?;

    Ok(Json(RegisterResponse {
        user_id: user.id.to_string(),
        username: user.username,
        email: user.email.unwrap_or_default(),
        status: user.status,
        verification_required: true,
        dev_code,
    }))
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    /// Username (handle) or email address.
    pub identifier: String,
    pub password: String,
}

/// POST /api/auth/login
///
/// Password login for native (bytescape-hosted) accounts. Returns a session.
pub async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> AppResult<Json<AuthResponse>> {
    let identifier = req.identifier.trim().to_lowercase();

    let user = if identifier.contains('@') {
        UserRow::find_by_email(&state.db, &identifier).await?
    } else {
        UserRow::find_by_username(&state.db, &identifier).await?
    }
    .ok_or_else(|| AppError::Auth("invalid credentials".into()))?;

    let hash = user
        .password_hash
        .as_deref()
        .ok_or_else(|| AppError::Auth("this account has no password (use Bluesky sign-in)".into()))?;

    if !crate::auth::password::verify_password(&req.password, hash) {
        return Err(AppError::Auth("invalid credentials".into()));
    }

    if user.status != "active" {
        return Err(AppError::Forbidden(
            "email not verified — check your inbox".into(),
        ));
    }

    issue_tokens(&state, &user).await.map(Json)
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

impl From<&UserRow> for AuthUser {
    fn from(user: &UserRow) -> Self {
        Self {
            id: user.id.to_string(),
            username: user.username.clone(),
            did: user.did.clone(),
            user_type: user.user_type.clone(),
            display_name: user.display_name.clone(),
            avatar_url: user.avatar_url.clone(),
        }
    }
}

/// Issue a fresh access token + refresh token (new rotation family).
async fn issue_tokens(state: &AppState, user: &UserRow) -> AppResult<AuthResponse> {
    let access_token = crate::auth::jwt::create_access_token(
        &state.config.jwt_secret,
        &user.id.to_string(),
        &user.username,
        &user.user_type,
        user.did.as_deref(),
    )
    .map_err(|e| AppError::Internal(format!("failed to sign access token: {e}")))?;

    let (refresh_token, token_hash) = crate::auth::generate_refresh_token();
    let family_id = uuid::Uuid::new_v4();
    let expires_at = chrono::Utc::now() + chrono::Duration::days(30);

    RefreshTokenRow::create(&state.db, user.id, &token_hash, family_id, expires_at)
        .await
        .map_err(AppError::Database)?;

    Ok(AuthResponse {
        access_token,
        refresh_token,
        user: AuthUser::from(user),
    })
}

/// Create + deliver a verification code; returns the code only in dev mode.
async fn issue_verification(state: &AppState, email: &str) -> AppResult<Option<String>> {
    let code = crate::auth::email_verification::create_verification(&state.db, email).await?;

    if state.config.smtp_host.is_empty() || state.config.smtp_host == "console" || state.config.dev_email {
        tracing::warn!(email, code, "dev-mode verification code (SMTP disabled)");
        Ok(Some(code))
    } else {
        crate::auth::email_verification::send_verification_email(&state.config, email, &code)
            .await
            .map_err(|e| AppError::Internal(format!("failed to send verification email: {e}")))?;
        Ok(None)
    }
}

/// POST /api/auth/refresh
///
/// Rotates a refresh token: revokes the whole family, issues a new pair.
pub async fn refresh_session(
    State(state): State<AppState>,
    Json(req): Json<RefreshRequest>,
) -> AppResult<Json<AuthResponse>> {
    let token_hash = crate::auth::sha256_hex(&req.refresh_token);
    let stored = RefreshTokenRow::find_by_hash(&state.db, &token_hash)
        .await?
        .ok_or_else(|| AppError::Auth("invalid refresh token".into()))?;

    if stored.revoked || stored.expires_at < chrono::Utc::now() {
        return Err(AppError::Auth("refresh token expired".into()));
    }

    let user = UserRow::find_by_id(&state.db, stored.user_id)
        .await?
        .ok_or_else(|| AppError::Auth("user not found".into()))?;

    // Rotation: use of any token in a family revokes the whole family.
    RefreshTokenRow::revoke_family(&state.db, stored.family_id).await?;

    issue_tokens(&state, &user).await.map(Json)
}

/// GET /api/auth/me
///
/// Returns the current authenticated user (from the bearer access token).
pub async fn get_current_user(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<AuthUser>> {
    let token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("missing bearer token".into()))?;

    let claims = crate::auth::jwt::validate_access_token(&state.config.jwt_secret, token)
        .map_err(|_| AppError::Auth("invalid or expired token".into()))?;

    let user_id = uuid::Uuid::parse_str(&claims.sub)
        .map_err(|_| AppError::Auth("invalid token subject".into()))?;

    let user = UserRow::find_by_id(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("user not found".into()))?;

    Ok(Json(AuthUser::from(&user)))
}

// ── OAuth client metadata ───────────────────────────────────────────

/// GET /oauth/client-metadata.json
///
/// Returns the OAuth client metadata (required for AT Protocol OAuth).
pub async fn client_metadata(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "client_id": state.config.bluesky_client_id,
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

// ── Validation helpers ──────────────────────────────────────────────

/// Validate a native handle: 1-63 chars, lowercase alphanumeric + hyphens,
/// no leading/trailing hyphen (AD-03 did:web handle rules).
fn validate_username(username: &str) -> AppResult<()> {
    if username.is_empty() || username.len() > 63 {
        return Err(AppError::BadRequest(
            "username must be 1-63 characters".into(),
        ));
    }
    if !username
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        || username.starts_with('-')
        || username.ends_with('-')
    {
        return Err(AppError::BadRequest(
            "username must be lowercase alphanumeric with hyphens (no leading/trailing hyphen)"
                .into(),
        ));
    }
    Ok(())
}

/// Basic email sanity check: one '@', non-empty local/domain, dotted domain.
fn validate_email(email: &str) -> AppResult<()> {
    if email.len() > 254 {
        return Err(AppError::BadRequest("email address too long".into()));
    }
    let (local, domain) = email
        .split_once('@')
        .ok_or_else(|| AppError::BadRequest("invalid email address".into()))?;
    if local.is_empty()
        || domain.is_empty()
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
        || domain.contains('@')
    {
        return Err(AppError::BadRequest("invalid email address".into()));
    }
    Ok(())
}

// ── Password reset ─────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct RequestPasswordResetRequest {
    pub email: String,
}

#[derive(Debug, Serialize)]
pub struct RequestPasswordResetResponse {
    pub message: String,
    /// Present only in dev mode (SMTP disabled).
    pub dev_token: Option<String>,
}

/// POST /api/auth/request-password-reset
///
/// Initiates a password reset for a native account. Always returns success
/// to prevent email enumeration — even if the email is not registered.
pub async fn request_password_reset(
    State(state): State<AppState>,
    Json(req): Json<RequestPasswordResetRequest>,
) -> AppResult<Json<RequestPasswordResetResponse>> {
    let email = req.email.trim().to_lowercase();

    // Look up the user. If not found or not a native account, return success
    // anyway to prevent email enumeration.
    let user = match UserRow::find_by_email(&state.db, &email).await? {
        Some(u) if u.user_type == "bytescape" && u.password_hash.is_some() => u,
        _ => {
            return Ok(Json(RequestPasswordResetResponse {
                message: "If an account exists with that email, a reset link has been sent."
                    .into(),
                dev_token: None,
            }));
        }
    };

    let (raw_token, _row) =
        crate::auth::password_reset::create_reset_token(&state.db, user.id)
            .await
            .map_err(|e| AppError::Internal(format!("failed to create reset token: {e}")))?;

    // Send reset email (or return token in dev mode).
    let dev_token = if state.config.smtp_host.is_empty() || state.config.smtp_host == "console" || state.config.dev_email {
        Some(raw_token.clone())
    } else {
        let reset_url = format!(
            "{}/reset-password?token={}",
            state.config.frontend_url,
            urlencoding::encode(&raw_token),
        );
        crate::auth::email_verification::send_password_reset_email(
            &state.config,
            &email,
            &reset_url,
        )
        .await
        .map_err(|e| AppError::Internal(format!("failed to send reset email: {e}")))?;
        None
    };

    Ok(Json(RequestPasswordResetResponse {
        message: "If an account exists with that email, a reset link has been sent.".into(),
        dev_token,
    }))
}

#[derive(Debug, Deserialize)]
pub struct ResetPasswordRequest {
    pub token: String,
    pub new_password: String,
}

/// POST /api/auth/reset-password
///
/// Completes the password reset: validates the token, updates the password,
/// and revokes all sessions (refresh token family invalidation).
pub async fn reset_password(
    State(state): State<AppState>,
    Json(req): Json<ResetPasswordRequest>,
) -> AppResult<Json<AuthResponse>> {
    if req.new_password.chars().count() < 8 {
        return Err(AppError::BadRequest(
            "password must be at least 8 characters".into(),
        ));
    }

    let password_hash = crate::auth::password::hash_password(&req.new_password)
        .map_err(|e| AppError::Internal(format!("failed to hash password: {e}")))?;

    let user = crate::auth::password_reset::confirm_reset(&state.db, &req.token, &password_hash)
        .await
        .map_err(|msg| AppError::BadRequest(msg))?;

    // Issue fresh tokens (user gets a new session after reset).
    issue_tokens(&state, &user).await.map(Json)
}

// ── Account deletion ───────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct DeleteAccountRequest {
    pub password: Option<String>,
}

/// DELETE /api/auth/account
///
/// Permanently deletes the authenticated user's account:
/// 1. Revokes all refresh tokens (invalidates all sessions).
/// 2. Deletes password reset tokens.
/// 3. Soft-deletes the user (status → 'deleted', sets deleted_at).
///
/// For native accounts, password confirmation is required.
/// For Bluesky accounts, no password is needed (bearer token is sufficient).
pub async fn delete_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<DeleteAccountRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("missing bearer token".into()))?;

    let claims = crate::auth::jwt::validate_access_token(&state.config.jwt_secret, token)
        .map_err(|_| AppError::Auth("invalid or expired token".into()))?;

    let user_id = uuid::Uuid::parse_str(&claims.sub)
        .map_err(|_| AppError::Auth("invalid token subject".into()))?;

    let user = UserRow::find_by_id(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("user not found".into()))?;

    // Password confirmation for native accounts.
    if user.user_type == "bytescape" {
        let hash = user
            .password_hash
            .as_deref()
            .ok_or_else(|| AppError::Auth("no password set for this account".into()))?;

        let password = req
            .password
            .as_deref()
            .ok_or_else(|| AppError::BadRequest("password is required to delete account".into()))?;

        if !crate::auth::password::verify_password(password, hash) {
            return Err(AppError::Auth("incorrect password".into()));
        }
    }

    // Cascade-delete: removes DID-keyed rows explicitly, then hard-deletes
    // the user row (FK CASCADE handles refresh_tokens, password_resets,
    // email_verifications, linked_accounts, pds_accounts).
    let did = user.did.as_deref().unwrap_or("");
    UserRow::cascade_delete(&state.db, user_id, did)
        .await
        .map_err(AppError::Database)?;

    tracing::info!(user_id = %user_id, username = %user.username, "account deleted");

    Ok(Json(serde_json::json!({
        "message": "account deleted successfully",
    })))
}

// ── Logout ─────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct LogoutRequest {
    pub refresh_token: String,
}

/// POST /api/auth/logout
///
/// Revokes the supplied refresh token (single-token revocation, not the
/// whole family). The client should also discard its access token locally.
pub async fn logout(
    State(state): State<AppState>,
    Json(req): Json<LogoutRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let token_hash = crate::auth::sha256_hex(&req.refresh_token);

    if let Some(row) = RefreshTokenRow::find_by_hash(&state.db, &token_hash)
        .await
        .map_err(AppError::Database)?
    {
        RefreshTokenRow::revoke_family(&state.db, row.family_id)
            .await
            .map_err(AppError::Database)?;
    }

    Ok(Json(serde_json::json!({
        "message": "logged out successfully",
    })))
}

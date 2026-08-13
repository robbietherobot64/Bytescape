//! Auth API handlers — native signup/login, email verification, refresh, me,
//! plus Bluesky OAuth and client metadata.

use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::{Deserialize, Serialize};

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
    pub authorization_url: String,
    pub state: String,
}

/// GET /api/auth/bluesky/authorize
///
/// Starts the Bluesky OAuth flow. Returns the authorization URL and state param.
pub async fn bluesky_authorize(
    State(state): State<AppState>,
    Query(_params): Query<AuthorizeParams>,
) -> AppResult<Json<AuthorizeResponse>> {
    let state_param = uuid::Uuid::new_v4().to_string();
    let auth_url = format!("{}?state={}", state.config.bluesky_authorize_url, state_param);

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
    Err(AppError::OAuth("OAuth callback not yet implemented".into()))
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

    if state.config.smtp_host.is_empty() {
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

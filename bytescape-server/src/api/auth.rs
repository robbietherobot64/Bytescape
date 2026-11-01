//! REST API — Authentication routes.
//! POST /api/auth/signup      — Create account with email + password (pending state)
//! POST /api/auth/verify-email — Verify email with 6-digit code
//! POST /api/auth/login       — Authenticate and receive JWT + refresh token
//! POST /api/auth/google      — Sign in / sign up with Google OAuth
//! POST /api/auth/refresh     — Refresh access token using refresh token

use axum::{Json, Router, extract::State, routing::{post, get}};
use serde::{Deserialize, Serialize};
use crate::{AppState, auth, error::AppError};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/auth/signup", post(signup))
        .route("/api/auth/verify-email", post(verify_email))
        .route("/api/auth/login", post(login))
        .route("/api/auth/google", post(google_auth))
        .route("/api/auth/refresh", post(refresh))
        .route("/api/admin/invite-codes", get(list_invite_codes).post(create_invite_code))
        .route("/api/admin/logs", get(get_logs))
        .route("/admin/logs", get(log_viewer_page))
}

#[derive(Deserialize)]
pub struct SignupRequest {
    pub username: String,
    pub email: String,
    pub password: String,
    pub public_key: String,
    #[serde(default)]
    pub captcha_token: String,
    #[serde(default)]
    pub invite_code: String,
}

#[derive(Serialize)]
pub struct SignupResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: u64,
    pub token_type: &'static str,
    pub user_id: String,
    pub username: String,
    pub actor_url: String,
}

#[derive(Serialize)]
pub struct AuthTokenResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: u64,
    pub token_type: &'static str,
}

#[derive(Deserialize)]
pub struct VerifyEmailRequest {
    pub email: String,
    pub code: String,
}

#[derive(Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

/// Validate a hCaptcha token by POSTing to hcaptcha.com/siteverify.
async fn validate_captcha(secret: &str, token: &str) -> Result<(), AppError> {
    if secret.is_empty() {
        // CAPTCHA not configured — allow through (dev mode)
        return Ok(());
    }
    let client = reqwest::Client::new();
    let resp = client
        .post("https://hcaptcha.com/siteverify")
        .form(&[("secret", secret), ("response", token)])
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("CAPTCHA verification failed: {}", e)))?;

    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("Failed to parse CAPTCHA response: {}", e)))?;

    let success = body["success"].as_bool().unwrap_or(false);
    if !success {
        let err_codes = body["error-codes"].as_array().map(|a| {
            a.iter()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        });
        let detail = err_codes.unwrap_or_else(|| "invalid captcha".to_string());
        return Err(AppError::BadRequest(format!("CAPTCHA verification failed: {}", detail)));
    }

    Ok(())
}

#[axum::debug_handler]
async fn signup(
    State(state): State<AppState>,
    Json(req): Json<SignupRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    // Validate invite code (if required)
    if state.config.require_invite_code {
        if req.invite_code.is_empty() {
            return Err(AppError::BadRequest("Invite code required".into()));
        }
        if !crate::db::invite_codes::InviteCodeRow::is_valid(&state.db, &req.invite_code).await? {
            return Err(AppError::BadRequest("Invalid or expired invite code".into()));
        }
    }

    // Validate CAPTCHA (skip when invite codes are required — invite code is the bot gate)
    if !state.config.require_invite_code {
        if !req.captcha_token.is_empty() {
            validate_captcha(&state.config.hcaptcha_secret, &req.captcha_token).await?;
        } else if !state.config.hcaptcha_secret.is_empty() {
            return Err(AppError::BadRequest("CAPTCHA verification required".into()));
        }
    }

    if req.username.len() < 2 || req.username.len() > 32 {
        return Err(AppError::BadRequest("Username must be 2-32 characters".into()));
    }
    if !req.username.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
        return Err(AppError::BadRequest("Username may only contain letters, numbers, hyphens, underscores".into()));
    }
    if req.public_key.len() != 64 {
        return Err(AppError::BadRequest("Public key must be 64 hex characters (32 bytes)".into()));
    }

    // Check if username or email already taken
    if crate::db::users::UserRow::find_by_username(&state.db, &req.username).await?.is_some() {
        return Err(AppError::Conflict("Username already taken".into()));
    }
    if crate::db::users::UserRow::find_by_email(&state.db, &req.email).await?.is_some() {
        return Err(AppError::Conflict("Email already registered".into()));
    }

    let password_hash = auth::hash_password(&req.password)?;
    tracing::error!("[AUTH DEBUG] Signup hash for {}: prefix={:?}, email={:?}", req.username, &password_hash[..20.min(password_hash.len())], req.email);

    // When invite codes are required, skip email verification — invite code is the gate
    let skip_email_verify = state.config.require_invite_code;

    let user = if skip_email_verify {
        crate::db::users::UserRow::create_active(
            &state.db,
            &req.username,
            &req.email,
            &password_hash,
            &req.public_key,
        ).await?
    } else {
        crate::db::users::UserRow::create(
            &state.db,
            &req.username,
            &req.email,
            &password_hash,
            &req.public_key,
        ).await?
    };
    tracing::error!("[AUTH DEBUG] User created: id={}, stored_hash_prefix={:?}", user.id, &user.password_hash[..20.min(user.password_hash.len())]);

    // Consume invite code after successful user creation
    if state.config.require_invite_code && !req.invite_code.is_empty() {
        let _ = crate::db::invite_codes::InviteCodeRow::validate_and_consume(&state.db, &req.invite_code, user.id).await;
    }

    // Create PDS account (v2.0 — DID + secp256k1 signing key + repo)
    let handle = &req.username;
    match crate::pds::account::PdsAccount::create(&state.db, handle, &state.config.domain, Some(user.id)).await {
        Ok(account) => {
            tracing::info!("[AUTH] Created PDS account: did={} handle={}", account.did, account.handle);
        }
        Err(e) => {
            tracing::warn!("[AUTH] PDS account creation failed (user still created): {}", e);
        }
    }

    // When invite-only: return tokens immediately (no email verification)
    if skip_email_verify {
        let username = user.username.clone();
        let manager = auth::RefreshTokenManager { db: state.db.clone() };
        let access_token = auth::create_token(user.id, &username, &state.config.jwt_secret)?;
        let (refresh_token, _family) = manager.create(user.id).await?;

        return Ok(Json(serde_json::json!({
            "status": "active",
            "access_token": access_token,
            "refresh_token": refresh_token,
            "expires_in": 900,
            "token_type": "Bearer",
            "user_id": user.id.to_string(),
            "username": username,
        })));
    }

    // Otherwise: generate and send verification code
    let code = auth::email_verification::generate_code(&state.db, &req.email).await?;
    let email_sent = auth::email_verification::send_verification_email(
        &state.config.smtp_host,
        state.config.smtp_port,
        &state.config.smtp_username,
        &state.config.smtp_password,
        &state.config.smtp_from_address,
        &req.email,
        &code,
    )
    .await?;

    let mut response = serde_json::json!({
        "status": "pending",
        "message": "Check your email for the verification code"
    });
    if !email_sent {
        response["code"] = code.into();
        response["message"] = "SMTP not configured — your verification code is displayed below".into();
    }

    Ok(Json(response))
}

/// POST /api/auth/verify-email — Verify email with 6-digit code and activate user.
async fn verify_email(
    State(state): State<AppState>,
    Json(req): Json<VerifyEmailRequest>,
) -> Result<Json<SignupResponse>, AppError> {
    // Verify the code
    auth::email_verification::verify_code(&state.db, &req.email, &req.code).await?;

    // Find the pending user by email
    let user = crate::db::users::UserRow::find_by_email(&state.db, &req.email)
        .await?
        .ok_or_else(|| AppError::NotFound("User not found".into()))?;

    // Activate the user
    let activated = crate::db::users::UserRow::activate_user(&state.db, user.id)
        .await?
        .ok_or_else(|| AppError::BadRequest("User is not in pending state".into()))?;

    let username = activated.username.clone();
    let manager = auth::RefreshTokenManager { db: state.db.clone() };
    let access_token = auth::create_token(activated.id, &username, &state.config.jwt_secret)?;
    let (refresh_token, _family) = manager.create(activated.id).await?;

    Ok(Json(SignupResponse {
        access_token,
        refresh_token,
        expires_in: 900,
        token_type: "Bearer",
        user_id: activated.id.to_string(),
        username,
        actor_url: format!("https://{}/@{}", state.config.domain, activated.username),
    }))
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Serialize)]
pub struct LoginResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: u64,
    pub token_type: &'static str,
    pub user_id: String,
    pub username: String,
    pub actor_url: String,
}

async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, AppError> {
    tracing::error!("[AUTH DEBUG] Login attempt for email: {:?}", req.email);

    let user = match crate::db::users::UserRow::find_by_email(&state.db, &req.email).await {
        Ok(Some(u)) => {
            tracing::error!("[AUTH DEBUG] User found: id={}, hash_prefix={:?}", u.id, &u.password_hash[..20.min(u.password_hash.len())]);
            u
        }
        Ok(None) => {
            tracing::error!("[AUTH DEBUG] User not found for email: {:?}", req.email);
            return Err(AppError::Auth("Invalid email or password".into()));
        }
        Err(e) => {
            tracing::error!("[AUTH DEBUG] DB error looking up email: {:?}", e);
            return Err(AppError::Auth("Invalid email or password".into()));
        }
    };

    // Reject deleted accounts
    if user.deleted_at.is_some() || user.status == "deleted" {
        return Err(AppError::Auth("ACCOUNT_DELETED".into()));
    }

    // Reject pending accounts (email not verified)
    if user.status == "pending" {
        return Err(AppError::Auth("ACCOUNT_PENDING_VERIFICATION".into()));
    }

    let valid = auth::verify_password(&req.password, &user.password_hash)?;
    tracing::error!("[AUTH DEBUG] Password verify result: {}", valid);
    if !valid {
        return Err(AppError::Auth("Invalid email or password".into()));
    }

    let manager = auth::RefreshTokenManager { db: state.db.clone() };
    let access_token = auth::create_token(user.id, &user.username, &state.config.jwt_secret)?;
    let (refresh_token, _family) = manager.create(user.id).await?;

    Ok(Json(LoginResponse {
        access_token,
        refresh_token,
        expires_in: 900,
        token_type: "Bearer",
        user_id: user.id.to_string(),
        username: user.username.clone(),
        actor_url: format!("https://{}/@{}", state.config.domain, user.username),
    }))
}

#[derive(Deserialize)]
pub struct GoogleAuthRequest {
    /// Google ID token from the client-side Google Sign-In flow
    pub id_token: String,
    #[serde(default)]
    pub invite_code: String,
}

#[derive(Serialize)]
pub struct GoogleAuthResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: u64,
    pub token_type: &'static str,
    pub user_id: String,
    pub username: String,
    pub actor_url: String,
    pub is_new_user: bool,
}

/// POST /api/auth/google — Sign in or sign up with Google OAuth.
///
/// Verifies the Google ID token by calling Google's tokeninfo endpoint
/// (simpler than JWKS parsing — Google certs change and we'd need to
/// handle rotation). If the token is valid, logs in or creates account.
async fn google_auth(
    State(state): State<AppState>,
    Json(req): Json<GoogleAuthRequest>,
) -> Result<Json<GoogleAuthResponse>, AppError> {
    if state.config.google_client_id.is_empty() {
        return Err(AppError::Auth("Google sign-in is not configured on this server".into()));
    }

    // Verify the ID token with Google's tokeninfo endpoint
    let verify_url = format!(
        "https://oauth2.googleapis.com/tokeninfo?id_token={}",
        req.id_token
    );
    let resp = reqwest::get(&verify_url).await
        .map_err(|e| AppError::Internal(format!("Google token verification failed: {}", e)))?;

    if !resp.status().is_success() {
        return Err(AppError::Auth("Invalid Google token".into()));
    }

    let info: serde_json::Value = resp.json().await
        .map_err(|e| AppError::Internal(format!("Failed to parse Google response: {}", e)))?;

    // Verify the audience matches our client ID
    let aud = info.get("aud").and_then(|v| v.as_str()).unwrap_or("");
    if aud != state.config.google_client_id {
        return Err(AppError::Auth("Google token audience mismatch".into()));
    }

    let email = info.get("email")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Auth("Google token missing email".into()))?;

    let base_username = email.split('@').next()
        .unwrap_or("user").to_lowercase()
        .chars().filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-').collect::<String>();
    let username = if base_username.len() < 2 { "user".to_string() } else { base_username };

    let manager = auth::RefreshTokenManager { db: state.db.clone() };

    // Check if user already exists
    if let Some(user) = crate::db::users::UserRow::find_by_email(&state.db, email).await? {
        let access_token = auth::create_token(user.id, &user.username, &state.config.jwt_secret)?;
        let (refresh_token, _family) = manager.create(user.id).await?;
        return Ok(Json(GoogleAuthResponse {
            access_token, refresh_token, expires_in: 900, token_type: "Bearer",
            user_id: user.id.to_string(), username: user.username.clone(),
            actor_url: format!("https://{}/@{}", state.config.domain, user.username),
            is_new_user: false,
        }));
    }

    // New user — generate keypair server-side for now (client-side key gen is future)
    let mut key_bytes = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::rng(), &mut key_bytes);
    let signing_key = ed25519_dalek::SigningKey::from_bytes(&key_bytes);
    let public_key_hex = hex::encode(signing_key.verifying_key().to_bytes());
    let random_password = uuid::Uuid::new_v4().to_string();
    let password_hash = auth::hash_password(&random_password)?;

    if state.config.require_invite_code {
        if req.invite_code.is_empty() {
            return Err(AppError::BadRequest("Invite code required".into()));
        }
        if !crate::db::invite_codes::InviteCodeRow::is_valid(&state.db, &req.invite_code).await? {
            return Err(AppError::BadRequest("Invalid or expired invite code".into()));
        }
    }
    let user = crate::db::users::UserRow::create(&state.db, &username, email, &password_hash, &public_key_hex).await?;
    if state.config.require_invite_code && !req.invite_code.is_empty() {
        let _ = crate::db::invite_codes::InviteCodeRow::validate_and_consume(&state.db, &req.invite_code, user.id).await;
    }

    let access_token = auth::create_token(user.id, &user.username, &state.config.jwt_secret)?;
    let (refresh_token, _family) = manager.create(user.id).await?;
    Ok(Json(GoogleAuthResponse {
        access_token, refresh_token, expires_in: 900, token_type: "Bearer",
        user_id: user.id.to_string(), username: user.username.clone(),
        actor_url: format!("https://{}/@{}", state.config.domain, user.username),
        is_new_user: true,
    }))
}

/// POST /api/auth/refresh — Refresh an expired access token using a refresh token.
async fn refresh(
    State(state): State<AppState>,
    Json(req): Json<RefreshRequest>,
) -> Result<Json<AuthTokenResponse>, AppError> {
    let manager = auth::RefreshTokenManager { db: state.db.clone() };
    let record = manager.validate(&req.refresh_token).await?;
    let username = manager.get_username(record.user_id).await?;
    let new_access = auth::create_token(record.user_id, &username, &state.config.jwt_secret)?;
    let (new_refresh, _family) = manager.rotate(&req.refresh_token).await?;

    Ok(Json(AuthTokenResponse {
        access_token: new_access,
        refresh_token: new_refresh,
        expires_in: 900,
        token_type: "Bearer",
    }))
}

// ─── Admin: Invite Codes ─────────────────────────────────

#[derive(Deserialize)]
pub struct CreateInviteCodeRequest {
    #[serde(default = "default_max_uses")]
    pub max_uses: i32,
}

fn default_max_uses() -> i32 { 1 }

async fn create_invite_code(
    State(state): State<AppState>,
    axum::extract::Query(params): axum::extract::Query<CreateInviteCodeRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let code = crate::db::invite_codes::InviteCodeRow::create(&state.db, None, params.max_uses)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to create invite code: {e}")))?;
    Ok(Json(serde_json::json!({ "code": code, "max_uses": params.max_uses })))
}

async fn list_invite_codes(
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, AppError> {
    let codes = crate::db::invite_codes::InviteCodeRow::list(&state.db)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to list invite codes: {e}")))?;
    let result: Vec<serde_json::Value> = codes.iter().map(|c| {
        serde_json::json!({
            "code": c.code,
            "max_uses": c.max_uses,
            "use_count": c.use_count,
            "is_active": c.is_active,
            "used_at": c.used_at,
        })
    }).collect();
    Ok(Json(serde_json::json!({ "codes": result })))
}

// ─── Admin: Log Viewer ────────────────────────────────────

/// GET /api/admin/logs — returns recent journal logs (JSON, requires admin token)
async fn get_logs(
    State(state): State<AppState>,
    axum::extract::Query(params): axum::extract::Query<LogQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    let token = params.token.as_deref().unwrap_or("");
    if token != state.config.admin_token {
        return Err(AppError::BadRequest("Invalid admin token".into()));
    }
    let lines = params.lines.unwrap_or(100);
    let output = tokio::process::Command::new("journalctl")
        .arg("-u").arg("bytescape")
        .arg("--no-pager")
        .arg("-n").arg(lines.to_string())
        .output()
        .await
        .map_err(|e| AppError::Internal(format!("Failed to read logs: {e}")))?;
    let log_text = String::from_utf8_lossy(&output.stdout);
    Ok(Json(serde_json::json!({ "lines": lines, "logs": log_text })))
}

/// GET /admin/logs — serves the HTML log viewer page (token in query param)
async fn log_viewer_page(
    State(state): State<AppState>,
    axum::extract::Query(params): axum::extract::Query<LogQuery>,
) -> Result<axum::response::Html<&'static str>, AppError> {
    let token = params.token.as_deref().unwrap_or("");
    if token != state.config.admin_token {
        return Err(AppError::BadRequest("Invalid admin token".into()));
    }
    Ok(axum::response::Html(LOG_VIEWER_HTML))
}

#[derive(Deserialize)]
pub struct LogQuery {
    pub token: Option<String>,
    pub lines: Option<u32>,
}

const LOG_VIEWER_HTML: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<title>Bytescape Logs</title>
<style>
  * { margin: 0; padding: 0; box-sizing: border-box; }
  body { background: #0d1117; color: #8b949e; font-family: "SF Mono","Fira Code","Cascadia Code",monospace; font-size: 12px; height: 100vh; display: flex; flex-direction: column; }
  .header { background: #161b22; padding: 8px 16px; border-bottom: 1px solid #30363d; display: flex; align-items: center; gap: 12px; }
  .header h1 { font-size: 13px; color: #58a6ff; font-weight: 500; }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: #3fb950; animation: pulse 2s infinite; }
  .dot.paused { background: #f85149; animation: none; }
  @keyframes pulse { 0%,100% { opacity: 1; } 50% { opacity: 0.4; } }
  .controls { margin-left: auto; display: flex; align-items: center; gap: 8px; font-size: 11px; }
  .controls label { color: #8b949e; }
  .controls select { background: #0d1117; color: #c9d1d9; border: 1px solid #30363d; border-radius: 4px; padding: 2px 6px; font-size: 11px; }
  .controls button { background: #21262d; color: #c9d1d9; border: 1px solid #30363d; border-radius: 4px; padding: 3px 10px; font-size: 11px; cursor: pointer; }
  .controls button:hover { background: #30363d; }
  .controls button.active { background: #1f6feb; border-color: #1f6feb; color: #fff; }
  .log-wrap { flex: 1; overflow: hidden; position: relative; }
  .log-list { overflow-y: auto; height: 100%; padding: 8px 16px; scroll-behavior: smooth; }
  .log-line { padding: 1px 0; white-space: pre-wrap; word-break: break-word; line-height: 1.6; }
  .log-line.error { color: #f85149; }
  .log-line.warn { color: #d29922; }
  .log-line.info { color: #58a6ff; }
  .log-line.debug { color: #8b949e; }
  .log-line.system { color: #3fb950; }
  .ts-sep { color: #484f58; border-top: 1px solid #21262d; margin: 8px 0 4px; padding-top: 4px; font-size: 10px; }
</style>
</head>
<body>
<div class="header">
  <span class="dot" id="status-dot"></span>
  <h1>Bytescape Server Logs</h1>
  <div class="controls">
    <label>Lines</label>
    <select id="line-count">
      <option value="50">50</option>
      <option value="100" selected>100</option>
      <option value="200">200</option>
      <option value="500">500</option>
    </select>
    <button id="pause-btn" onclick="togglePause()">Pause</button>
  </div>
</div>
<div class="log-wrap"><div class="log-list" id="logs"></div></div>
<script>
  const params = new URLSearchParams(location.search);
  const token = params.get('token') || '';
  let paused = false;
  let lastLogs = '';

  function togglePause() {
    paused = !paused;
    const btn = document.getElementById('pause-btn');
    const dot = document.getElementById('status-dot');
    btn.textContent = paused ? 'Resume' : 'Pause';
    btn.classList.toggle('active', paused);
    dot.classList.toggle('paused', paused);
  }

  async function fetchLogs() {
    if (paused) return;
    try {
      const lines = document.getElementById('line-count').value;
      const res = await fetch('/api/admin/logs?token=' + encodeURIComponent(token) + '&lines=' + lines);
      const data = await res.json();
      const text = data.logs || '';
      if (text === lastLogs) return;
      lastLogs = text;
      const el = document.getElementById('logs');
      const wasAtBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 50;
      const lineArr = text.trim().split('\n');
      el.innerHTML = lineArr.map(l => {
        let cls = '';
        if (/error|panic|crash/i.test(l)) cls = 'error';
        else if (/warn/i.test(l)) cls = 'warn';
        else if (/\binfo\b/i.test(l)) cls = 'info';
        else if (/debug/i.test(l)) cls = 'debug';
        else if (/systemd|Started|Stopped|active/i.test(l)) cls = 'system';
        return '<div class="log-line ' + cls + '">' + l.replace(/</g,'&lt;') + '</div>';
      }).join('');
      if (wasAtBottom) el.scrollTop = el.scrollHeight;
    } catch(e) {}
  }
  fetchLogs();
  setInterval(fetchLogs, 3000);
</script>
</body>
</html>"#;



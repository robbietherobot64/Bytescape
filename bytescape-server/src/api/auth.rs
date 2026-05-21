//! REST API — Authentication routes.
//! POST /api/auth/signup — Create account
//! POST /api/auth/login  — Authenticate and receive JWT

use axum::{Json, Router, extract::State, routing::post};
use serde::{Deserialize, Serialize};
use crate::{AppState, auth, error::AppError};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/auth/signup", post(signup))
        .route("/api/auth/login", post(login))
}

#[derive(Deserialize)]
pub struct SignupRequest {
    pub username: String,
    pub email: String,
    pub password: String,
    pub public_key: String,
}

#[derive(Serialize)]
pub struct SignupResponse {
    pub token: String,
    pub user_id: String,
    pub username: String,
    pub actor_url: String,
}

#[axum::debug_handler]
async fn signup(
    State(state): State<AppState>,
    Json(req): Json<SignupRequest>,
) -> Result<Json<SignupResponse>, AppError> {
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
    if let Some(_) = crate::db::users::UserRow::find_by_username(&state.db, &req.username).await? {
        return Err(AppError::Conflict("Username already taken".into()));
    }
    if let Some(_) = crate::db::users::UserRow::find_by_email(&state.db, &req.email).await? {
        return Err(AppError::Conflict("Email already registered".into()));
    }

    let password_hash = auth::hash_password(&req.password)?;

    let user = crate::db::users::UserRow::create(
        &state.db,
        &req.username,
        &req.email,
        &password_hash,
        &req.public_key,
    ).await?;

    // Create AP actor for the user
    let domain = &state.config.domain;
    crate::db::actors::ActorRow::create(
        &state.db,
        user.id,
        &req.username,
        domain,
        &req.public_key,
    ).await?;

    let token = auth::create_token(user.id, &req.username, &state.config.jwt_secret)?;

    Ok(Json(SignupResponse {
        token,
        user_id: user.id.to_string(),
        username: user.username,
        actor_url: format!("https://{}/@{}", domain, req.username),
    }))
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Serialize)]
pub struct LoginResponse {
    pub token: String,
    pub user_id: String,
    pub username: String,
    pub actor_url: String,
}

async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, AppError> {
    let user = crate::db::users::UserRow::find_by_email(&state.db, &req.email)
        .await?
        .ok_or_else(|| AppError::Auth("Invalid email or password".into()))?;

    let valid = auth::verify_password(&req.password, &user.password_hash)?;
    if !valid {
        return Err(AppError::Auth("Invalid email or password".into()));
    }

    let token = auth::create_token(user.id, &user.username, &state.config.jwt_secret)?;

    Ok(Json(LoginResponse {
        token,
        user_id: user.id.to_string(),
        username: user.username.clone(),
        actor_url: format!("https://{}/@{}", state.config.domain, user.username),
    }))
}

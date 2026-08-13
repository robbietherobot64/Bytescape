//! Password reset — secure token-based reset for native (bytescape-hosted) accounts.
//!
//! Flow:
//! 1. User requests reset via `POST /api/auth/request-password-reset` with their email.
//! 2. A cryptographically random token is generated, hashed (SHA-256), and stored.
//! 3. A reset link containing the raw token is emailed (or returned in dev mode).
//! 4. User submits the token + new password via `POST /api/auth/reset-password`.
//! 5. The token is validated, password updated, and all sessions (refresh tokens) revoked.

use chrono::{Duration, Utc};
use sqlx::PgPool;

use crate::db::users::{PasswordResetRow, RefreshTokenRow, UserRow};

/// Token validity window.
pub const RESET_TOKEN_TTL_HOURS: i64 = 1;

/// Generate a password reset token, store its hash, and return the raw token.
///
/// Any previous unused reset tokens for this user remain valid (they expire
/// on their own). This is intentional — multiple concurrent reset requests
/// are allowed; the first token used wins.
pub async fn create_reset_token(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<(String, PasswordResetRow), sqlx::Error> {
    let (raw_token, token_hash) = crate::auth::generate_refresh_token();
    let expires_at = Utc::now() + Duration::hours(RESET_TOKEN_TTL_HOURS);
    let row = PasswordResetRow::create(pool, user_id, &token_hash, expires_at).await?;
    Ok((raw_token, row))
}

/// Validate a reset token and return the associated user.
///
/// Returns `Err` if the token is invalid, expired, or already used.
pub async fn validate_reset_token(
    pool: &PgPool,
    raw_token: &str,
) -> Result<UserRow, String> {
    let token_hash = crate::auth::sha256_hex(raw_token);
    let row = PasswordResetRow::find_by_hash(pool, &token_hash)
        .await
        .map_err(|e| format!("database error: {e}"))?
        .ok_or_else(|| "invalid or expired reset token".to_string())?;

    if row.used {
        return Err("reset token already used".to_string());
    }
    if row.expires_at < Utc::now() {
        return Err("reset token expired".to_string());
    }

    let user = UserRow::find_by_id(pool, row.user_id)
        .await
        .map_err(|e| format!("database error: {e}"))?
        .ok_or_else(|| "user not found".to_string())?;

    Ok(user)
}

/// Confirm a password reset: mark the token used, update the password, revoke
/// all refresh tokens (invalidating all sessions).
pub async fn confirm_reset(
    pool: &PgPool,
    raw_token: &str,
    new_password_hash: &str,
) -> Result<UserRow, String> {
    let token_hash = crate::auth::sha256_hex(raw_token);
    let row = PasswordResetRow::find_by_hash(pool, &token_hash)
        .await
        .map_err(|e| format!("database error: {e}"))?
        .ok_or_else(|| "invalid or expired reset token".to_string())?;

    if row.used {
        return Err("reset token already used".to_string());
    }
    if row.expires_at < Utc::now() {
        return Err("reset token expired".to_string());
    }

    // Mark the token used (single-use guarantee).
    PasswordResetRow::mark_used(pool, row.id)
        .await
        .map_err(|e| format!("database error: {e}"))?;

    // Update the password.
    UserRow::set_password_hash(pool, row.user_id, new_password_hash)
        .await
        .map_err(|e| format!("database error: {e}"))?;

    // Revoke ALL refresh tokens for this user — invalidates every session.
    RefreshTokenRow::revoke_all_for_user(pool, row.user_id)
        .await
        .map_err(|e| format!("database error: {e}"))?;

    let user = UserRow::find_by_id(pool, row.user_id)
        .await
        .map_err(|e| format!("database error: {e}"))?
        .ok_or_else(|| "user not found".to_string())?;

    Ok(user)
}

use uuid::Uuid;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_reset_token_ttl() {
        assert_eq!(RESET_TOKEN_TTL_HOURS, 1);
    }
}

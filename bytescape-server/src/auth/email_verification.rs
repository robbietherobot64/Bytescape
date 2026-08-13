//! Email verification — 6-digit codes with 10-minute expiry, 5 attempts max.
//!
//! Codes are persisted to `email_verifications` (see migration 001). SMTP
//! delivery is used when `SMTP_HOST` is configured; otherwise the code is
//! returned inline by the caller (dev-only fallback per `.env.example`).

use chrono::{Duration, Utc};
use rand::Rng;
use sqlx::PgPool;

use crate::auth::constant_time_eq;
use crate::db::users::EmailVerificationRow;

/// Code validity window.
pub const CODE_TTL_MINUTES: i64 = 10;
/// Maximum failed attempts before a code is invalidated.
pub const MAX_ATTEMPTS: i32 = 5;

/// Generate a 6-digit numeric verification code (zero-padded).
pub fn generate_code() -> String {
    format!("{:06}", rand::thread_rng().gen_range(0..1_000_000))
}

/// Create a fresh verification row for `email`, replacing any existing one.
///
/// Returns the generated code so the caller can deliver it.
pub async fn create_verification(pool: &PgPool, email: &str) -> Result<String, sqlx::Error> {
    EmailVerificationRow::delete_by_email(pool, email).await?;
    let code = generate_code();
    let expires_at = Utc::now() + Duration::minutes(CODE_TTL_MINUTES);
    EmailVerificationRow::create(pool, email, &code, expires_at).await?;
    Ok(code)
}

/// Verify a submitted code.
///
/// Returns `Ok(true)` only when the code matches, is unexpired, and has not
/// exhausted the attempt budget; the row is consumed on success. A failed
/// attempt increments the counter.
pub async fn verify_code(pool: &PgPool, email: &str, code: &str) -> Result<bool, sqlx::Error> {
    let Some(row) = EmailVerificationRow::find_latest_by_email(pool, email).await? else {
        return Ok(false);
    };

    if row.expires_at < Utc::now() || row.attempts >= MAX_ATTEMPTS {
        return Ok(false);
    }

    if !constant_time_eq(row.code.as_bytes(), code.as_bytes()) {
        EmailVerificationRow::increment_attempts(pool, row.id).await?;
        return Ok(false);
    }

    EmailVerificationRow::delete_by_email(pool, email).await?;
    Ok(true)
}

/// Send a verification email over SMTP (lettre).
///
/// No-op when `SMTP_HOST` is empty (dev mode — the caller returns the code
/// inline instead).
pub async fn send_verification_email(
    config: &crate::config::AppConfig,
    to: &str,
    code: &str,
) -> Result<(), String> {
    if config.smtp_host.is_empty() {
        return Ok(());
    }

    use lettre::message::{header::ContentType, Mailbox};
    use lettre::transport::smtp::authentication::Credentials;
    use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

    let from: Mailbox = config
        .smtp_from_address
        .parse()
        .map_err(|e: lettre::address::AddressError| e.to_string())?;
    let to_box: Mailbox = to.parse().map_err(|e: lettre::address::AddressError| e.to_string())?;

    let body = format!(
        "Your Bytescape verification code is: {code}\n\n\
         This code expires in {CODE_TTL_MINUTES} minutes. \
         If you didn't request this, you can safely ignore this email."
    );

    let email = Message::builder()
        .from(from)
        .to(to_box)
        .subject("Verify your Bytescape email")
        .header(ContentType::TEXT_PLAIN)
        .body(body)
        .map_err(|e| e.to_string())?;

    let mailer = AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&config.smtp_host)
        .map_err(|e| e.to_string())?
        .port(config.smtp_port)
        .credentials(Credentials::new(
            config.smtp_username.clone(),
            config.smtp_password.clone(),
        ))
        .build();

    mailer.send(email).await.map_err(|e| e.to_string())?;
    Ok(())
}

/// Send a password reset email with a reset link.
///
/// No-op when `SMTP_HOST` is empty (dev mode — the caller returns the token
/// inline instead).
pub async fn send_password_reset_email(
    config: &crate::config::AppConfig,
    to: &str,
    reset_url: &str,
) -> Result<(), String> {
    if config.smtp_host.is_empty() {
        return Ok(());
    }

    use lettre::message::{header::ContentType, Mailbox};
    use lettre::transport::smtp::authentication::Credentials;
    use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

    let from: Mailbox = config
        .smtp_from_address
        .parse()
        .map_err(|e: lettre::address::AddressError| e.to_string())?;
    let to_box: Mailbox = to.parse().map_err(|e: lettre::address::AddressError| e.to_string())?;

    let body = format!(
        "You requested a password reset for your Bytescape account.\n\n\
         Click the link below to reset your password:\n{reset_url}\n\n\
         This link expires in {RESET_TOKEN_TTL_HOURS} hour(s). \
         If you didn't request this, you can safely ignore this email."
    );

    let email = Message::builder()
        .from(from)
        .to(to_box)
        .subject("Reset your Bytescape password")
        .header(ContentType::TEXT_PLAIN)
        .body(body)
        .map_err(|e| e.to_string())?;

    let mailer = AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&config.smtp_host)
        .map_err(|e| e.to_string())?
        .port(config.smtp_port)
        .credentials(Credentials::new(
            config.smtp_username.clone(),
            config.smtp_password.clone(),
        ))
        .build();

    mailer.send(email).await.map_err(|e| e.to_string())?;
    Ok(())
}

/// Re-export the reset token TTL for the email template.
use crate::auth::password_reset::RESET_TOKEN_TTL_HOURS;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_code_format() {
        for _ in 0..100 {
            let code = generate_code();
            assert_eq!(code.len(), 6, "code must be 6 digits");
            assert!(code.chars().all(|c| c.is_ascii_digit()));
        }
    }

    #[test]
    fn test_constant_time_code_compare() {
        assert!(constant_time_eq(b"123456", b"123456"));
        assert!(!constant_time_eq(b"123456", b"123457"));
        assert!(!constant_time_eq(b"123456", b"12345"));
    }
}

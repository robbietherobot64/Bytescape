//! hCaptcha verification for bot-resistant registration (§9 security).
//!
//! Disabled when `HCAPTCHA_SECRET` is empty (local dev), matching the
//! "leave empty to disable captcha" convention in `.env.example`.

/// Verify an hCaptcha response token via the siteverify endpoint.
///
/// Returns `true` when captcha is disabled (no secret) or the token
/// verifies successfully; `false` otherwise (missing token, network error,
/// or rejected response).
pub async fn verify_hcaptcha(secret: &str, token: &str) -> bool {
    if secret.is_empty() {
        return true;
    }
    if token.is_empty() {
        return false;
    }

    let client = reqwest::Client::new();
    let resp = match client
        .post("https://hcaptcha.com/siteverify")
        .form(&[("secret", secret), ("response", token)])
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(error = %e, "hCaptcha siteverify request failed");
            return false;
        }
    };

    match resp.json::<serde_json::Value>().await {
        Ok(v) => v
            .get("success")
            .and_then(|s| s.as_bool())
            .unwrap_or(false),
        Err(e) => {
            tracing::warn!(error = %e, "hCaptcha siteverify response parse failed");
            false
        }
    }
}

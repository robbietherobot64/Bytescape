//! Mastodon OAuth sign-in (Phase A of add-activitypub-integration).
//!
//! Lets a Mastodon user sign in to Bytescape with their existing identity —
//! they keep their AP actor (no new actor is minted; their `@user@instance`
//! is recorded as their AP identity) and receive a Bytescape account.
//!
//! Flow (mirrors [`crate::oauth::bluesky`]):
//!   1. `POST /api/auth/mastodon/start`  — register app on the user's instance,
//!      return the authorize URL + a pending state token.
//!   2. Frontend redirects the user to the instance's `/oauth/authorize`.
//!   3. Instance redirects back to `/api/auth/mastodon/callback`.
//!   4. We exchange the code for an access token, fetch `verify_credentials`,
//!      and provision/link the Bytescape account (via `consume_temp_token`).
//!   5. Redirect to `/oauth/success?provider=mastodon`.
//!
//! Mastodon OAuth is per-instance (unlike Bluesky's one entrypoint): the user
//! supplies their instance domain (`@user@mastodon.example` → `mastodon.example`).

use std::collections::HashMap;
use std::sync::LazyLock;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// OAuth scope for the link flow. Identity read is not enough: the account
/// acts AS its home-instance actor (favourite/unfavourite remote statuses),
/// which needs favourites write. `read` alone is the legacy scope — see
/// [`scopes_favourites_write`] for how stored grants are told apart.
pub const OAUTH_SCOPE: &str = "read write:favourites";

/// Fallback scope for instances that reject the granular grant at app
/// registration (older servers): plain `write` covers favourites.
pub const OAUTH_SCOPE_FALLBACK: &str = "read write";

/// Does a granted scope string cover status favouriting? Handles both the
/// granular (`write:favourites`) and coarse (`write`) grants; `read`-only
/// (the pre-realignment grant) returns false — those accounts must re-link
/// before they can act as their home actor.
pub fn scopes_favourites_write(scope: &str) -> bool {
    scope
        .split(|c: char| c == ' ' || c == ',')
        .map(str::trim)
        .any(|s| s == "write" || s == "write:favourites" || s == "write:statuses")
}

/// A pending Mastodon OAuth attempt, keyed by `state`.
#[derive(Clone)]
pub struct PendingMastodon {
    pub instance: String,
    pub app_client_id: String,
    pub app_client_secret: String,
    pub code_verifier: String,
    pub invite_code: String,
    pub username_hint: String,
    /// The scope the app was registered with — the authorize URL and the token
    /// exchange must repeat it exactly.
    pub scope: String,
}

static PENDING: LazyLock<Mutex<HashMap<String, PendingMastodon>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Canonicalize + validate an instance host (strip scheme + trailing slash).
pub fn normalize_instance(raw: &str) -> Result<String, String> {
    let trimmed = raw
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/');
    if trimmed.is_empty() || !trimmed.contains('.') || trimmed.contains('/') {
        return Err(format!("invalid instance host: {raw}"));
    }
    Ok(trimmed.to_lowercase())
}

/// `@user@instance` → `(user, instance)`; also accepts bare `user@instance`.
pub fn split_handle(raw: &str) -> Option<(String, String)> {
    let trimmed = raw.trim().trim_start_matches('@');
    let (user, instance) = trimmed.split_once('@')?;
    if user.is_empty() || instance.is_empty() || instance.contains('@') {
        return None;
    }
    Some((user.to_string(), normalize_instance(instance).ok()?))
}

/// Register an OAuth app on the instance and return the pending state + the
/// authorize URL for the frontend to redirect to.
pub async fn start(
    http: &reqwest::Client,
    instance: &str,
    client_name: &str,
    redirect_uri: &str,
    invite_code: &str,
    username_hint: &str,
) -> Result<(String, String), String> {
    let instance = normalize_instance(instance)?;

    // Mastodon app registration (POST /api/v1/apps). Scopes: identity read +
    // favourites write — the account acts AS its home-instance actor when it
    // likes/unlikes remote statuses, which needs `write:favourites`. Older
    // servers reject the granular grant: fall back to coarse `read write`.
    let mut registered_scope = OAUTH_SCOPE;
    let mut app: Value = http
        .post(format!("https://{instance}/api/v1/apps"))
        .json(&json!({
            "client_name": client_name,
            "redirect_uris": redirect_uri,
            "scopes": OAUTH_SCOPE,
            "website": redirect_uri,
        }))
        .send()
        .await
        .map_err(|e| format!("app registration request: {e}"))?
        .error_for_status()
        .map_err(|e| format!("app registration rejected: {e}"))?
        .json()
        .await
        .map_err(|e| format!("app registration parse: {e}"))?;
    if app.get("client_id").is_none() {
        // Registration with the granular scope failed or returned an error
        // body without a client_id — retry with the coarse scope.
        registered_scope = OAUTH_SCOPE_FALLBACK;
        app = http
            .post(format!("https://{instance}/api/v1/apps"))
            .json(&json!({
                "client_name": client_name,
                "redirect_uris": redirect_uri,
                "scopes": OAUTH_SCOPE_FALLBACK,
                "website": redirect_uri,
            }))
            .send()
            .await
            .map_err(|e| format!("app registration request: {e}"))?
            .error_for_status()
            .map_err(|e| format!("app registration rejected: {e}"))?
            .json()
            .await
            .map_err(|e| format!("app registration parse: {e}"))?;
    }
    // The authorize URL and the token exchange must carry the exact scope the
    // app was registered with, or Mastodon rejects the grant.
    let scope = registered_scope.to_string();

    let client_id = app["client_id"].as_str().ok_or("missing client_id")?.to_string();
    let client_secret = app["client_secret"].as_str().ok_or("missing client_secret")?.to_string();
    let code_verifier = generate_code_verifier();

    let state = uuid::Uuid::new_v4().to_string();
    PENDING.lock().insert(
        state.clone(),
        PendingMastodon {
            instance: instance.clone(),
            app_client_id: client_id.clone(),
            app_client_secret: client_secret.clone(),
            code_verifier: code_verifier.clone(),
            invite_code: invite_code.to_string(),
            username_hint: username_hint.to_string(),
            scope: scope.clone(),
        },
    );

    let authorize_url = format!(
        "https://{instance}/oauth/authorize?response_type=code&client_id={client_id}\
         &redirect_uri={redirect_uri}&scope={}&state={state}",
        urlencoding::encode(&scope)
    );
    Ok((state, authorize_url))
}

/// Consume a pending state (returns None if unknown/expired).
pub fn consume_pending(state: &str) -> Option<PendingMastodon> {
    PENDING.lock().remove(state)
}

/// Exchange the authorization code for an access token.
#[derive(Deserialize, Serialize)]
pub struct MastodonTokenResponse {
    pub access_token: String,
    pub token_type: String,
    pub scope: String,
}

pub async fn exchange_code(
    http: &reqwest::Client,
    pending: &PendingMastodon,
    redirect_uri: &str,
    code: &str,
) -> Result<MastodonTokenResponse, String> {
    http.post(format!("https://{}/oauth/token", pending.instance))
        .json(&json!({
            "grant_type": "authorization_code",
            "code": code,
            "client_id": pending.app_client_id,
            "client_secret": pending.app_client_secret,
            "redirect_uri": redirect_uri,
            "scope": pending.scope,
        }))
        .send()
        .await
        .map_err(|e| format!("token request: {e}"))?
        .error_for_status()
        .map_err(|e| format!("token exchange rejected: {e}"))?
        .json()
        .await
        .map_err(|e| format!("token parse: {e}"))
}

/// The verified-account payload we care about from `/api/v1/accounts/verify_credentials`.
#[derive(Debug, Clone)]
pub struct MastodonAccount {
    pub username: String,
    pub display_name: String,
    pub acct: String, // `@user@instance` (or `user` for local)
    pub avatar: Option<String>,
    pub header: Option<String>,
    pub note: String,
    pub url: String,
}

/// Fetch the signed-in user's identity (`GET /api/v1/accounts/verify_credentials`).
pub async fn verify_credentials(
    http: &reqwest::Client,
    instance: &str,
    access_token: &str,
) -> Result<MastodonAccount, String> {
    let me: Value = http
        .get(format!("https://{instance}/api/v1/accounts/verify_credentials"))
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|e| format!("verify_credentials request: {e}"))?
        .error_for_status()
        .map_err(|e| format!("verify_credentials rejected: {e}"))?
        .json()
        .await
        .map_err(|e| format!("verify_credentials parse: {e}"))?;

    let username = me["username"].as_str().unwrap_or_default().to_string();
    let acct = me["acct"]
        .as_str()
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("{username}@{instance}"));

    Ok(MastodonAccount {
        username,
        display_name: me["display_name"].as_str().unwrap_or("").to_string(),
        acct,
        avatar: me["avatar"].as_str().map(|s| s.to_string()),
        header: me["header"].as_str().map(|s| s.to_string()),
        note: me["note"].as_str().unwrap_or("").to_string(),
        url: me["url"].as_str().unwrap_or("").to_string(),
    })
}

/// RFC 7636 code verifier (43–128 chars).
fn generate_code_verifier() -> String {
    use base64::Engine;
    let bytes: [u8; 32] = rand::random();
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_handle_parses_full_and_bare_forms() {
        assert_eq!(
            split_handle("@alice@mastodon.example"),
            Some(("alice".into(), "mastodon.example".into()))
        );
        assert_eq!(
            split_handle("bob@social.example"),
            Some(("bob".into(), "social.example".into()))
        );
        // Rejects malformed.
        assert_eq!(split_handle("@alice"), None);
        assert_eq!(split_handle("@a@b@c.example"), None);
    }

    #[test]
    fn normalize_instance_strips_scheme_and_slash() {
        assert_eq!(normalize_instance("https://Mastodon.Example/").unwrap(), "mastodon.example");
        assert_eq!(normalize_instance("social.example").unwrap(), "social.example");
        assert!(normalize_instance("nodots").is_err());
        assert!(normalize_instance("has/slash.com").is_err());
    }
}

//! OAuth consent gate for `/oauth/authorize`.
//!
//! Before this existed the endpoint auto-approved: any page could drive the
//! flow for a logged-in visitor and mint a session without consent. The gate
//! is two steps, both server-rendered (no new frontend surface):
//!
//! 1. **Authentication** — an active Bytescape session (the family cookie,
//!    injected as `Bearer` by `cookie_session_middleware`) or an explicit
//!    `Bearer` user JWT. Without one the visitor is redirected to the app's
//!    login with `?next=` pointing back at this authorize URL, and NOTHING is
//!    approved on that request.
//! 2. **Consent** — a page naming the requesting client and the scopes it
//!    asked for. Approve mints the auth code (the PAR/jkt binding is carried
//!    through untouched); Deny redirects per RFC 6749 §4.1.2.1 with
//!    `error=access_denied` and the client's `state`.
//!
//! The decision is bound to the signed-in user: the same account that
//! approved is the DID the code is minted for, so a stray approval can never
//! lend someone else's identity to the client.

use axum::http::HeaderMap;
use axum::response::{Html, IntoResponse, Redirect, Response};
use serde::Deserialize;
#[cfg(test)]
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppState;

/// Query of the consent form POST (browser form action, same origin).
#[derive(Debug, Deserialize)]
pub struct ConsentSubmission {
    pub request_uri: String,
    /// `approve` | `deny`.
    pub decision: String,
}

/// The authenticated viewer behind a cookie/JWT, verified against a live user.
pub struct Viewer {
    pub username: String,
    pub did: String,
}

/// Resolve the signed-in viewer from the request headers. `None` means "no
/// valid session" — the caller must send the visitor to login, never approve.
pub async fn viewer(state: &AppState, headers: &HeaderMap) -> Option<Viewer> {
    let token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split_once(' '))
        .filter(|(s, _)| s.eq_ignore_ascii_case("Bearer") || s.eq_ignore_ascii_case("DPoP"))
        .map(|(_, t)| t)?;
    let claims = crate::auth::validate_token(token, &state.config.jwt_secret).ok()?;
    let user_id = Uuid::parse_str(&claims.sub).ok()?;

    let row: Option<(String, String, String, String)> = sqlx::query_as(
        "SELECT u.username, u.display_name, u.status,
                COALESCE((SELECT p.did FROM pds_accounts p WHERE p.user_id = u.id LIMIT 1),
                         COALESCE((SELECT l.external_id FROM linked_accounts l
                                   WHERE l.user_id = u.id AND l.external_id IS NOT NULL LIMIT 1), ''))
         FROM users u WHERE u.id = $1",
    )
    .bind(user_id)
    .fetch_optional(&state.db)
    .await
    .ok()?;
    let (username, display_name, status, did) = row?;
    // A soft-deleted/suspended account cannot approve anything.
    if status != "active" {
        return None;
    }
    Some(Viewer {
        username: if display_name.is_empty() { username } else { display_name },
        did,
    })
}

/// Send the visitor to the app login, coming back to this authorize request.
pub fn login_redirect(state: &AppState, request_uri: &str, host: &str) -> Response {
    let scheme = if host.starts_with("localhost") || host.starts_with("127.0.0.1") {
        "http"
    } else {
        "https"
    };
    let back = format!(
        "{scheme}://{host}/oauth/authorize?request_uri={}",
        urlencoding::encode(request_uri)
    );
    let login = format!(
        "{}/login?next={}",
        state.config.frontend_url.trim_end_matches('/'),
        urlencoding::encode(&back)
    );
    Redirect::to(&login).into_response()
}

/// The consent page. Everything interpolated is HTML-escaped; the form posts
/// back to the same authorize route so the whole PAR row is re-read server
/// side (nothing about the request is trusted from the page).
pub fn consent_page(
    viewer: &Viewer,
    client_id: &str,
    scope: &str,
    request_uri: &str,
) -> Response {
    let scopes: Vec<&str> = scope.split_whitespace().collect();
    let scope_items: String = if scopes.is_empty() {
        "<li><code>(none requested)</code></li>".to_string()
    } else {
        scopes
            .iter()
            .map(|s| format!("<li><code>{}</code>{}</li>", esc(s), scope_note(s)))
            .collect()
    };
    let html = format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Authorize access — Bytescape</title>
<style>
  * {{ margin: 0; padding: 0; box-sizing: border-box; }}
  body {{ font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
         background: #0a0a0a; color: #d8d8d8; display: flex; align-items: center;
         justify-content: center; min-height: 100vh; padding: 24px; }}
  main {{ width: 100%; max-width: 560px; border: 1px solid #2a2a2a; background: #111; padding: 28px; }}
  h1 {{ font-size: 18px; letter-spacing: .02em; margin-bottom: 6px; color: #fff; }}
  p.sub {{ color: #8a8a8a; font-size: 13px; margin-bottom: 20px; }}
  .client {{ border: 1px solid #2a2a2a; padding: 12px 14px; margin-bottom: 18px; word-break: break-all; }}
  .client .label {{ color: #6f6f6f; font-size: 11px; text-transform: uppercase; letter-spacing: .08em; }}
  .client .id {{ font-size: 13px; color: #cfcfcf; }}
  ul {{ list-style: none; margin: 0 0 22px 0; }}
  li {{ padding: 8px 0; border-bottom: 1px solid #1c1c1c; font-size: 13px; }}
  li code {{ color: #9ff0c8; }}
  li .note {{ color: #777; margin-left: 8px; }}
  .who {{ font-size: 13px; color: #8a8a8a; margin-bottom: 20px; }}
  .actions {{ display: flex; gap: 12px; }}
  button {{ font-family: inherit; font-size: 13px; padding: 10px 18px; cursor: pointer;
            border: 1px solid #2a2a2a; background: #1a1a1a; color: #d8d8d8; }}
  button.approve {{ background: #0f2e1f; border-color: #2f7a53; color: #9ff0c8; }}
  button.approve:hover {{ background: #143d29; }}
  button.deny:hover {{ background: #221414; }}
  form {{ display: inline; }}
</style>
</head>
<body>
<main>
  <h1>Authorize application</h1>
  <p class="sub">An application is asking to act as your Bytescape identity.</p>
  <div class="client">
    <div class="label">Client</div>
    <div class="id">{client}</div>
  </div>
  <div class="who">Signed in as <strong>{who}</strong></div>
  <div class="label" style="color:#6f6f6f;font-size:11px;text-transform:uppercase;letter-spacing:.08em;margin-bottom:4px;">Requested scopes</div>
  <ul>{scopes}</ul>
  <div class="actions">
    <form method="post" action="/oauth/authorize">
      <input type="hidden" name="request_uri" value="{request_uri}">
      <input type="hidden" name="decision" value="approve">
      <button class="approve" type="submit">Approve</button>
    </form>
    <form method="post" action="/oauth/authorize">
      <input type="hidden" name="request_uri" value="{request_uri}">
      <input type="hidden" name="decision" value="deny">
      <button class="deny" type="submit">Deny</button>
    </form>
  </div>
</main>
</body>
</html>"#,
        client = esc(client_id),
        who = esc(&format!("@{}", viewer.username)),
        scopes = scope_items,
        request_uri = esc(request_uri),
    );
    Html(html).into_response()
}

/// Minimal HTML escaping for the interpolated values.
fn esc(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Human note for known scopes; unknown scopes render as bare codes.
fn scope_note(scope: &str) -> &'static str {
    match scope {
        "atproto" => " <span class=\"note\">— full access to your AT Protocol identity</span>",
        "transition:generic" => " <span class=\"note\">— legacy broad grant</span>",
        _ => "",
    }
}

/// RFC 6749 error redirect for a denied or failed authorization.
pub fn error_redirect(redirect_uri: &str, error: &str, description: &str, state: &str) -> Response {
    let mut url = format!(
        "{redirect_uri}{}error={}&error_description={}",
        if redirect_uri.contains('?') { '&' } else { '?' },
        urlencoding::encode(error),
        urlencoding::encode(description),
    );
    if !state.is_empty() {
        url.push_str(&format!("&state={}", urlencoding::encode(state)));
    }
    Redirect::to(&url).into_response()
}

/// PKCE `S256` challenge for a verifier (test helper: the flow tests must
/// produce the same challenge the client would).
#[cfg(test)]
pub fn s256(verifier: &str) -> String {
    crate::oauth::base64_url_encode(&Sha256::digest(verifier.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn esc_renders_every_dangerous_char() {
        assert_eq!(
            esc(r#"<script>&"'"#),
            "&lt;script&gt;&amp;&quot;&#39;"
        );
    }

    #[test]
    fn error_redirect_carries_state_and_joins_query_strings() {
        let resp = error_redirect("https://c.test/cb", "access_denied", "denied", "st4te");
        let location = resp
            .headers()
            .get(axum::http::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .expect("location");
        assert!(location.starts_with("https://c.test/cb?error=access_denied"), "{location}");
        assert!(location.contains("state=st4te"), "{location}");
        let resp = error_redirect("https://c.test/cb?x=1", "access_denied", "denied", "");
        let location = resp
            .headers()
            .get(axum::http::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .expect("location");
        assert!(location.contains("cb?x=1&error="), "{location}");
        assert!(!location.contains("state="), "empty state omitted: {location}");
    }
}

// ─── Consent-gate flow tests ────────────────────────────────────
//
// End-to-end over the real router: PAR → authorize (login gate + consent
// page) → consent decision → code → token → DPoP-bound resource write.
#[cfg(test)]
mod flow_tests {
    use super::s256;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    const CLIENT_ID: &str = "http://localhost:1420/oauth-client-metadata.json";
    const REDIRECT_URI: &str = "http://127.0.0.1:1420/callback";

    async fn setup() -> Option<(sqlx::PgPool, crate::AppState)> {
        let _ = dotenvy::dotenv();
        let _ = dotenvy::from_filename("bytescape-server/.env");
        let pool = crate::ap::testutil::connect_pool().await?;
        let state = crate::ap::testutil::test_state(&pool)?;
        Some((pool, state))
    }

    /// A user with a password and a native PDS account (the OAuth subject).
    async fn seed_user(pool: &sqlx::PgPool, suffix: &str) -> (uuid::Uuid, String, String) {
        let username = format!("cons_{suffix}");
        let hash = crate::auth::hash_password("pw").expect("hash");
        let user = crate::db::users::UserRow::create_active(pool, &username, "", &hash, "x")
            .await
            .expect("fixture user");
        let did = format!("did:web:cons{suffix}.test");
        sqlx::query(
            "INSERT INTO pds_accounts (did, handle, signing_key_private, signing_key_public, status, user_id) \
             VALUES ($1, $2, $3, 'test-pub', 'active', $4)",
        )
        .bind(&did)
        .bind(username.clone())
        .bind(&[0x21u8; 32][..])
        .bind(user.id)
        .execute(pool)
        .await
        .expect("seed account");
        let jwt = crate::auth::create_token(user.id, &username, "placeholder")
            .expect("token");
        (user.id, did, jwt)
    }

    fn token_for(secret: &str, user_id: uuid::Uuid, username: &str) -> String {
        crate::auth::create_token(user_id, username, secret).expect("jwt")
    }

    /// Run PAR with a real DPoP proof; returns (request_uri, jkt, signing key).
    async fn par(
        state: &crate::AppState,
        pool: &sqlx::PgPool,
        verifier: &str,
    ) -> (String, ed25519_dalek::SigningKey) {
        let (sk, vk) = crate::oauth::generate_dpop_keypair();
        let url = format!("https://{}/oauth/par", state.config.domain);
        let proof = crate::oauth::create_dpop_proof(&sk, "POST", &url, None, None).expect("proof");
        let form = format!(
            "client_id={}&response_type=code&code_challenge={}&code_challenge_method=S256&state=st{}&redirect_uri={}&scope=atproto",
            urlencoding::encode(CLIENT_ID),
            s256(verifier),
            "ate",
            urlencoding::encode(REDIRECT_URI),
        );
        let req = Request::builder()
            .method("POST")
            .uri("/oauth/par")
            .header(axum::http::header::HOST, state.config.domain.as_str())
            .header(axum::http::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header("dpop", proof)
            .body(Body::from(form))
            .expect("request");
        let resp = tower::ServiceExt::oneshot(
            crate::oauth_server::routes().with_state(state.clone()),
            req,
        )
        .await
        .expect("par oneshot");
        assert_eq!(resp.status(), StatusCode::OK, "PAR accepted a real DPoP proof");
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.expect("body");
        let json: serde_json::Value = serde_json::from_slice(&bytes).expect("par json");
        let request_uri = json["request_uri"].as_str().expect("request_uri").to_string();
        let _ = pool;
        (request_uri, sk)
    }

    async fn call(
        state: &crate::AppState,
        req: Request<Body>,
    ) -> (u16, Option<String>, String) {
        let resp = tower::ServiceExt::oneshot(
            crate::oauth_server::routes().with_state(state.clone()),
            req,
        )
        .await
        .expect("oneshot");
        let status = resp.status().as_u16();
        let location = resp
            .headers()
            .get(axum::http::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.expect("body");
        (status, location, String::from_utf8_lossy(&bytes).to_string())
    }

    /// No session → login redirect, no code minted, PAR row untouched.
    #[tokio::test]
    async fn authorize_without_a_session_never_auto_approves() {
        let Some((pool, state)) = setup().await else {
            eprintln!("[test] authorize_without_a_session_never_auto_approves skipped: DATABASE_URL unset — asserted nothing");
            return;
        };
        let suffix = crate::ap::testutil::unique();
        let (user_id, did, _) = seed_user(&pool, &suffix).await;
        let (request_uri, _) = par(&state, &pool, "verifier-1234567890-abcdefghijklmnop").await;

        let (status, location, body) = call(
            &state,
            Request::builder()
                .uri(format!(
                    "/oauth/authorize?request_uri={}",
                    urlencoding::encode(&request_uri)
                ))
                .header(axum::http::header::HOST, "test.bytescape.test")
                .body(Body::empty())
                .expect("request"),
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER.as_u16(), "redirect to login: {body}");
        let location = location.expect("location");
        assert!(location.contains("/login?next="), "login redirect: {location}");
        let back = urlencoding::encode("/oauth/authorize?request_uri=").to_string();
        assert!(
            location.contains(&back),
            "returns to the authorize request: {location}"
        );
        let codes: i64 = sqlx::query_scalar("SELECT count(*) FROM oauth_auth_codes WHERE request_uri = $1")
            .bind(&request_uri)
            .fetch_one(&pool)
            .await
            .expect("count");
        assert_eq!(codes, 0, "unauthenticated authorize mints nothing");

        let _ = sqlx::query("DELETE FROM oauth_par_requests WHERE request_uri = $1")
            .bind(&request_uri)
            .execute(&pool).await;
        let _ = sqlx::query("DELETE FROM pds_accounts WHERE did = $1").bind(&did).execute(&pool).await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user_id).execute(&pool).await;
    }

    /// Signed in → consent page names the client + scopes; deny is an RFC
    /// 6749 access_denied redirect carrying state, and mints nothing.
    #[tokio::test]
    async fn consent_page_and_deny_path() {
        let Some((pool, state)) = setup().await else {
            eprintln!("[test] consent_page_and_deny_path skipped: DATABASE_URL unset — asserted nothing");
            return;
        };
        let suffix = crate::ap::testutil::unique();
        let (user_id, did, jwt) = seed_user(&pool, &suffix).await;
        let jwt = token_for(&state.config.jwt_secret, user_id, &format!("cons_{suffix}"));
        let (request_uri, _) = par(&state, &pool, "verifier-1234567890-abcdefghijklmnop").await;

        let (status, _, body) = call(
            &state,
            Request::builder()
                .uri(format!("/oauth/authorize?request_uri={}", urlencoding::encode(&request_uri)))
                .header(axum::http::header::AUTHORIZATION, format!("Bearer {jwt}"))
                .body(Body::empty())
                .expect("request"),
        )
        .await;
        assert_eq!(status, StatusCode::OK.as_u16(), "consent page rendered: {body}");
        assert!(body.contains("Authorize application"), "consent page title");
        assert!(body.contains(CLIENT_ID), "client identity shown");
        assert!(body.contains("<code>atproto</code>"), "requested scope shown");
        assert!(body.contains("action=\"/oauth/authorize\""), "form posts back");
        assert!(body.contains("value=\"approve\"") && body.contains("value=\"deny\""), "both decisions");

        let form = format!(
            "request_uri={}&decision=deny",
            urlencoding::encode(&request_uri)
        );
        let (status, location, _) = call(
            &state,
            Request::builder()
                .method("POST")
                .uri("/oauth/authorize")
                .header(axum::http::header::AUTHORIZATION, format!("Bearer {jwt}"))
                .header(axum::http::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(form))
                .expect("request"),
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER.as_u16(), "deny redirects");
        let location = location.expect("location");
        assert!(location.starts_with(REDIRECT_URI), "to the client: {location}");
        assert!(location.contains("error=access_denied"), "{location}");
        assert!(location.contains("state=state"), "original state echoed: {location}");
        let codes: i64 = sqlx::query_scalar("SELECT count(*) FROM oauth_auth_codes WHERE request_uri = $1")
            .bind(&request_uri)
            .fetch_one(&pool).await.expect("count");
        assert_eq!(codes, 0, "deny mints no code");

        let _ = sqlx::query("DELETE FROM oauth_par_requests WHERE request_uri = $1")
            .bind(&request_uri).execute(&pool).await;
        let _ = sqlx::query("DELETE FROM pds_accounts WHERE did = $1").bind(&did).execute(&pool).await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user_id).execute(&pool).await;
    }

    /// Full grant: approve → code → token (DPoP-bound) → resource write works
    /// with a matching proof, and fails without/with a wrong key.
    #[tokio::test]
    async fn approved_grant_yields_a_dpop_bound_working_session() {
        let Some((pool, state)) = setup().await else {
            eprintln!("[test] approved_grant_yields_a_dpop_bound_working_session skipped: DATABASE_URL unset — asserted nothing");
            return;
        };
        let suffix = crate::ap::testutil::unique();
        let username = format!("cons_{suffix}");
        let (user_id, did, _) = seed_user(&pool, &suffix).await;
        let jwt = token_for(&state.config.jwt_secret, user_id, &username);
        let verifier = "verifier-flow-1234567890-abcdefghijklmnop";
        let (request_uri, sk) = par(&state, &pool, verifier).await;

        // Approve as the signed-in user.
        let form = format!(
            "request_uri={}&decision=approve",
            urlencoding::encode(&request_uri)
        );
        let (status, location, _) = call(
            &state,
            Request::builder()
                .method("POST")
                .uri("/oauth/authorize")
                .header(axum::http::header::AUTHORIZATION, format!("Bearer {jwt}"))
                .header(axum::http::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(form))
                .expect("request"),
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER.as_u16(), "approve redirects");
        let location = location.expect("location");
        assert!(location.starts_with(REDIRECT_URI), "{location}");
        let code = url::form_urlencoded::parse(location.split('?').nth(1).unwrap_or("").as_bytes())
            .find(|(k, _)| k == "code")
            .map(|(_, v)| v.to_string())
            .expect("code in redirect");
        let minted_did: String =
            sqlx::query_scalar("SELECT did FROM oauth_auth_codes WHERE code = $1")
                .bind(&code)
                .fetch_one(&pool).await.expect("code row");
        assert_eq!(minted_did, did, "code is minted for the SIGNED-IN user's identity");

        // Exchange it (PKCE + the same DPoP key).
        let token_url = format!("https://{}/oauth/token", state.config.domain);
        let proof = crate::oauth::create_dpop_proof(&sk, "POST", &token_url, None, None).expect("proof");
        let form = format!(
            "grant_type=authorization_code&code={}&redirect_uri={}&client_id={}&code_verifier={}",
            urlencoding::encode(&code),
            urlencoding::encode(REDIRECT_URI),
            urlencoding::encode(CLIENT_ID),
            urlencoding::encode(verifier),
        );
        let (status, _, body) = call(
            &state,
            Request::builder()
                .method("POST")
                .uri("/oauth/token")
                .header(axum::http::header::HOST, state.config.domain.as_str())
                .header("dpop", proof)
                .header(axum::http::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(form))
                .expect("request"),
        )
        .await;
        assert_eq!(status, StatusCode::OK.as_u16(), "token exchange: {body}");
        let token: serde_json::Value = serde_json::from_str(&body).expect("token json");
        let access = token["access_token"].as_str().expect("access").to_string();
        let bound: Option<String> =
            sqlx::query_scalar("SELECT access_jkt FROM oauth_sessions WHERE access_token = $1")
                .bind(&access)
                .fetch_one(&pool).await.expect("session row");
        assert!(bound.is_some(), "session carries the PAR's DPoP binding");

        // Resource write through the Stage-2 gate, with the bound key.
        let record = serde_json::json!({
            "repo": did,
            "collection": "app.bsky.feed.post",
            "rkey": format!("cg{suffix}"),
            "record": {"$type": "app.bsky.feed.post", "text": "consented write",
                       "createdAt": "2026-11-19T10:00:00Z"},
        });
        let htu = format!("https://{}/xrpc/com.atproto.repo.createRecord", state.config.domain);
        let ath = crate::oauth::dpop::token_hash(&access);
        let proof = crate::oauth::create_dpop_proof(&sk, "POST", &htu, Some(&ath), None).expect("proof");
        let (gate_status, _) = crate::pds::repo_write_status(
            &state,
            Request::builder()
                .method("POST")
                .uri("/xrpc/com.atproto.repo.createRecord")
                .header(axum::http::header::HOST, state.config.domain.as_str())
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .header(axum::http::header::AUTHORIZATION, format!("DPoP {access}"))
                .header("dpop", proof)
                .body(Body::from(record.to_string()))
                .expect("request"),
        )
        .await;
        assert_eq!(gate_status, StatusCode::OK.as_u16(), "consented session writes its repo");

        // A different key cannot use the session.
        let (other, _) = crate::oauth::generate_dpop_keypair();
        let wrong = crate::oauth::create_dpop_proof(&other, "POST", &htu, Some(&ath), None).expect("proof");
        let (gate_status, _) = crate::pds::repo_write_status(
            &state,
            Request::builder()
                .method("POST")
                .uri("/xrpc/com.atproto.repo.createRecord")
                .header(axum::http::header::HOST, state.config.domain.as_str())
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .header(axum::http::header::AUTHORIZATION, format!("DPoP {access}"))
                .header("dpop", wrong)
                .body(Body::from(record.to_string()))
                .expect("request"),
        )
        .await;
        assert_eq!(gate_status, StatusCode::UNAUTHORIZED.as_u16(), "unbound key refused");

        let _ = sqlx::query("DELETE FROM oauth_sessions WHERE access_token = $1")
            .bind(&access).execute(&pool).await;
        let _ = sqlx::query("DELETE FROM oauth_auth_codes WHERE code = $1")
            .bind(&code).execute(&pool).await;
        let _ = sqlx::query("DELETE FROM oauth_par_requests WHERE request_uri = $1")
            .bind(&request_uri).execute(&pool).await;
        // pds_ipld_blocks is shared by cid across repos — never delete by did.
        for table in ["pds_indexed_records", "pds_repo_roots", "pds_accounts"] {
            let _ = sqlx::query(&format!("DELETE FROM {table} WHERE did = $1"))
                .bind(&did).execute(&pool).await;
        }
        let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user_id).execute(&pool).await;
    }
}

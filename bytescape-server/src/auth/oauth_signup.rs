use chrono::Utc;
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::AppError;

/// Payload stored in a short-lived temp token for OAuth-only signup.
/// This is NOT a login token — it holds provisional OAuth provider info
/// until the user picks a username to complete account creation.
#[derive(Debug, Serialize, Deserialize)]
pub struct TempTokenClaims {
    /// Random token ID for revocation
    pub jti: String,
    /// OAuth provider name ("bluesky")
    pub provider: String,
    /// External user ID from the provider
    pub external_id: String,
    /// Access token from the provider
    pub access_token: String,
    /// Refresh token from the provider (optional)
    pub refresh_token: Option<String>,
    /// Hex-encoded DPoP private key seed for authenticated provider calls.
    /// Must be stored in linked_accounts.dpop_private_key — NOT the access
    /// token, which is a JWT and will fail hex-decode at call sites.
    pub dpop_private_key: Option<String>,
    /// The OAuth scope the provider granted (Mastodon: recorded so read-only
    /// grants can be told apart from favourites-write grants).
    #[serde(default)]
    pub scope: Option<String>,
    /// Metadata JSON
    pub metadata: serde_json::Value,
    /// Add-account mode: the caller's session already cleared the invite gate
    /// once, so this signup may create its (separate) account without a code.
    /// Set only by the session-authorized add-account starts
    /// (`bluesky/authorize?add_account=1`, `mastodon/start` with
    /// `add_account`); the public signup endpoints never set it.
    #[serde(default)]
    pub invite_bypass: bool,
    pub iat: i64,
    pub exp: i64,
}

/// Create a short-lived JWT (5 min) holding OAuth provider info for signup completion.
#[allow(clippy::too_many_arguments)]
pub fn create_temp_token(
    secret: &str,
    provider: &str,
    external_id: &str,
    access_token: &str,
    refresh_token: Option<String>,
    dpop_private_key: Option<String>,
    scope: Option<String>,
    invite_bypass: bool,
    metadata: serde_json::Value,
) -> Result<String, AppError> {
    let now = Utc::now().timestamp();
    let claims = TempTokenClaims {
        jti: Uuid::new_v4().to_string(),
        provider: provider.to_string(),
        external_id: external_id.to_string(),
        access_token: access_token.to_string(),
        refresh_token,
        dpop_private_key,
        scope,
        invite_bypass,
        metadata,
        iat: now,
        exp: now + 300, // 5 minutes
    };

    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|e| AppError::Internal(format!("Temp token creation failed: {}", e)))
}

/// Validate and decode a temp token.
pub fn validate_temp_token(token: &str, secret: &str) -> Result<TempTokenClaims, AppError> {
    decode::<TempTokenClaims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &Validation::default(),
    )
    .map(|d| d.claims)
    .map_err(|e| AppError::BadRequest(format!("Invalid or expired temp token: {}", e)))
}

/// Per-provider native AT mint gate (identity matrix, owner ruling
/// 2026-11-21): email/OAuth signups with no prior AT identity keep the
/// minted did:plc + PDS repo; a Bluesky signup's identity IS its linked
/// account — no second did:plc; Mastodon and other providers KEEP their
/// existing behavior (their home actor is their AP identity; the native
/// AT mint is untouched here).
fn mints_native_at_for(provider: &str) -> bool {
    provider != "bluesky"
}

/// Consume a temp token and create the user account with linked provider.
/// Returns the created user and linked account.
pub async fn consume_temp_token(
    pool: &PgPool,
    token: &str,
    username: &str,
    public_key: &str,
    secret: &str,
    require_invite: bool,
    invite_code: &str,
    domain: &str,
    plc_base: &str,
) -> Result<(crate::db::users::UserRow, crate::db::accounts::LinkedAccountRow), AppError> {
    let claims = validate_temp_token(token, secret)?;

    // Add-account flows carry `invite_bypass` in the signed claims: their
    // caller's session already cleared the invite gate, so the new (separate)
    // account is created without a code. Every other signup keeps the gate.
    let require_invite = require_invite && !claims.invite_bypass;

    // Validate username
    if username.len() < 2 || username.len() > 32 {
        return Err(AppError::BadRequest("Username must be 2-32 characters".into()));
    }
    if !username.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
        return Err(AppError::BadRequest("Username may only contain letters, numbers, hyphens, underscores".into()));
    }

    // Check username availability
    if crate::db::users::UserRow::find_by_username(pool, username).await?.is_some() {
        return Err(AppError::Conflict("Username already taken".into()));
    }

    // Create user with a random password (not usable for login — OAuth-only account)
    let random_password = Uuid::new_v4().to_string();
    let password_hash = crate::auth::hash_password(&random_password)?;

    // Invite gate at the creation chokepoint — every OAuth signup path
    // funnels through here (callback + oauth-complete).
    if require_invite {
        if invite_code.is_empty() {
            return Err(AppError::BadRequest("Invite code required".into()));
        }
        if !crate::db::invite_codes::InviteCodeRow::is_valid(pool, invite_code).await? {
            return Err(AppError::BadRequest("Invalid or expired invite code".into()));
        }
    }
    let user = crate::db::users::UserRow::create_active(pool, username, "", &password_hash, public_key).await?;
    if require_invite && !invite_code.is_empty() {
        let _ = crate::db::invite_codes::InviteCodeRow::validate_and_consume(pool, invite_code, user.id).await;
    }

    // Publish the chosen username as a live AT Protocol handle (did:plc) so it
    // resolves on the atmosphere (.well-known/atproto-did) — same as email
    // signup (api/auth.rs). Gated per the identity matrix (owner ruling
    // 2026-11-21): a Bluesky signup's ONE cross-protocol AT identity is its
    // linked account's did:plc (identity spec) — minting a second native
    // did:plc + PDS repo here would duplicate the owner's AT slot and shadow
    // their real identity. Non-fatal: a failed issuance never blocks signup.
    if mints_native_at_for(&claims.provider) {
        match crate::pds::account::PdsAccount::create(pool, username, domain, Some(user.id), plc_base).await {
            Ok(account) => {
                tracing::info!("[OAUTH] Created PDS account: did={} handle={}", account.did, account.handle);
            }
            Err(e) => {
                tracing::warn!("[OAUTH] PDS account creation failed (user still created): {}", e);
            }
        }
    }

    // Link the OAuth provider
    let display_name = claims.metadata.get("display_name")
        .and_then(|v| v.as_str())
        .unwrap_or(username);

    let linked = crate::db::accounts::LinkedAccountRow::create(
        pool,
        user.id,
        &claims.provider,
        &claims.external_id,
        display_name,
        &claims.access_token,
        claims.refresh_token.as_deref(),
        None,
        claims.dpop_private_key.as_deref(),
        claims.scope.as_deref(),
        &claims.metadata,
    )
    .await?;

    Ok((user, linked))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Identity-matrix gate: a Bluesky signup never mints a native did:plc
    /// (its linked account is its one AT identity); every other provider
    /// keeps the mint.
    #[test]
    fn native_at_mint_is_bluesky_gated() {
        assert!(!mints_native_at_for("bluesky"), "bluesky signups must NOT mint a native did:plc");
        assert!(mints_native_at_for("mastodon"), "mastodon signups KEEP the existing native mint");
        assert!(mints_native_at_for("email"), "email signups KEEP the dual mint");
    }

    /// Task 1.3 acceptance (chokepoint half): `consume_temp_token` for a
    /// Mastodon signup stores the home-actor reference + granted scope on the
    /// linked row and mints NO local AP actor (no `ap_actor_id`, no RSA key).
    #[tokio::test]
    async fn mastodon_signup_records_home_actor_and_mints_nothing() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        let suffix = crate::ap::testutil::unique();
        let token = create_temp_token(
            "test-secret",
            "mastodon",
            &format!("ctt_{suffix}@piaille.fr"),
            "tok-abc",
            None,
            None,
            Some("read write:favourites".to_string()),
            false,
            serde_json::json!({
                "instance": "piaille.fr",
                "display_name": "CTT",
                "actor_url": format!("https://piaille.fr/@ctt_{suffix}"),
            }),
        )
        .expect("temp token");

        // Mint points at a closed port: this test's subject is the link row +
        // the no-AP-actor gate, and mint failure is non-fatal by design — a
        // real directory call here would write a public did:plc per test run.
        let (user, linked) = consume_temp_token(
            &pool,
            &token,
            &format!("ctt_{suffix}"),
            "pk",
            "test-secret",
            false,
            "",
            "bytescape.test",
            "http://127.0.0.1:9",
        )
        .await
        .expect("consume");

        assert_eq!(linked.provider, "mastodon");
        assert_eq!(linked.scope.as_deref(), Some("read write:favourites"), "granted scope recorded");
        assert_eq!(
            linked.metadata.get("actor_url").and_then(|v| v.as_str()),
            Some(format!("https://piaille.fr/@ctt_{suffix}").as_str()),
            "home-actor reference recorded at link time"
        );
        assert!(user.ap_actor_id.is_none(), "no minted AP actor for a mastodon signup");
        assert!(user.ap_private_key_pem.is_none(), "no minted RSA key for a mastodon signup");

        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(user.id)
            .execute(&pool)
            .await;
    }

    /// Add-account regression (invite gate): a temp token minted with
    /// `invite_bypass` clears the gate, while the byte-identical public flow
    /// still dies at it — same username, secret, invite code and require flag;
    /// only the flag differs, so a pass here can only come from the bypass.
    #[tokio::test]
    async fn invite_bypass_clears_gate_only_for_add_account_flows() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else {
            return;
        };
        let suffix = crate::ap::testutil::unique().to_lowercase();
        let username = format!("addac_{suffix}");
        let did = format!("did:plc:{}", suffix);
        async fn consume_one(
            pool: &sqlx::PgPool,
            token: &str,
            username: &str,
        ) -> Result<(crate::db::users::UserRow, crate::db::accounts::LinkedAccountRow), AppError>
        {
            consume_temp_token(
                pool,
                token,
                username,
                "pk",
                "test-secret",
                true, // invite gate ON — prod configuration
                "",   // popup add-account flows never send a code
                "bytescape.test",
                "http://127.0.0.1:9",
            )
            .await
        }
        let mint = |invite_bypass: bool| {
            create_temp_token(
                "test-secret",
                "bluesky",
                &did,
                "tok",
                None,
                None,
                None,
                invite_bypass,
                serde_json::json!({
                    "did": did.as_str(),
                    "handle": format!("{suffix}.bsky.social"),
                    "display_name": format!("{suffix}.bsky.social"),
                }),
            )
            .expect("temp token")
        };

        // Public signup: the gate holds (invite code required).
        let gated = consume_one(&pool, &mint(false), &username).await;
        assert!(gated.is_err(), "the public flow must still require an invite code");

        // Add-account: the signed bypass flag creates the separate account.
        let (user, linked) = consume_one(&pool, &mint(true), &username)
            .await
            .expect("bypassed add-account signup must clear the invite gate");
        assert_eq!(linked.provider, "bluesky");
        assert_eq!(linked.external_id, did, "identity linked to the new account");

        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(user.id)
            .execute(&pool)
            .await;
    }

    /// Ghost native-AT regression (owner identity matrix 2026-11-21): a
    /// Bluesky signup takes the FIXED path end-to-end — `consume_temp_token`
    /// creates the user + linked row, then the boot backfill (the 051
    /// statement, re-run here exactly as every boot does) must NOT
    /// plant a native `{atproto, bytescape}` posting identity row — while
    /// `issue_actor_for_user` still mints the AP actor. Ruling: bluesky
    /// signup -> linked AT + native AP actor, NO native AT. The ungated 051
    /// SELECT used to plant a ghost {atproto, bytescape, NULL} row the boot
    /// after signup (no pds row backs it), which made ComposerModal default
    /// to the native target and take create.rs's non-federating warn path.
    #[tokio::test]
    async fn bluesky_signup_gets_no_native_at_row_but_mints_ap_actor() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else {
            return;
        };
        crate::ap::testutil::enable_ap_flags();
        let Some(state) = crate::ap::testutil::test_state(&pool) else {
            return;
        };
        let suffix = crate::ap::testutil::unique();

        let did = format!("did:plc:{suffix}");
        let token = create_temp_token(
            "test-secret",
            "bluesky",
            &did,
            "tok-abc",
            None,
            None,
            None,
            false,
            serde_json::json!({
                "did": did.as_str(),
                "handle": format!("ghg_{suffix}.bsky.social"),
                "display_name": format!("ghg_{suffix}"),
            }),
        )
        .expect("temp token");
        let (user, linked) = consume_temp_token(
            &pool,
            &token,
            &format!("ghg_{suffix}"),
            "pk",
            "test-secret",
            false,
            "",
            "bytescape.test",
            "http://127.0.0.1:9",
        )
        .await
        .expect("consume");
        assert_eq!(linked.provider, "bluesky");

        let rows = crate::db::posting_identities::PostingIdentityRow::find_by_user(&pool, user.id)
            .await
            .expect("identities after signup");
        assert!(
            !rows.iter().any(|pi| pi.protocol == "atproto"),
            "signup itself must create no native AT posting identity row"
        );

        // The fixed boot backfill: re-run exactly the 051 statement - the step
        // that used to plant the ghost row on the boot after every Bluesky
        // signup. Deliberately NOT run_migrations(): re-executing the whole
        // batch's DDL mid-suite races other tests' cached plans.
        sqlx::raw_sql(crate::db::MIGRATIONS_051)
            .execute(&pool)
            .await
            .expect("rerun gated 051 backfill");
        let rows = crate::db::posting_identities::PostingIdentityRow::find_by_user(&pool, user.id)
            .await
            .expect("identities after backfill");
        assert!(
            !rows.iter().any(|pi| pi.protocol == "atproto"),
            "the gated 051 backfill must not plant a native AT row for a bluesky-linked user with no pds row"
        );

        crate::ap::issue::issue_actor_for_user(&state, user.id)
            .await
            .expect("mint AP actor for bluesky signup");
        let fresh = crate::db::users::UserRow::find_by_id(&pool, user.id)
            .await
            .expect("reload")
            .expect("row");
        assert!(fresh.ap_actor_id.is_some(), "bluesky signup DOES get an AP actor");
        assert!(fresh.ap_enabled, "AP actor enabled");

        let rows = crate::db::posting_identities::PostingIdentityRow::find_by_user(&pool, user.id)
            .await
            .expect("identities after issuance");
        assert!(
            !rows.iter().any(|pi| pi.protocol == "atproto"),
            "actor issuance must not create a native AT row either"
        );

        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(user.id)
            .execute(&pool)
            .await;
    }
}

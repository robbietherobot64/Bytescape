//! AP actor issuance — mint (or reclaim) a dual-protocol actor for an account.
//!
//! Issuance is idempotent and reclaim-safe:
//! - Generates an RSA keypair (if the account has none) and stores it encrypted.
//! - Sets the canonical actor id `https://{domain}/@{username}` (the reclaim id),
//!   inbox, and outbox.
//! - Marks the account `ap_enabled`, so the actor document + WebFinger serve it.
//!
//! Reclaim: for an account whose handle already existed as a fediverse ghost
//! actor (e.g. `@lovingisliving@bytescape.social`), issuing at the same canonical
//! id + serving the alias redirects reconciles the remote cache to this actor.

use axum::{
    extract::State,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json};
use uuid::Uuid;

use crate::ap::keys;
use crate::db::users::UserRow;
use crate::AppState;

/// Result of a successful issuance.
#[derive(Debug)]
pub struct IssuedActor {
    pub actor_id: String,
    pub reclaimed: bool,
}

/// Mint or reclaim the AP actor for a user. Idempotent: re-running for an
/// already-issued account keeps its existing keys and id (returns
/// `reclaimed = false` only on first issuance of a handle that had no actor).
pub async fn issue_actor_for_user(
    state: &AppState,
    user_id: uuid::Uuid,
) -> Result<IssuedActor, String> {
    // "Issue actors only for accounts without an existing AP identity"
    // (actors/spec.md, realignment 2026-11-14): a Mastodon signup brings its
    // home-instance actor — minting one here would recreate the second
    // dereferenceable person this change exists to kill. Guarded chokepoint:
    // signup issuance (email/OAuth, oauth_complete) and ghost reclaim funnel
    // through here; `provision_ap_actor` deliberately bypasses it instead
    // (VOTE-001: an AP action must be authored by a verifiable local actor,
    // so provisioning mints even for a home-instance identity — display
    // identity still prefers the home actor; only federation emission uses
    // the minted one).
    if crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await
        .map_err(|e| format!("db: {e}"))?
        .iter()
        .any(|la| la.provider == "mastodon")
    {
        return Err("account acts as its home-instance actor (mastodon signup) — no local AP actor is minted".into());
    }
    issue_actor_inner(state, user_id).await
}

/// Guard-bypassing issuance for `provision_ap_actor` (VOTE-001): vote,
/// comment, and reaction-repair provisioning mints unconditionally — the
/// federation emission is signed with this deployment's key regardless of
/// signup type. Signup-time issuance keeps the guard above.
pub(crate) async fn issue_actor_for_provision(
    state: &AppState,
    user_id: uuid::Uuid,
) -> Result<IssuedActor, String> {
    issue_actor_inner(state, user_id).await
}

async fn issue_actor_inner(
    state: &AppState,
    user_id: uuid::Uuid,
) -> Result<IssuedActor, String> {
    let user = UserRow::find_by_id(&state.db, user_id)
        .await
        .map_err(|e| format!("db: {e}"))?
        .ok_or_else(|| "user not found".to_string())?;

    let domain = &state.config.domain;
    let actor_id = crate::ap::actor::canonical_actor_url(domain, &user.username);
    let inbox = format!("{}/inbox", actor_id);
    let outbox = format!("{}/outbox", actor_id);

    // Reuse an existing keypair; generate only if absent (idempotent reclaim
    // must not rotate keys — a key change breaks delivery continuity).
    let (private_pem, public_pem) = match (user.ap_private_key_pem.clone(), user.ap_public_key_pem.clone()) {
        (Some(enc_priv), Some(pub_pem)) => {
            let priv_pem = keys::private_key_pem(&enc_priv, &state.config.jwt_secret)?;
            (priv_pem, pub_pem)
        }
        _ => {
            let kp = keys::generate_keypair()?;
            let enc_priv = keys::encrypt_private_key(&kp.private_pem, &state.config.jwt_secret)?;
            (enc_priv, kp.public_pem)
        }
    };

    // Persist: if the account already carried an actor id (any form), this is a
    // reclaim/refresh; if not, it's a first issuance.
    let reclaimed = user.ap_actor_id.is_some() || user.ap_enabled;

    UserRow::set_ap_actor(
        &state.db,
        user_id,
        &actor_id,
        &inbox,
        &outbox,
        &private_pem,
        &public_pem,
    )
    .await
    .map_err(|e| format!("db: {e}"))?;

    // Regression 2026-11-21 (test.bytescape.social): a retired actor's registry
    // row persists forever by design (retire.rs drain — the id keeps answering a
    // Tombstone), and the serving paths (actor.rs / webfinger.rs) check it before
    // live users — so a later account re-minting the same canonical id was
    // permanently shadowed: live user row, Tombstone actor doc, WebFinger 404.
    // Release the row when its owning account no longer exists (hard delete, or
    // soft-deleted at release time) — the tombstone exists to keep a DEAD
    // federation identity answering, never to shadow a live account's freshly
    // minted one; mirrors the `DELETE FROM retired_ap_actors` reclaim precedent
    // in api/accounts.rs and ap/actor.rs tests. `r.username = $2` also catches a
    // stale row minted under an older canonical id shape for the same handle.
    // Rows owned by a live user are kept (supersession: the registry wins
    // serving by design). Released rows' staged, user-less activity rows are
    // purged too (their delivery queue rows cascade).
    let released: i64 = sqlx::query_scalar(
        "WITH released AS (DELETE FROM retired_ap_actors r WHERE (r.actor_id = $1 OR r.username = $2) AND (r.user_id IS NULL OR NOT EXISTS (SELECT 1 FROM users u WHERE u.id = r.user_id AND u.deleted_at IS NULL)) RETURNING r.actor_id) SELECT count(*)::bigint FROM released",
    )
    .bind(&actor_id)
    .bind(&user.username)
    .fetch_one(&state.db)
    .await
    .map_err(|e| format!("db: {e}"))?;
    if released > 0 {
        sqlx::query("DELETE FROM ap_activities WHERE actor_id = $1 AND user_id IS NULL")
            .bind(&actor_id)
            .execute(&state.db)
            .await
            .map_err(|e| format!("db: {e}"))?;
        tracing::info!(
            "[AP] released {released} stale retirement registry row(s) for {actor_id}"
        );
    }

    Ok(IssuedActor { actor_id, reclaimed })
}

/// "This user's AP identity" per provider (design.md Decision 3, realignment
/// 2026-11-14): a Mastodon signup's identity IS its home-instance actor (the
/// canonical actor URL recorded at link time); Bluesky/email signups' identity
/// is their minted actor, once issued (`None` before issuance — never invent
/// an identity URL that serves nothing).
pub async fn ap_identity_for_user(
    db: &sqlx::PgPool,
    domain: &str,
    user: &UserRow,
) -> Option<String> {
    if let Ok(links) = crate::db::accounts::LinkedAccountRow::find_by_user(db, user.id).await {
        if let Some(home) = links.iter().find(|la| la.provider == "mastodon") {
            if let Some(url) = home
                .metadata
                .get("actor_url")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
            {
                return Some(url.to_string());
            }
            // No recorded URL (older link): derive the canonical home actor
            // URL from the `user@instance` identity.
            let instance = home.metadata.get("instance").and_then(|v| v.as_str())?;
            let handle = home.external_id.split('@').next().filter(|s| !s.is_empty())?;
            return Some(format!("https://{}/@{}", instance, handle));
        }
    }
    user.ap_actor_id.clone().or_else(|| {
        user.ap_enabled
            .then(|| crate::ap::actor::canonical_actor_url(domain, &user.username))
    })
}

/// Ensure the reclaimed ghost-actor accounts (e.g. `lovingisliving`) are issued
/// at their canonical id. Called on startup when `AP_ACTORS_ENABLED` is true, so
/// a known handle's ghost is reconciled to a live, controlled actor.
///
/// `handles` is the list of legacy handles to reclaim. Returns the handles that
/// were issued (whether newly or refreshed).
pub async fn reclaim_ghost_handles(
    state: &AppState,
    handles: &[String],
) -> Result<Vec<String>, String> {
    let mut issued = Vec::new();
    for handle in handles {
        match UserRow::find_by_username(&state.db, handle).await {
            Ok(Some(user)) => match issue_actor_for_user(state, user.id).await {
                Ok(_) => issued.push(handle.clone()),
                // A Mastodon-signup handle deliberately has no local actor
                // (realignment) — skip it, don't fail the whole reclaim batch.
                Err(e) if e.contains("home-instance actor") => {
                    tracing::info!("[AP] reclaim skip for {handle}: {e}");
                }
                Err(e) => return Err(e),
            },
            Ok(None) => {
                tracing::warn!("[AP] reclaim: no local user for handle {handle}; skipping");
            }
            Err(e) => return Err(format!("db looking up {handle}: {e}")),
        }
    }
    Ok(issued)
}

/// POST/GET /api/ap/issue — self-serve issuance: the signed-in user mints (or
/// reclaims) their own AP actor. Returns the canonical actor id.
pub async fn issue_self(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, crate::error::AppError> {
    if !crate::ap::ap_actors_enabled() {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let issued = issue_actor_for_user(&state, user_id)
        .await
        .map_err(crate::error::AppError::Internal)?;

    Ok(Json(serde_json::json!({
        "actor_id": issued.actor_id,
        "reclaimed": issued.reclaimed,
    }))
    .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ap::testutil::{connect_pool, enable_ap_flags, test_state, unique};

    /// Actors/spec.md "Mastodon sign-up requests issuance" + tasks.md 1.3/1.4:
    /// a Mastodon-signed-up user never gets a local AP actor (issuance refuses
    /// at the single chokepoint), its AP identity resolves to the HOME actor,
    /// while email signups keep minting (unchanged spec for them).
    #[tokio::test]
    async fn mastodon_signup_gets_no_local_actor() {
        enable_ap_flags();
        let Some(pool) = connect_pool().await else { return };
        let Some(state) = test_state(&pool) else { return };

        let username = format!("iss_{}", unique());
        let user = crate::db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create user");
        crate::db::accounts::LinkedAccountRow::create(
            &pool,
            user.id,
            "mastodon",
            &format!("{username}@piaille.fr"),
            &username,
            "tok",
            None,
            None,
            None,
            Some("read write:favourites"),
            &serde_json::json!({
                "instance": "piaille.fr",
                "actor_url": format!("https://piaille.fr/@{username}"),
            }),
        )
        .await
        .expect("link mastodon");

        let err = issue_actor_for_user(&state, user.id)
            .await
            .expect_err("mint must refuse for a mastodon signup");
        assert!(err.contains("home-instance actor"), "refusal names the reason: {err}");

        let fresh = crate::db::users::UserRow::find_by_id(&pool, user.id)
            .await
            .expect("reload")
            .expect("row");
        assert!(!fresh.ap_enabled, "no AP actor was minted");
        assert!(fresh.ap_actor_id.is_none(), "no actor id was minted");
        assert!(fresh.ap_private_key_pem.is_none(), "no RSA key was minted");

        // Task 1.4: "this user's AP identity" is the home-instance actor.
        let identity = ap_identity_for_user(&pool, "bytescape.test", &fresh).await;
        assert_eq!(
            identity.as_deref(),
            Some(format!("https://piaille.fr/@{username}").as_str()),
        );

        // Email signup (no pre-existing AP identity) keeps its minted actor.
        let email_name = format!("iss_{}", unique());
        let email_user = crate::db::users::UserRow::create_active(&pool, &email_name, "", "x", "x")
            .await
            .expect("create email user");
        issue_actor_for_user(&state, email_user.id)
            .await
            .expect("mint for email signup");
        let minted = crate::db::users::UserRow::find_by_id(&pool, email_user.id)
            .await
            .expect("reload")
            .expect("row");
        assert!(minted.ap_enabled && minted.ap_actor_id.is_some());
        let minted_identity = ap_identity_for_user(&pool, &state.config.domain, &minted).await;
        assert_eq!(minted_identity, minted.ap_actor_id, "bluesky/email identity is the minted actor");

        // Task 1.4, third provider: a Bluesky signup's identity is ALSO the
        // minted actor (their real bsky presence lives on the AT side; the
        // minted actor is their fediverse identity).
        let sky_name = format!("iss_{}", unique());
        let sky_user = crate::db::users::UserRow::create_active(&pool, &sky_name, "", "x", "x")
            .await
            .expect("create bluesky user");
        // Unique DID per run: migration 116 enforces ONE account per external
        // identity globally, so a hardcoded fixture DID would collide with
        // leftovers from earlier runs.
        let sky_did = format!("did:plc:iss{}", unique().to_lowercase());
        crate::db::accounts::LinkedAccountRow::create(
            &pool,
            sky_user.id,
            "bluesky",
            &sky_did,
            &sky_name,
            "tok",
            None,
            None,
            None,
            None,
            &serde_json::json!({ "did": sky_did.as_str() }),
        )
        .await
        .expect("link bluesky");
        issue_actor_for_user(&state, sky_user.id)
            .await
            .expect("mint for bluesky signup");
        let sky = crate::db::users::UserRow::find_by_id(&pool, sky_user.id)
            .await
            .expect("reload")
            .expect("row");
        let sky_identity = ap_identity_for_user(&pool, &state.config.domain, &sky).await;
        assert_eq!(sky_identity, sky.ap_actor_id, "bluesky identity is the minted actor");

        for uid in [user.id, email_user.id, sky_user.id] {
            let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(uid).execute(&pool).await;
        }
    }

    /// Regression 2026-11-21 (test.bytescape.social): delete-account → drain →
    /// re-signup of the same handle must mint a LIVE actor. The retirement
    /// registry row from the old account persists by design (Tombstone for the
    /// dead identity) but must be released when the same canonical id is
    /// re-minted — otherwise the new account is shadowed forever: Tombstone
    /// actor doc + WebFinger 404 despite a live, ap_enabled user row.
    #[tokio::test]
    async fn remint_same_username_releases_stale_retirement_registry() {
        let _due = crate::ap::testutil::due_rows_lock().lock().await;
        enable_ap_flags();
        let Some(pool) = connect_pool().await else { return };
        let Some(state) = test_state(&pool) else { return };

        let username = format!("iss_{}", unique());

        // Old account: mint, stage retirement, drain until finalized.
        let old = crate::db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("old user");
        let old_issued = issue_actor_for_user(&state, old.id).await.expect("mint original");
        crate::ap::retire::stage_actor_retirement(&pool, old.id)
            .await
            .expect("stage retirement");
        for _ in 0..5 {
            if crate::ap::retire::drain_once(&pool).await.expect("drain pass") == 0 {
                break;
            }
        }
        let (drained,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM retired_ap_actors WHERE actor_id = $1 AND drained_at IS NOT NULL",
        )
        .bind(&old_issued.actor_id)
        .fetch_one(&pool)
        .await
        .expect("drained row");
        assert_eq!(drained, 1, "retirement finalized before the account dies");

        // Owner hard-deletes the account; the registry row deliberately
        // survives (no FK) so the id keeps answering a Tombstone — for as long
        // as nobody legitimately re-mints the handle.
        sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(old.id)
            .execute(&pool)
            .await
            .expect("hard delete");
        let (rows,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM retired_ap_actors WHERE actor_id = $1",
        )
        .bind(&old_issued.actor_id)
        .fetch_one(&pool)
        .await
        .expect("registry survives the account");
        assert_eq!(rows, 1, "registry row outlives the account by design");

        // Re-signup with the same handle: the mint releases the stale row.
        let new = crate::db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("re-signup");
        let issued = issue_actor_for_user(&state, new.id).await.expect("mint for re-signup");
        assert_eq!(issued.actor_id, old_issued.actor_id, "same canonical id re-minted");
        let (rows,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM retired_ap_actors WHERE actor_id = $1 OR username = $2",
        )
        .bind(&issued.actor_id)
        .bind(&username)
        .fetch_one(&pool)
        .await
        .expect("registry after re-mint");
        assert_eq!(rows, 0, "stale retirement registry row released on re-mint");

        // Serving: the new account's actor serves live — Person, not Tombstone.
        let app = crate::ap::testutil::ap_router(state.clone());
        let req = axum::http::Request::builder()
            .method("GET")
            .uri(format!("/@{}", username))
            .body(axum::body::Body::empty())
            .expect("actor request");
        let resp = tower::ServiceExt::oneshot(app, req).await.expect("oneshot");
        assert_eq!(resp.status().as_u16(), 200, "re-minted actor doc serves");
        let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024).await.expect("body");
        let doc: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
        assert_eq!(doc["type"], serde_json::json!("Person"), "live Person, not a Tombstone");

        // WebFinger resolves the re-used handle again (was 404 while shadowed).
        let app = crate::ap::testutil::ap_router(state.clone());
        let req = axum::http::Request::builder()
            .method("GET")
            .uri(format!(
                "/.well-known/webfinger?resource=acct:{}@{}",
                username, state.config.domain
            ))
            .body(axum::body::Body::empty())
            .expect("webfinger request");
        let resp = tower::ServiceExt::oneshot(app, req).await.expect("oneshot");
        assert_eq!(resp.status().as_u16(), 200, "WebFinger resolves the re-used handle");

        // Cleanup.
        let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(new.id).execute(&pool).await;
        let _ = sqlx::query("DELETE FROM retired_ap_actors WHERE actor_id = $1")
            .bind(&issued.actor_id)
            .execute(&pool)
            .await;
    }
}

/// Extract the authenticated user's id from a Bearer JWT (same convention as
/// `api::profile::extract_user_id`).
fn extract_user_id(headers: &HeaderMap, secret: &str) -> Result<Uuid, crate::error::AppError> {
    let auth = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| crate::error::AppError::Auth("Missing bearer token".into()))?;
    let claims = crate::auth::validate_token(auth, secret)?;
    Uuid::parse_str(&claims.sub)
        .map_err(|_| crate::error::AppError::Auth("Invalid user id in token".into()))
}

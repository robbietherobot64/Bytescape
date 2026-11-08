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
            let priv_pem = keys::decrypt_private_key(&enc_priv, &state.config.jwt_secret)?;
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

    Ok(IssuedActor { actor_id, reclaimed })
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
            Ok(Some(user)) => {
                issue_actor_for_user(state, user.id).await?;
                issued.push(handle.clone());
            }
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

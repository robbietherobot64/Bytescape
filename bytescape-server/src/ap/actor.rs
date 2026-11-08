//! ActivityPub actor documents + canonical/alias id reconciliation.
//!
//! Reclaim strategy: the canonical actor id is `https://{domain}/@{username}`.
//! The alias forms `/users/{username}` and `/actors/{username}` **301-redirect**
//! to the canonical `/@{username}`. Whichever id the fediverse already cached
//! for a re-issued (reclaimed) identity, a remote server re-fetching is
//! reconciled to the one canonical actor — so reclaim succeeds regardless of the
//! cached form. `alsoKnownAs` lists the aliases for explicitness.
//!
//! All handlers bail (404) unless `AP_ACTORS_ENABLED`.

use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::{IntoResponse, Redirect, Response},
    Json,
};
use serde_json::{json, Value};

use super::ap_actors_enabled;
use crate::db::users::UserRow;
use crate::AppState;

/// Canonical actor URL for a username on this domain.
pub fn canonical_actor_url(domain: &str, username: &str) -> String {
    format!("https://{}/@{}", domain, username)
}

/// The alias actor-id forms that must reconcile to the canonical id.
pub fn alias_actor_urls(domain: &str, username: &str) -> Vec<String> {
    vec![
        format!("https://{}/users/{}", domain, username),
        format!("https://{}/actors/{}", domain, username),
    ]
}

/// GET /@{username} — the ActivityPub actor document.
pub async fn actor_document(
    State(state): State<AppState>,
    Path(username): Path<String>,
) -> Result<Response, crate::error::AppError> {
    if !ap_actors_enabled() {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }

    let user = UserRow::find_ap_enabled_by_username(&state.db, &username)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("db: {e}")))?
        .ok_or_else(|| crate::error::AppError::NotFound("no such actor".into()))?;

    // The persisted actor id is authoritative (handles reclaim of an id that may
    // differ from the freshly-derived canonical form).
    let actor_id = user
        .ap_actor_id
        .clone()
        .unwrap_or_else(|| canonical_actor_url(&state.config.domain, &user.username));

    let doc: Value = json!({
        "@context": [
            "https://www.w3.org/ns/activitystreams",
            "https://w3id.org/security/v1",
        ],
        "id": actor_id,
        "type": "Person",
        "preferredUsername": user.username,
        "name": user.display_name,
        "summary": user.bio,
        "url": actor_id,
        "inbox": user.ap_inbox.clone().unwrap_or_else(|| format!("{}/inbox", actor_id)),
        "outbox": user.ap_outbox.clone().unwrap_or_else(|| format!("{}/outbox", actor_id)),
        "followers": format!("{}/followers", actor_id),
        "following": format!("{}/following", actor_id),
        "alsoKnownAs": alias_actor_urls(&state.config.domain, &user.username),
        "publicKey": {
            "id": format!("{}#main-key", actor_id),
            "owner": actor_id,
            "publicKeyPem": user.ap_public_key_pem.clone().unwrap_or_default(),
        },
        "icon": user.avatar_url.as_ref().map(|u| json!({
            "type": "Image",
            "url": u,
        })),
        "image": user.header_url.as_ref().map(|u| json!({
            "type": "Image",
            "url": u,
        })),
    });

    Ok(([(header::CONTENT_TYPE, "application/activity+json")], Json(doc)).into_response())
}

/// GET /users/{username} and /actors/{username} — 301 to the canonical `/@{username}`.
/// This is the reclaim reconciliation: every cached alias id resolves to one actor.
pub async fn alias_redirect(
    State(state): State<AppState>,
    Path(username): Path<String>,
) -> Result<Response, crate::error::AppError> {
    if !ap_actors_enabled() {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    // Only redirect if this account actually serves an AP actor — don't promote
    // non-actor handles to a canonical actor that would 404.
    let exists = UserRow::find_ap_enabled_by_username(&state.db, &username)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("db: {e}")))?
        .is_some();
    if !exists {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }

    Ok(Redirect::permanent(&canonical_actor_url(&state.config.domain, &username)).into_response())
}

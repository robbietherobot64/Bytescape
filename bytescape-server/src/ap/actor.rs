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

/// The `alsoKnownAs` list for an AP actor document (task 3.4): the alias actor
/// forms plus the account's AT Protocol identity (`at://did:web:…` for a native
/// Bytescape account), so one person resolves across both protocols. The AT id
/// is derived as `at://did:web:{username}.{domain}` — the identity a native
/// account's PDS minted at signup.
pub fn actor_also_known_as(domain: &str, username: &str) -> Vec<String> {
    let mut aliases = alias_actor_urls(domain, username);
    aliases.push(format!("at://did:web:{}.{}", username, domain));
    aliases
}

/// GET /@{username} — the ActivityPub actor document.
pub async fn actor_document(
    State(state): State<AppState>,
    Path(username): Path<String>,
) -> Result<Response, crate::error::AppError> {
    if !ap_actors_enabled() {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }

    // Retirement registry first (add-identity-realignment): a superseded or
    // deleted actor's id keeps answering — its PUBLIC key document while the
    // retraction drain runs (remote signature verification fetches the signing
    // actor's key and would otherwise drop the Undo/Delete), a Tombstone after.
    if let Some(retired) = crate::ap::retire::load_retired_actor_by_username(&state.db, &username).await
    {
        let doc = crate::ap::retire::retired_actor_document(&retired);
        return Ok(([(header::CONTENT_TYPE, "application/activity+json")], Json(doc)).into_response());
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
        "alsoKnownAs": actor_also_known_as(&state.config.domain, &user.username),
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

/// GET /@{username}/activities/{rest} — dereferenceable activity ids. Serves
/// the stored `ap_activities.payload` verbatim with `application/activity+json`
/// so remote servers can resolve activity references (Undo originals). Unknown
/// activity or a URL not owned by the named actor → 404.
pub async fn activity_document(
    State(state): State<AppState>,
    Path((username, rest)): Path<(String, String)>,
) -> Result<Response, crate::error::AppError> {
    if !ap_actors_enabled() {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    // Retired actor first (add-identity-realignment): published activity URLs
    // stay dereferenceable after retirement for retraction processing — even
    // after the owning account row is gone (the registry knows the actor id).
    let actor_id = match crate::ap::retire::load_retired_actor_by_username(&state.db, &username).await
    {
        Some(retired) => retired.actor_id,
        None => {
            let user = UserRow::find_ap_enabled_by_username(&state.db, &username)
                .await
                .map_err(|e| crate::error::AppError::Internal(format!("db: {e}")))?
                .ok_or_else(|| crate::error::AppError::NotFound("no such actor".into()))?;
            user.ap_actor_id
                .clone()
                .unwrap_or_else(|| canonical_actor_url(&state.config.domain, &user.username))
        }
    };
    let activity_id = format!("{}/activities/{}", actor_id.trim_end_matches('/'), rest);

    let payload: Option<(Value,)> =
        sqlx::query_as("SELECT payload FROM ap_activities WHERE id = $1")
            .bind(&activity_id)
            .fetch_optional(&state.db)
            .await
            .map_err(|e| crate::error::AppError::Internal(format!("db: {e}")))?;
    let Some((payload,)) = payload else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };

    Ok(([(header::CONTENT_TYPE, "application/activity+json")], Json(payload)).into_response())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ap::testutil::{ap_router, connect_pool, enable_ap_flags, make_local_actor, test_state};

    /// Task 3.4 acceptance: the actor doc's `alsoKnownAs` lists the AT identity
    /// (`at://did:web:…`) alongside the alias actor forms, so one person
    /// resolves across both protocols.
    #[test]
    fn also_known_as_includes_at_identity() {
        let aka = actor_also_known_as("bytescape.social", "alice");
        assert!(
            aka.contains(&"at://did:web:alice.bytescape.social".to_string()),
            "alsoKnownAs must carry the AT identity: {aka:?}"
        );
        assert!(aka.contains(&"https://bytescape.social/users/alice".to_string()));
        assert!(aka.contains(&"https://bytescape.social/actors/alice".to_string()));
    }

    /// Activity ids must be dereferenceable: GET /@{username}/activities/{rest}
    /// returns the stored payload verbatim (application/activity+json), and an
    /// unknown activity is a 404 — remote servers resolve Undo originals here.
    #[tokio::test]
    async fn activity_url_serves_stored_payload_or_404() {
        enable_ap_flags();
        let Some(pool) = connect_pool().await else { return };
        let Some(state) = test_state(&pool) else { return };
        let la = make_local_actor(&pool, "bytescape.test").await;
        let suffix = crate::ap::testutil::unique();

        let rest = format!("like-{suffix}");
        let activity_id = format!("{}/activities/{}", la.actor_id, rest);
        let payload = serde_json::json!({
            "@context": "https://www.w3.org/ns/activitystreams",
            "id": activity_id,
            "type": "Like",
            "actor": la.actor_id,
            "object": format!("https://remote.test/users/z/statuses/{suffix}"),
        });
        sqlx::query(
            "INSERT INTO ap_activities (id, actor_id, activity_type, object_id, direction, payload) \
             VALUES ($1, $2, 'Like', $3, 'out', $4)",
        )
        .bind(&activity_id)
        .bind(&la.actor_id)
        .bind(format!("https://remote.test/users/z/statuses/{suffix}"))
        .bind(&payload)
        .execute(&pool)
        .await
        .expect("seed activity");

        let app = crate::ap::testutil::ap_router(state.clone());
        let req = axum::http::Request::builder()
            .method("GET")
            .uri(format!("/@{}/activities/{}", la.username, rest))
            .body(axum::body::Body::empty())
            .expect("activity request");
        let resp = tower::ServiceExt::oneshot(app, req).await.expect("oneshot");
        assert_eq!(resp.status().as_u16(), 200, "stored activity must be dereferenceable");
        assert_eq!(
            resp.headers().get("content-type").and_then(|v| v.to_str().ok()),
            Some("application/activity+json"),
        );
        let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024).await.expect("body");
        let doc: Value = serde_json::from_slice(&bytes).expect("body JSON");
        assert_eq!(doc, payload, "GET returns the stored payload verbatim");

        // Unknown activity → 404 (never a partial/stub document).
        let app = crate::ap::testutil::ap_router(state);
        let req = axum::http::Request::builder()
            .method("GET")
            .uri(format!("/@{}/activities/like-missing-{suffix}", la.username))
            .body(axum::body::Body::empty())
            .expect("missing activity request");
        let resp = tower::ServiceExt::oneshot(app, req).await.expect("oneshot");
        assert_eq!(resp.status().as_u16(), 404, "unknown activity id must 404");

        let _ = sqlx::query("DELETE FROM ap_delivery_queue WHERE activity_id = $1")
            .bind(&activity_id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM ap_activities WHERE actor_id = $1")
            .bind(&la.actor_id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(la.user.id)
            .execute(&pool)
            .await;
    }

    /// Task 3.2 acceptance: a retired actor id serves its key document while
    /// the drain runs (remote signature verification window), a Tombstone
    /// afterwards; its handle stops resolving via WebFinger the moment
    /// retirement starts; published activity URLs stay dereferenceable for the
    /// live owner ("available until the retraction is delivered").
    #[tokio::test]
    async fn retired_actor_serving_serves_key_doc_then_tombstone() {
        let _due = crate::ap::testutil::due_rows_lock().lock().await;
        enable_ap_flags();
        let Some(pool) = connect_pool().await else { return };
        let Some(state) = test_state(&pool) else { return };
        let la = make_local_actor(&pool, "bytescape.test").await;
        let suffix = crate::ap::testutil::unique();
        let payload = json!({
            "@context": "https://www.w3.org/ns/activitystreams",
            "id": format!("{}/activities/like-{}", la.actor_id.trim_end_matches('/'), suffix),
            "type": "Like",
            "actor": la.actor_id,
            "object": format!("https://remote.test/users/z/statuses/{suffix}"),
            "to": ["https://remote.test/users/z"],
        });
        sqlx::query(
            "INSERT INTO ap_activities (id, actor_id, activity_type, object_id, direction, payload) \
             VALUES ($1, $2, 'Like', $3, 'out', $4)",
        )
        .bind(payload["id"].as_str().unwrap())
        .bind(&la.actor_id)
        .bind(format!("https://remote.test/users/z/statuses/{suffix}"))
        .bind(&payload)
        .execute(&pool)
        .await
        .expect("seed activity");

        crate::ap::retire::stage_actor_retirement(&pool, la.user.id)
            .await
            .expect("stage");

        // Draining: key-bearing document (the actor is dying but its
        // retractions are in flight — verification fetches publicKey).
        let app = ap_router(state.clone());
        let req = axum::http::Request::builder()
            .method("GET")
            .uri(format!("/@{}", la.username))
            .body(axum::body::Body::empty())
            .expect("actor request");
        let resp = tower::ServiceExt::oneshot(app, req).await.expect("oneshot");
        assert_eq!(resp.status().as_u16(), 200);
        let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024).await.expect("body");
        let doc: Value = serde_json::from_slice(&bytes).expect("JSON");
        assert_eq!(doc["type"], json!("Person"), "draining actor serves a key document");
        assert!(
            doc["publicKey"]["publicKeyPem"].as_str().is_some_and(|p| !p.is_empty()),
            "key document carries the public key for signature verification"
        );

        // WebFinger stops resolving the handle the moment retirement starts.
        let app = ap_router(state.clone());
        let req = axum::http::Request::builder()
            .method("GET")
            .uri(format!(
                "/.well-known/webfinger?resource=acct:{}@{}",
                la.username, state.config.domain
            ))
            .body(axum::body::Body::empty())
            .expect("webfinger request");
        let resp = tower::ServiceExt::oneshot(app, req).await.expect("oneshot");
        assert_eq!(resp.status().as_u16(), 404, "retired handle must not resolve as live");

        // Published activity URLs stay dereferenceable (superseded actor, live
        // owner — payloads outlive retirement for retraction processing).
        let app = ap_router(state.clone());
        let req = axum::http::Request::builder()
            .method("GET")
            .uri(format!("/@{}/activities/like-{}", la.username, suffix))
            .body(axum::body::Body::empty())
            .expect("activity request");
        let resp = tower::ServiceExt::oneshot(app, req).await.expect("oneshot");
        assert_eq!(resp.status().as_u16(), 200, "published activity stays dereferenceable");

        // Drain to completion: the staged Undo has a real queue row (the
        // remote-author fixture resolves its inbox) — emulate the delivery
        // worker's success before each pass so the drain advances through
        // retraction → Delete fan-out → finalize.
        for _ in 0..3 {
            sqlx::query(
                "UPDATE ap_delivery_queue SET status = 'delivered' \
                 WHERE status = 'pending' AND activity_id IN \
                 (SELECT id FROM ap_activities WHERE actor_id = $1)",
            )
            .bind(&la.actor_id)
            .execute(&pool)
            .await
            .expect("deliver staged rows");
            crate::ap::retire::drain_once(&pool).await.expect("drain pass");
        }

        // End state: Tombstone on the actor id, activity URLs still served.
        let app = ap_router(state.clone());
        let req = axum::http::Request::builder()
            .method("GET")
            .uri(format!("/@{}", la.username))
            .body(axum::body::Body::empty())
            .expect("actor request");
        let resp = tower::ServiceExt::oneshot(app, req).await.expect("oneshot");
        assert_eq!(resp.status().as_u16(), 200);
        let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024).await.expect("body");
        let doc: Value = serde_json::from_slice(&bytes).expect("JSON");
        assert_eq!(doc["type"], json!("Tombstone"), "drained actor serves a Tombstone");

        let app = ap_router(state);
        let req = axum::http::Request::builder()
            .method("GET")
            .uri(format!("/@{}/activities/like-{}", la.username, suffix))
            .body(axum::body::Body::empty())
            .expect("activity request");
        let resp = tower::ServiceExt::oneshot(app, req).await.expect("oneshot");
        assert_eq!(resp.status().as_u16(), 200, "superseded payloads kept for the live owner");

        let _ = sqlx::query("DELETE FROM ap_delivery_queue WHERE activity_id IN (SELECT id FROM ap_activities WHERE actor_id = $1)")
            .bind(&la.actor_id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM ap_activities WHERE actor_id = $1")
            .bind(&la.actor_id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM retired_ap_actors WHERE actor_id = $1")
            .bind(&la.actor_id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(la.user.id)
            .execute(&pool)
            .await;
    }
}

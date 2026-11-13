//! ActivityPub outbox (Phase C): `GET /@{username}/outbox`.
//!
//! Serves the actor's public, non-undone OUTBOUND activities as an AS2
//! `OrderedCollection` plus bounded `OrderedCollectionPage`s, newest first.
//! Paging is keyset over `(created_at, id)` — stable order, no duplicated or
//! skipped ids across pages regardless of concurrent inserts.

use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::ap::store::AS_PUBLIC;
use crate::db::users::UserRow;
use crate::error::AppError;
use crate::AppState;

/// Activities per outbox page.
const PAGE_SIZE: i64 = 20;

#[derive(Debug, Deserialize)]
pub struct OutboxQuery {
    /// Absent → the collection document. `first`/`true` → newest page.
    /// `last` → oldest page. Otherwise a keyset cursor from a `next` link.
    pub page: Option<String>,
}

/// GET /@{username}/outbox
pub async fn outbox_handler(
    State(state): State<AppState>,
    Path(username): Path<String>,
    Query(query): Query<OutboxQuery>,
) -> Result<Response, AppError> {
    if !crate::ap::ap_actors_enabled() {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    let user = UserRow::find_ap_enabled_by_username(&state.db, &username)
        .await
        .map_err(|e| AppError::Internal(format!("db: {e}")))?
        .ok_or_else(|| AppError::NotFound("no such actor".into()))?;
    let actor_id = user
        .ap_actor_id
        .clone()
        .unwrap_or_else(|| crate::ap::actor::canonical_actor_url(&state.config.domain, &user.username));
    let outbox_url = format!("{}/outbox", actor_id);

    // Public outbound, live (not undone) activities only.
    let public_filter = "(payload->'to') ? $2 OR (payload->'cc') ? $2";

    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM ap_activities \
         WHERE actor_id = $1 AND direction = 'out' AND undone_at IS NULL AND ({public_filter})"
    ))
    .bind(&actor_id)
    .bind(AS_PUBLIC)
    .fetch_one(&state.db)
    .await
    .map_err(|e| AppError::Internal(format!("db: {e}")))?;

    let Some(token) = query.page else {
        // The collection document: counts + page entry points.
        let doc = json!({
            "@context": "https://www.w3.org/ns/activitystreams",
            "id": outbox_url,
            "type": "OrderedCollection",
            "totalItems": total,
            "first": { "id": format!("{outbox_url}?page=first"), "type": "OrderedCollectionPage" },
            "last": { "id": format!("{outbox_url}?page=last"), "type": "OrderedCollectionPage" },
        });
        return Ok(jsonld(doc));
    };

    // A bounded page.
    let (rows, next_cursor) = match token.as_str() {
        "first" | "true" => {
            let rows = fetch_page(&state, &actor_id, public_filter, None, false).await?;
            rows
        }
        "last" => {
            // Oldest first internally, presented newest-first like every page.
            let (mut rows, _) = fetch_page(&state, &actor_id, public_filter, None, true).await?;
            rows.reverse();
            (rows, None)
        }
        _ => {
            let cursor = decode_cursor(&token)?;
            fetch_page(&state, &actor_id, public_filter, Some(cursor), false).await?
        }
    };

    let mut items: Vec<Value> = Vec::with_capacity(rows.len());
    let mut last: Option<(chrono::DateTime<chrono::Utc>, String)> = None;
    for (id, created_at, payload) in rows {
        last = Some((created_at, id));
        items.push(payload);
    }
    let mut doc = json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": format!("{outbox_url}?page={token}"),
        "type": "OrderedCollectionPage",
        "partOf": outbox_url,
        "orderedItems": items,
    });
    if let Some((ts, id)) = last {
        if next_cursor.is_some() {
            doc["next"] = json!(format!("{outbox_url}?page={}", encode_cursor(ts, &id)));
        }
    }
    Ok(jsonld(doc))
}

/// One page of (id, created_at, payload), newest first, LIMIT+1 to detect
/// continuation. `before` is the exclusive keyset start; `ascending` serves
/// the `last` page (oldest items).
async fn fetch_page(
    state: &AppState,
    actor_id: &str,
    public_filter: &str,
    before: Option<(chrono::DateTime<chrono::Utc>, String)>,
    ascending: bool,
) -> Result<(Vec<(String, chrono::DateTime<chrono::Utc>, Value)>, Option<()>), AppError> {
    let limit = PAGE_SIZE + 1;
    let order = if ascending {
        "created_at ASC, id ASC"
    } else {
        "created_at DESC, id DESC"
    };
    let rows: Vec<(String, chrono::DateTime<chrono::Utc>, Value)> = match before {
        Some((ts, id)) => {
            sqlx::query_as(&format!(
                "SELECT id, created_at, payload FROM ap_activities \
                 WHERE actor_id = $1 AND direction = 'out' AND undone_at IS NULL \
                   AND ({public_filter}) \
                   AND (created_at, id) < ($3, $4) \
                 ORDER BY {order} LIMIT {limit}"
            ))
            .bind(actor_id)
            .bind(AS_PUBLIC)
            .bind(ts)
            .bind(&id)
            .fetch_all(&state.db)
            .await
            .map_err(|e| AppError::Internal(format!("db: {e}")))?
        }
        None => {
            sqlx::query_as(&format!(
                "SELECT id, created_at, payload FROM ap_activities \
                 WHERE actor_id = $1 AND direction = 'out' AND undone_at IS NULL \
                   AND ({public_filter}) \
                 ORDER BY {order} LIMIT {limit}"
            ))
            .bind(actor_id)
            .bind(AS_PUBLIC)
            .fetch_all(&state.db)
            .await
            .map_err(|e| AppError::Internal(format!("db: {e}")))?
        }
    };
    let more = rows.len() as i64 > PAGE_SIZE;
    let mut rows = rows;
    rows.truncate(PAGE_SIZE as usize);
    Ok((rows, if more { Some(()) } else { None }))
}

fn encode_cursor(ts: chrono::DateTime<chrono::Utc>, id: &str) -> String {
    use base64::Engine;
    let raw = format!("{}|{id}", ts.to_rfc3339());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw)
}

fn decode_cursor(token: &str) -> Result<(chrono::DateTime<chrono::Utc>, String), AppError> {
    use base64::Engine;
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(token)
        .map_err(|_| AppError::BadRequest("bad outbox cursor".into()))?;
    let raw = String::from_utf8(raw).map_err(|_| AppError::BadRequest("bad outbox cursor".into()))?;
    let (ts, id) = raw
        .split_once('|')
        .ok_or_else(|| AppError::BadRequest("bad outbox cursor".into()))?;
    let ts = chrono::DateTime::parse_from_rfc3339(ts)
        .map_err(|_| AppError::BadRequest("bad outbox cursor".into()))?
        .with_timezone(&chrono::Utc);
    if id.is_empty() {
        return Err(AppError::BadRequest("bad outbox cursor".into()));
    }
    Ok((ts, id.to_string()))
}

fn jsonld(doc: Value) -> Response {
    (
        [(header::CONTENT_TYPE, "application/activity+json")],
        Json(doc),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ap::store::insert_activity;
    use crate::ap::testutil::*;
    use tower::ServiceExt;

    async fn get_outbox(app: &axum::Router, uri: &str, host: &str) -> (u16, Value) {
        let req = axum::http::Request::builder()
            .method("GET")
            .uri(uri)
            .header("host", host)
            .body(axum::body::Body::empty())
            .expect("outbox request");
        let resp = app.clone().oneshot(req).await.expect("oneshot");
        let status = resp.status().as_u16();
        let bytes = axum::body::to_bytes(resp.into_body(), 4 * 1024 * 1024)
            .await
            .unwrap_or_default();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    /// Insert one public outbound activity with an explicit timestamp.
    async fn seed_activity(
        pool: &sqlx::PgPool,
        actor_id: &str,
        id: &str,
        minutes_ago: i64,
    ) {
        let mut tx = pool.begin().await.expect("txn");
        let payload = json!({
            "@context": "https://www.w3.org/ns/activitystreams",
            "id": id,
            "type": "Create",
            "actor": actor_id,
            "to": ["https://www.w3.org/ns/activitystreams#Public"],
            "object": {"id": format!("{id}/object"), "type": "Note"},
        });
        insert_activity(&mut tx, id, actor_id, "Create", Some(&format!("{id}/object")), None, "out", &payload)
            .await
            .expect("insert");
        sqlx::query("UPDATE ap_activities SET created_at = now() - ($2 || ' minutes')::interval WHERE id = $1")
            .bind(id)
            .bind(minutes_ago.to_string())
            .execute(&mut *tx)
            .await
            .expect("backdate");
        tx.commit().await.expect("commit");
    }

    #[tokio::test]
    async fn outbox_unknown_actor_is_404() {
        let Some(pool) = connect_pool().await else { return };
        enable_ap_flags();
        let Some(state) = test_state(&pool) else { return };
        let domain = state.config.domain.clone();
        let app = ap_router(state);

        let (status, _) = get_outbox(
            &app,
            &format!("/@nosuchuser_{}/outbox", unique()),
            &domain,
        )
        .await;
        assert_eq!(status, 404, "unknown actor outbox is 404");
    }

    #[tokio::test]
    async fn outbox_pages_are_bounded_stable_and_duplicate_free() {
        let Some(pool) = connect_pool().await else { return };
        enable_ap_flags();
        let Some(state) = test_state(&pool) else { return };
        let domain = state.config.domain.clone();
        let app = ap_router(state);

        let target = make_local_actor(&pool, &domain).await;

        // 45 public outbound activities, staggered: id i is i minutes old, so
        // newest first = seeder-01 … seeder-45.
        let mut expected: Vec<String> = Vec::new();
        for i in 1..=45i64 {
            let id = format!("{}/activities/seeder-{:02}", target.actor_id, i);
            seed_activity(&pool, &target.actor_id, &id, i).await;
            expected.push(id);
        }

        // Non-public and undone rows must not surface.
        let mut tx = pool.begin().await.expect("txn");
        let accept_payload = json!({
            "id": format!("{}/activities/accept-x", target.actor_id),
            "type": "Accept",
            "actor": target.actor_id,
            "to": ["https://remote.test/users/x"],
        });
        insert_activity(
            &mut tx,
            &format!("{}/activities/accept-x", target.actor_id),
            &target.actor_id,
            "Accept",
            None,
            None,
            "out",
            &accept_payload,
        )
        .await
        .expect("insert accept");
        let undone_payload = json!({
            "id": format!("{}/activities/undone-x", target.actor_id),
            "type": "Create",
            "actor": target.actor_id,
            "to": ["https://www.w3.org/ns/activitystreams#Public"],
        });
        insert_activity(
            &mut tx,
            &format!("{}/activities/undone-x", target.actor_id),
            &target.actor_id,
            "Create",
            None,
            None,
            "out",
            &undone_payload,
        )
        .await
        .expect("insert undone");
        sqlx::query("UPDATE ap_activities SET undone_at = now() WHERE id = $1")
            .bind(format!("{}/activities/undone-x", target.actor_id))
            .execute(&mut *tx)
            .await
            .expect("mark undone");
        tx.commit().await.expect("commit");

        // Collection document.
        let (status, collection) = get_outbox(
            &app,
            &format!("/@{}/outbox", target.username),
            &domain,
        )
        .await;
        assert_eq!(status, 200);
        assert_eq!(collection["type"], json!("OrderedCollection"));
        assert_eq!(collection["totalItems"], json!(45), "public, live, outbound only");
        assert!(collection["first"]["id"]
            .as_str()
            .unwrap()
            .ends_with("?page=first"));
        assert!(collection["last"]["id"].as_str().unwrap().ends_with("?page=last"));

        // Page chain: 20 + 20 + 5, newest first, no duplicate ids.
        let mut seen: Vec<String> = Vec::new();
        let mut uri = format!("/@{}/outbox?page=first", target.username);
        let mut nexts = 0;
        loop {
            let (status, page) = get_outbox(&app, &uri, &domain).await;
            assert_eq!(status, 200, "page status");
            assert_eq!(page["type"], json!("OrderedCollectionPage"));
            assert_eq!(page["partOf"], json!(format!("{}/outbox", target.actor_id)));
            let items = page["orderedItems"].as_array().expect("orderedItems");
            assert!(items.len() <= 20, "bounded page");
            for it in items {
                seen.push(it["id"].as_str().expect("activity id").to_string());
            }
            match page["next"].as_str() {
                Some(next) => {
                    nexts += 1;
                    let token = next.rsplit("page=").next().expect("cursor");
                    uri = format!("/@{}/outbox?page={token}", target.username);
                }
                None => break,
            }
        }
        assert_eq!(nexts, 2, "three bounded pages total");
        assert_eq!(seen, expected, "newest first, stable order, no gaps");
        let unique: std::collections::HashSet<&String> = seen.iter().collect();
        assert_eq!(unique.len(), 45, "no duplicate ids across pages");

        // The last page carries the oldest items, presented newest-first.
        let (status, last) = get_outbox(
            &app,
            &format!("/@{}/outbox?page=last", target.username),
            &domain,
        )
        .await;
        assert_eq!(status, 200);
        let items = last["orderedItems"].as_array().expect("orderedItems");
        assert_eq!(items.len(), 20, "last page is one bounded page");
        assert_eq!(
            items[0]["id"].as_str().unwrap(),
            expected[25],
            "last page starts at the 26th-newest"
        );

        // Cleanup.
        let _ = sqlx::query("DELETE FROM ap_activities WHERE actor_id = $1")
            .bind(&target.actor_id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(target.user.id)
            .execute(&pool)
            .await;
    }
}
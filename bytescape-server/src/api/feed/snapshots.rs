// Serve-first feed snapshots.
//
// The seed branch of /api/feed/combined used to recompute the whole feed
// pipeline on every request (seconds warm, tens of seconds cold). This
// module stores each seed response as one JSON row and serves it back in
// the pipeline's place: a first paint never waits on the computation again.
//
// The expensive work runs off the request path. A stale or missing
// snapshot spawns a rebuild that calls `combined_feed` itself with
// `phase="rebuild"` — an internal marker that bypasses this serve-first
// layer — and the seed branch stores its own result on the way out.
//
// Staleness ladder at serve time:
//   snapshot present   -> serve it (any age); rebuild if older than 2 min.
//   snapshot missing   -> approximate from the global recent-post cache
//                         (muted/nsfw/tag filtered), rebuild in background.
//   no global cache    -> fall through to the inline computation (boot
//                         only; the global refresher fills within seconds).

use std::collections::HashSet;
use std::sync::LazyLock;

use axum::http::HeaderMap;
use parking_lot::Mutex;
use serde_json::Value;

use super::CombinedQuery;

/// Snapshots older than this get a background rebuild when served.
pub(crate) const STALE_SECS: i64 = 120;

// ---------------------------------------------------------------------------
// Key + storage
// ---------------------------------------------------------------------------

/// Key covers user + every query axis that changes seed content. Phase,
/// cursor and since are excluded — the seed is always the first page.
///
/// `viewer_show_nsfw` is part of the key because the NSFW policy is applied
/// while building: a snapshot built for an opted-in viewer contains posts an
/// opted-out viewer must never receive. Without it, flipping the setting left
/// the old snapshot serving NSFW items until the 2-minute staleness rebuild.
pub(crate) fn seed_key(
    user_id: Option<&uuid::Uuid>,
    q: &CombinedQuery,
    viewer_show_nsfw: bool,
) -> String {
    format!(
        "seed:{}|s={}|i={}|a={}|c={}|t={}|n={}",
        user_id.map(|u| u.to_string()).unwrap_or_else(|| "-".to_string()),
        q.sort.as_deref().unwrap_or(""),
        q.ids.as_deref().unwrap_or(""),
        q.author.as_deref().unwrap_or(""),
        q.source_categories.as_deref().unwrap_or(""),
        q.types.as_deref().unwrap_or(""),
        if viewer_show_nsfw { "1" } else { "0" },
    )
}

pub(crate) struct Snapshot {
    pub payload: Value,
    pub age_secs: i64,
}

pub(crate) async fn load(pool: &sqlx::PgPool, key: &str) -> Option<Snapshot> {
    let row: Option<(Value, f64)> = sqlx::query_as(
        "SELECT payload, EXTRACT(EPOCH FROM (now() - built_at))::float8 \
         FROM feed_snapshots WHERE key = $1",
    )
    .bind(key)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten();
    row.map(|(payload, age)| Snapshot {
        payload,
        age_secs: age.max(0.0) as i64,
    })
}

pub(crate) async fn store(pool: &sqlx::PgPool, key: &str, payload: &Value) {
    if let Err(e) = sqlx::query(
        "INSERT INTO feed_snapshots (key, payload) VALUES ($1, $2) \
         ON CONFLICT (key) DO UPDATE SET payload = EXCLUDED.payload, built_at = now()",
    )
    .bind(key)
    .bind(payload)
    .execute(pool)
    .await
    {
        tracing::warn!("feed snapshot store failed for {}: {}", key, e);
    }
}

// ---------------------------------------------------------------------------
// Approximation removed.
//
// The global-recent approximation (`approximate`) and its write-only cache
// (`GLOBAL_RECENT`, `ensure_global`, `refresh_global`, `spawn_global_refresher`)
// were deleted: they served up to 30 unrelated network posts into the home feed
// whenever no personalized snapshot existed, leaking random content with no
// provenance. When a snapshot is missing the feed now falls through to the real
// personalized pipeline (see api/feed/mod.rs) and the frontend shows a loading
// state until it is ready.
// ---------------------------------------------------------------------------
// Background rebuild
// ---------------------------------------------------------------------------

/// One rebuild per snapshot key at a time.
static BUILDING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

/// Rebuilds a snapshot by running the real seed computation off the
/// request path. `phase="rebuild"` makes the handler skip the serve-first
/// layer above (it would otherwise return the stale snapshot being
/// replaced). The seed branch stores its own result on the way out.
pub(crate) fn spawn_rebuild(
    state: crate::AppState,
    headers: HeaderMap,
    query: CombinedQuery,
    key: String,
) {
    {
        if !BUILDING.lock().insert(key.clone()) {
            return;
        }
    }
    tokio::spawn(async move {
        let mut q = query;
        q.phase = Some("rebuild".to_string());
        match super::combined_feed(
            axum::extract::State(state),
            headers,
            axum::extract::Query(q),
        )
        .await
        {
            Ok(_resp) => {
                tracing::info!("feed snapshot rebuilt for {}", key);
            }
            Err(e) => tracing::warn!("feed snapshot rebuild failed for {}: {}", key, e),
        }
        BUILDING.lock().remove(&key);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::feed::{filter, FeedResponse};

    /// A stored snapshot is served in the pipeline's place, so the serve path
    /// must re-apply the NSFW policy — a payload built (or built wrongly) with
    /// an NSFW item must not reach an opted-out viewer.
    #[test]
    fn served_snapshot_hides_nsfw_for_opted_out_viewer() {
        let payload = serde_json::json!({
            "items": [
                {
                    "id": "at://did:plc:x/app.bsky.feed.post/explicit",
                    "source": "bluesky",
                    "author": { "handle": "@explicit.example", "display_name": null, "avatar": null },
                    "content": "explicit but labeled",
                    "content_type": "short",
                    "media": [],
                    "embeds": [],
                    "likes_count": 0,
                    "shares_count": 0,
                    "replies_count": 0,
                    "created_at": "2026-11-15T12:00:00+00:00",
                    "url": null,
                    "thread_id": null,
                    "start_time": null,
                    "end_time": null,
                    "location": null,
                    "labels": ["porn"],
                    "nsfw": true
                },
                {
                    "id": "at://did:plc:x/app.bsky.feed.post/cat",
                    "source": "bluesky",
                    "author": { "handle": "@cat.example", "display_name": null, "avatar": null },
                    "content": "my cat is adorable",
                    "content_type": "short",
                    "media": [],
                    "embeds": [],
                    "likes_count": 0,
                    "shares_count": 0,
                    "replies_count": 0,
                    "created_at": "2026-11-15T11:00:00+00:00",
                    "url": null,
                    "thread_id": null,
                    "start_time": null,
                    "end_time": null,
                    "location": null,
                    "nsfw": false
                }
            ],
            "cursor": null,
            "has_more": false
        });

        let mut body: FeedResponse = serde_json::from_value(payload).expect("snapshot payload parses");

        let mut hidden = body.items.clone();
        filter::apply_nsfw_policy(&mut hidden, false);
        assert_eq!(hidden.len(), 1, "opted-out viewer gets no NSFW item from a snapshot");
        assert_eq!(hidden[0].id, "at://did:plc:x/app.bsky.feed.post/cat");

        // Opted-in viewers still get it, flagged for the blur + reveal layer.
        let mut kept = body.items.clone();
        filter::apply_nsfw_policy(&mut kept, true);
        assert_eq!(kept.len(), 2);
        assert!(kept[0].nsfw);

        // Unlabeled content is untouched by either branch.
        body.items.retain(|p| p.id.ends_with("/cat"));
        filter::apply_nsfw_policy(&mut body.items, false);
        assert_eq!(body.items.len(), 1);
    }

    /// Flipping the preference must not keep serving the old snapshot.
    #[test]
    fn seed_key_separates_nsfw_preference() {
        let q = CombinedQuery {
            ids: None,
            cursor: None,
            phase: None,
            since: None,
            sort: Some("new".to_string()),
            author: None,
            source_categories: None,
            types: None,
        };
        let off = seed_key(None, &q, false);
        let on = seed_key(None, &q, true);
        assert_ne!(off, on);
        assert!(off.ends_with("|n=0"));
        assert!(on.ends_with("|n=1"));
    }
}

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
use std::sync::{LazyLock, Mutex, RwLock};
use std::time::{Duration, Instant};

use axum::http::HeaderMap;
use serde_json::Value;

use super::paginate::Cursor;
use super::sort::SortMode;
use super::{CombinedQuery, FeedPost};

/// Snapshots older than this get a background rebuild when served.
pub(crate) const STALE_SECS: i64 = 120;

// ---------------------------------------------------------------------------
// Key + storage
// ---------------------------------------------------------------------------

/// Key covers user + every query axis that changes seed content. Phase,
/// cursor and since are excluded — the seed is always the first page.
pub(crate) fn seed_key(user_id: Option<&uuid::Uuid>, q: &CombinedQuery) -> String {
    format!(
        "seed:{}|s={}|i={}|a={}|c={}|t={}",
        user_id.map(|u| u.to_string()).unwrap_or_else(|| "-".to_string()),
        q.sort.as_deref().unwrap_or(""),
        q.ids.as_deref().unwrap_or(""),
        q.author.as_deref().unwrap_or(""),
        q.source_categories.as_deref().unwrap_or(""),
        q.types.as_deref().unwrap_or(""),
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
// Global recent-post cache (approximation source)
// ---------------------------------------------------------------------------

static GLOBAL_RECENT: LazyLock<RwLock<Option<(Instant, Vec<FeedPost>)>>> =
    LazyLock::new(|| RwLock::new(None));

/// Persisted copy of the global cache (survives restarts; the in-memory
/// copy may still be empty when the first request after boot arrives).
const GLOBAL_KEY: &str = "global:recent";

/// Loads the persisted global cache if the in-memory one is still empty.
pub(crate) async fn ensure_global(pool: &sqlx::PgPool) {
    if GLOBAL_RECENT.read().unwrap().is_some() {
        return;
    }
    if let Some(row) = load(pool, GLOBAL_KEY).await {
        if let Ok(posts) = serde_json::from_value::<Vec<FeedPost>>(row.payload) {
            tracing::info!("[FEED-SNAP] global cache loaded from storage: {} posts", posts.len());
            *GLOBAL_RECENT.write().unwrap() = Some((Instant::now(), posts));
        }
    }
}

pub(crate) async fn refresh_global(pool: &sqlx::PgPool) {
    match super::sources::fetch_appview_recent(pool, SortMode::New, &None, 200).await {
        Ok(posts) => {
            tracing::info!("[FEED-SNAP] global cache refreshed: {} posts", posts.len());
            if let Ok(value) = serde_json::to_value(&posts) {
                store(pool, GLOBAL_KEY, &value).await;
            }
            *GLOBAL_RECENT.write().unwrap() = Some((Instant::now(), posts));
        }
        Err(e) => tracing::warn!("[FEED-SNAP] global cache refresh failed: {}", e),
    }
}

/// Keeps the global recent cache warm: one cheap indexed query per minute.
pub(crate) fn spawn_global_refresher(pool: sqlx::PgPool) {
    tokio::spawn(async move {
        loop {
            refresh_global(&pool).await;
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    });
}

// ---------------------------------------------------------------------------
// Approximation (no personalized snapshot yet)
// ---------------------------------------------------------------------------

/// Best-effort first paint: recent network content with the user's muted
/// and NSFW preferences applied, their interest tags matched first and the
/// rest topped up with other recents — an approximation of the real feed
/// until the rebuild lands. Returns `(posts, cursor)`, one seed page.
pub(crate) fn approximate(
    q: &CombinedQuery,
    interest_tags: &[String],
    muted_dids: &HashSet<String>,
    show_nsfw: bool,
) -> Option<(Vec<FeedPost>, Option<String>)> {
    // Scoped views (chips / left menu: ids of the form kind:key) ask for
    // exactly one source — the untagged top-up below would pollute them
    // with unrelated network posts (the "DevOps feed opens with sports"
    // bug). Let them fall through to the real computation instead.
    if let Some(ids) = q.ids.as_deref() {
        let scoped = ids.split(',').any(|s| {
            let s = s.trim();
            s.starts_with("feed:")
                || s.starts_with("hashtag:")
                || s.starts_with("follows:")
                || s.starts_with("author:")
        });
        if scoped {
            return None;
        }
    }
    let guard = GLOBAL_RECENT.read().unwrap();
    let (_at, recents) = guard.as_ref()?;
    if recents.is_empty() {
        return None;
    }
    let mut posts: Vec<FeedPost> = recents
        .iter()
        .filter(|p| show_nsfw || !p.nsfw)
        .filter(|p| match p.author_external_id.as_deref() {
            Some(did) => !muted_dids.contains(did),
            None => true,
        })
        .cloned()
        .collect();
    if let Some(authors) = q.author.as_deref() {
        let wanted: HashSet<String> = authors
            .split(',')
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        posts.retain(|p| wanted.contains(&p.author.handle.to_lowercase()));
    }
    let total = posts.len();
    // Interest tags decide what leads the page; whatever else is recent
    // fills the rest so the approximated feed is never empty.
    let mut ordered: Vec<FeedPost> = Vec::new();
    if !interest_tags.is_empty() {
        let mut tagged = posts.clone();
        super::filter::tag_matches(&mut tagged, interest_tags);
        let matched = tagged.len();
        let tagged_ids: HashSet<String> = tagged.iter().map(|p| p.id.clone()).collect();
        ordered.extend(tagged);
        ordered.extend(posts.into_iter().filter(|p| !tagged_ids.contains(&p.id)));
        tracing::info!("[FEED-SNAP] approx: {} recents, {} tag-matched", total, matched);
    } else {
        ordered = posts;
        tracing::info!("[FEED-SNAP] approx: {} recents (no interest tags)", total);
    }
    if ordered.is_empty() {
        return None;
    }
    ordered.truncate(30);
    let cursor = Cursor::from_oldest(&ordered).map(|c| c.encode()).flatten();
    Some((ordered, cursor))
}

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
        if !BUILDING.lock().unwrap().insert(key.clone()) {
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
        BUILDING.lock().unwrap().remove(&key);
    });
}

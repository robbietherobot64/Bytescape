//! Cross-PDS cross-lexicon search (FR-29, BYTES-57).
//!
//! GET /api/search?q=… — searches six lexicon families in one request:
//!
//!   posts       app.bsky.feed.post              (appview_posts)
//!   profiles    app.bsky.actor.profile          (appview_profiles)
//!   events      community.lexicon.calendar.event (events)
//!   archive     com.bytescape.archive.post      (archive_posts)
//!   marketplace com.bytescape.exchange.listing  (exchange_listings)
//!   chat        space.bytescape.message         (room_messages)
//!
//! The AppView index is populated from the relay firehose, so this searches
//! every PDS the network has federated — not just Bytescape-hosted repos.
//!
//! Results are grouped by lexicon type. The six queries run concurrently and
//! are capped per group, so a standard query lands well inside the §8
//! performance budget (3s p95). pg_trgm GIN indexes (migration 018) turn the
//! `ILIKE '%term%'` scans into trigram index probes.

use axum::extract::{Query, State};
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::AppState;

/// Per-group cap — keeps the response small and the query fast.
const GROUP_LIMIT: i64 = 10;

#[derive(Debug, Deserialize)]
pub struct SearchParams {
    pub q: String,
}

#[derive(Debug, Serialize)]
pub struct SearchResponse {
    pub query: String,
    /// Wall-clock time spent running the search, milliseconds.
    pub took_ms: u64,
    /// Results grouped by lexicon type.
    pub groups: SearchGroups,
}

#[derive(Debug, Serialize)]
pub struct SearchGroups {
    pub posts: Vec<PostHit>,
    pub profiles: Vec<ProfileHit>,
    pub events: Vec<EventHit>,
    pub archive: Vec<ArchiveHit>,
    pub marketplace: Vec<MarketplaceHit>,
    pub chat: Vec<ChatHit>,
}

#[derive(Debug, Serialize)]
pub struct PostHit {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub author_handle: String,
    pub author_display_name: Option<String>,
    pub text: String,
    pub created_at: String,
    /// True when the post carries media (images/video) — drives the result
    /// thumbnail in the UI.
    pub has_media: bool,
}

#[derive(Debug, Serialize)]
pub struct ProfileHit {
    pub did: String,
    pub handle: String,
    pub display_name: Option<String>,
    pub description: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct EventHit {
    pub uri: String,
    pub title: String,
    pub description: Option<String>,
    pub start_time: String,
    pub location: Option<serde_json::Value>,
    pub author_handle: String,
}

#[derive(Debug, Serialize)]
pub struct ArchiveHit {
    pub uri: String,
    pub source_platform: String,
    pub text: Option<String>,
    pub media: Vec<String>,
    pub original_ts: Option<String>,
    pub author_handle: String,
}

#[derive(Debug, Serialize)]
pub struct MarketplaceHit {
    pub uri: String,
    pub title: String,
    pub description: Option<String>,
    pub price: Option<String>,
    pub category: Option<String>,
    pub image_urls: Vec<String>,
    pub author_handle: String,
}

#[derive(Debug, Serialize)]
pub struct ChatHit {
    pub uri: String,
    pub room_uri: String,
    pub content: String,
    pub author_handle: String,
    pub created_at: String,
}

/// Escape LIKE wildcards so user input is matched literally.
fn ilike_pattern(q: &str) -> String {
    let escaped = q
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

async fn search_posts(
    db: &sqlx::PgPool,
    pattern: &str,
) -> Result<Vec<PostHit>, sqlx::Error> {
    let rows: Vec<(
        String,
        String,
        String,
        String,
        Option<String>,
        String,
        chrono::DateTime<chrono::Utc>,
        bool,
    )> = sqlx::query_as(
        "SELECT p.uri, p.cid, p.author_did,
                COALESCE(p.author_handle, p.author_did),
                pr.display_name, p.text, p.created_at,
                (p.embeds IS NOT NULL AND (p.embeds ? 'images' OR p.embeds ? 'video'))
         FROM appview_posts p
         LEFT JOIN appview_profiles pr ON p.author_did = pr.did
         WHERE p.text ILIKE $1
         ORDER BY p.created_at DESC
         LIMIT $2",
    )
    .bind(pattern)
    .bind(GROUP_LIMIT)
    .fetch_all(db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| PostHit {
            uri: r.0,
            cid: r.1,
            author_did: r.2,
            author_handle: r.3,
            author_display_name: r.4,
            text: r.5,
            created_at: r.6.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            has_media: r.7,
        })
        .collect())
}

async fn search_profiles(
    db: &sqlx::PgPool,
    pattern: &str,
) -> Result<Vec<ProfileHit>, sqlx::Error> {
    let rows: Vec<(String, String, Option<String>, Option<String>, Option<String>)> =
        sqlx::query_as(
            "SELECT did, handle, display_name, description, avatar_url
             FROM appview_profiles
             WHERE handle ILIKE $1 OR display_name ILIKE $1 OR description ILIKE $1
             ORDER BY handle
             LIMIT $2",
        )
        .bind(pattern)
        .bind(GROUP_LIMIT)
        .fetch_all(db)
        .await?;

    Ok(rows
        .into_iter()
        .map(|r| ProfileHit {
            did: r.0,
            handle: r.1,
            display_name: r.2,
            description: r.3,
            avatar_url: r.4,
        })
        .collect())
}

async fn search_events(
    db: &sqlx::PgPool,
    pattern: &str,
) -> Result<Vec<EventHit>, sqlx::Error> {
    let rows: Vec<(
        String,
        String,
        Option<String>,
        chrono::DateTime<chrono::Utc>,
        Option<serde_json::Value>,
        Option<String>,
    )> = sqlx::query_as(
        "SELECT e.uri, e.title, e.description, e.start_time, e.location, dh.handle
         FROM events e
         LEFT JOIN appview_did_handle dh ON e.author_did = dh.did
         WHERE e.title ILIKE $1 OR e.description ILIKE $1
         ORDER BY e.start_time DESC
         LIMIT $2",
    )
    .bind(pattern)
    .bind(GROUP_LIMIT)
    .fetch_all(db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| EventHit {
            uri: r.0,
            title: r.1,
            description: r.2,
            start_time: r.3.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            location: r.4,
            author_handle: r.5.unwrap_or_default(),
        })
        .collect())
}

async fn search_archive(
    db: &sqlx::PgPool,
    pattern: &str,
) -> Result<Vec<ArchiveHit>, sqlx::Error> {
    let rows: Vec<(
        String,
        String,
        Option<String>,
        Option<Vec<String>>,
        Option<chrono::DateTime<chrono::Utc>>,
        Option<String>,
    )> = sqlx::query_as(
        "SELECT ap.uri, ap.source_platform, ap.content_text, ap.media_urls,
                ap.original_ts, dh.handle
         FROM archive_posts ap
         LEFT JOIN appview_did_handle dh ON ap.author_did = dh.did
         WHERE ap.content_text ILIKE $1
         ORDER BY ap.original_ts DESC NULLS LAST
         LIMIT $2",
    )
    .bind(pattern)
    .bind(GROUP_LIMIT)
    .fetch_all(db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| ArchiveHit {
            uri: r.0,
            source_platform: r.1,
            text: r.2,
            media: r.3.unwrap_or_default(),
            original_ts: r
                .4
                .map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
            author_handle: r.5.unwrap_or_default(),
        })
        .collect())
}

async fn search_marketplace(
    db: &sqlx::PgPool,
    pattern: &str,
) -> Result<Vec<MarketplaceHit>, sqlx::Error> {
    let rows: Vec<(
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<Vec<String>>,
        Option<String>,
    )> = sqlx::query_as(
        "SELECT el.uri, el.title, el.description, el.price, el.category,
                el.image_urls, dh.handle
         FROM exchange_listings el
         LEFT JOIN appview_did_handle dh ON el.author_did = dh.did
         WHERE el.title ILIKE $1 OR el.description ILIKE $1
         ORDER BY el.created_at DESC
         LIMIT $2",
    )
    .bind(pattern)
    .bind(GROUP_LIMIT)
    .fetch_all(db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| MarketplaceHit {
            uri: r.0,
            title: r.1,
            description: r.2,
            price: r.3,
            category: r.4,
            image_urls: r.5.unwrap_or_default(),
            author_handle: r.6.unwrap_or_default(),
        })
        .collect())
}

async fn search_chat(
    db: &sqlx::PgPool,
    pattern: &str,
) -> Result<Vec<ChatHit>, sqlx::Error> {
    let rows: Vec<(
        String,
        String,
        String,
        Option<String>,
        chrono::DateTime<chrono::Utc>,
    )> = sqlx::query_as(
        "SELECT m.uri, m.room_uri, m.content, dh.handle, m.created_at
         FROM room_messages m
         LEFT JOIN appview_did_handle dh ON m.author_did = dh.did
         WHERE m.content ILIKE $1
         ORDER BY m.created_at DESC
         LIMIT $2",
    )
    .bind(pattern)
    .bind(GROUP_LIMIT)
    .fetch_all(db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| ChatHit {
            uri: r.0,
            room_uri: r.1,
            content: r.2,
            author_handle: r.3.unwrap_or_default(),
            created_at: r.4.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        })
        .collect())
}

/// GET /api/search
///
/// Cross-lexicon search (FR-29). The six group queries run concurrently
/// (`tokio::join!`); each group is capped at GROUP_LIMIT rows, so latency
/// stays bounded by the slowest single index probe.
pub async fn search(
    State(state): State<AppState>,
    Query(params): Query<SearchParams>,
) -> AppResult<Json<SearchResponse>> {
    let q = params.q.trim().to_string();
    if q.is_empty() {
        return Ok(Json(SearchResponse {
            query: q,
            took_ms: 0,
            groups: SearchGroups {
                posts: Vec::new(),
                profiles: Vec::new(),
                events: Vec::new(),
                archive: Vec::new(),
                marketplace: Vec::new(),
                chat: Vec::new(),
            },
        }));
    }

    let pattern = ilike_pattern(&q);
    let started = std::time::Instant::now();

    let (posts, profiles, events, archive, marketplace, chat) = tokio::join!(
        search_posts(&state.db, &pattern),
        search_profiles(&state.db, &pattern),
        search_events(&state.db, &pattern),
        search_archive(&state.db, &pattern),
        search_marketplace(&state.db, &pattern),
        search_chat(&state.db, &pattern),
    );

    // One DB failure fails the whole search (consistent with every other
    // handler); the index columns exist by migration 018.
    let groups = SearchGroups {
        posts: posts?,
        profiles: profiles?,
        events: events?,
        archive: archive?,
        marketplace: marketplace?,
        chat: chat?,
    };

    Ok(Json(SearchResponse {
        query: q,
        took_ms: started.elapsed().as_millis() as u64,
        groups,
    }))
}

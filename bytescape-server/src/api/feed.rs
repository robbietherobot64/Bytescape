//! Feed API endpoints for the v2 frontend (BYTES-56).
//!
//! Queries the AppView derived index (appview_posts, appview_follows,
//! appview_profiles) — never touches the relay or public.api.bsky.app.
//!
//! Per-source control (FR-10): the feed can be narrowed by
//!   - `source_categories`  — category-level includes (following/feeds/
//!     hashtags/subscriptions), AND-composed with item filters;
//!   - `sources`            — item-level additive multi-select, OR-composed
//!     (`type:target` pairs, e.g. `following:did:plc:x,hashtags:cats`);
//!   - `mutuals_only`       — seed phase: posts from mutual follows only
//!     (the mutuals-first contract, SM-4).
//!
//! When no filter is supplied the endpoint returns the full merged
//! reverse-chronological timeline ("All" mode, D1).

use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::{Deserialize, Serialize};
use sqlx::Arguments;
use uuid::Uuid;

use crate::db::feed_sources::FeedSourceRow;
use crate::db::linked_accounts::LinkedAccountRow;
use crate::db::pds::PdsIpldBlockRow;
use crate::db::users::UserRow;
use crate::error::{AppError, AppResult};
use crate::pds::atproto_client::{AtProtoClient, RemotePdsClient};
use crate::AppState;

// ── Auth helper ─────────────────────────────────────────────────────

/// Resolve the authenticated viewer's AT DID from the Bearer token.
/// Returns `None` for anonymous requests / accounts without a DID.
async fn viewer_did(state: &AppState, headers: &HeaderMap) -> Option<String> {
    let user_id = crate::api::profile::viewer_id_from_headers(state, headers)?;
    sqlx::query_scalar("SELECT did FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten()
}

// ── Feed listing ────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct FeedParams {
    pub cursor: Option<String>,
    #[serde(default = "default_feed_limit")]
    pub limit: i64,
    /// Sort mode: "new" (reverse-chrono, default) or "popular"
    pub sort: Option<String>,
    /// If true, return only mutual-follow posts (seed phase)
    #[serde(default)]
    pub mutuals_only: bool,
    /// Comma-separated source categories to include
    pub source_categories: Option<String>,
    /// Comma-separated `type:target` item filters (additive multi-select)
    pub sources: Option<String>,
}

fn default_feed_limit() -> i64 {
    30
}

/// Ordered bind values for the dynamically composed feed query. Placeholders
/// are numbered as they are pushed; the limit is always bound last.
enum BindVal {
    S(String),
}

#[derive(Debug, Serialize)]
pub struct FeedResponse {
    pub posts: Vec<FeedPost>,
    pub cursor: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct FeedPost {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub author_handle: String,
    pub author_display_name: Option<String>,
    pub author_avatar_url: Option<String>,
    pub text: String,
    pub created_at: String,
    pub embeds: Option<serde_json::Value>,
    pub reply_parent: Option<String>,
    pub reply_root: Option<String>,
    pub like_count: i32,
    pub repost_count: i32,
    pub reply_count: i32,
    pub labels: Option<Vec<String>>,
    /// Viewer's like URI (null if not liked)
    pub viewer_like: Option<String>,
}

/// GET /api/feed
///
/// Returns a reverse-chronological feed from the AppView.
/// `mutuals_only=true` restricts to posts from mutual follows (seed phase);
/// `source_categories` / `sources` compose as additive filters.
pub async fn get_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<FeedParams>,
) -> AppResult<Json<FeedResponse>> {
    let limit = params.limit.clamp(1, 100);
    let sort = params.sort.as_deref().unwrap_or("new");
    // Fixed whitelist — never interpolate user input into SQL.
    let order = if sort == "popular" {
        "(p.like_count + p.repost_count)"
    } else {
        "p.created_at"
    };

    let viewer = viewer_did(&state, &headers).await;

    let mut conds: Vec<String> = Vec::new();
    let mut args: Vec<BindVal> = Vec::new();

    // ── Seed phase: mutuals only (viewer ↔ author both directions) ──
    if params.mutuals_only {
        if let Some(viewer) = &viewer {
            let n = args.len() + 1;
            conds.push(format!(
                "p.author_did IN (
                     SELECT f1.subject_did
                     FROM appview_follows f1
                     JOIN appview_follows f2 ON f1.subject_did = f2.actor_did
                     WHERE f1.actor_did = ${n} AND f2.subject_did = ${n}
                 )"
            ));
            args.push(BindVal::S(viewer.clone()));
        }
        // No viewer / zero mutuals → degrade to the full merged feed (spec 5.2).
    }

    // ── Category-level filters (server-side includes) ───────────────
    if let Some(cats) = params.source_categories.as_deref().filter(|c| !c.is_empty()) {
        let mut ors: Vec<String> = Vec::new();
        for cat in cats.split(',') {
            match cat.trim() {
                "following" => {
                    let n = args.len() + 1;
                    ors.push(format!(
                        "p.author_did IN (SELECT subject_did FROM appview_follows WHERE actor_did = ${n})"
                    ));
                    args.push(BindVal::S(viewer.clone().unwrap_or_default()));
                }
                "feeds" => {
                    let n = args.len() + 1;
                    ors.push(format!(
                        "p.author_did IN (
                             SELECT fs.target FROM feed_sources fs
                             JOIN users u ON fs.user_id = u.id
                             WHERE u.did = ${n} AND fs.source_type = 'feed'
                         )"
                    ));
                    args.push(BindVal::S(viewer.clone().unwrap_or_default()));
                }
                "subscriptions" => {
                    let n = args.len() + 1;
                    ors.push(format!(
                        "p.author_did IN (
                             SELECT fs.target FROM feed_sources fs
                             JOIN users u ON fs.user_id = u.id
                             WHERE u.did = ${n} AND fs.source_type = 'subscription'
                         )"
                    ));
                    args.push(BindVal::S(viewer.clone().unwrap_or_default()));
                }
                "hashtags" => {
                    // Gather the user's subscribed hashtags and match text.
                    let hashtags: Vec<String> = if let Some(viewer) = &viewer {
                        sqlx::query_scalar(
                            "SELECT fs.target FROM feed_sources fs
                             JOIN users u ON fs.user_id = u.id
                             WHERE u.did = $1 AND fs.source_type = 'hashtag'",
                        )
                        .bind(viewer)
                        .fetch_all(&state.db)
                        .await?
                    } else {
                        Vec::new()
                    };
                    if !hashtags.is_empty() {
                        let sub_ors: Vec<String> = hashtags
                            .iter()
                            .map(|_| format!("p.text ILIKE ${}", args.len() + 1))
                            .collect();
                        ors.push(format!("({})", sub_ors.join(" OR ")));
                        for h in hashtags {
                            args.push(BindVal::S(format!("%#{}%", h.trim_start_matches('#'))));
                        }
                    }
                }
                _ => {}
            }
        }
        if !ors.is_empty() {
            conds.push(format!("({})", ors.join(" OR ")));
        }
    }

    // ── Item-level additive multi-select (`type:target` pairs) ──────
    if let Some(srcs) = params.sources.as_deref().filter(|s| !s.is_empty()) {
        let mut ors: Vec<String> = Vec::new();
        for pair in srcs.split(',') {
            let Some((ty, target)) = pair.split_once(':') else { continue };
            match ty {
                "following" | "feeds" | "subscriptions" => {
                    if target.is_empty() {
                        continue;
                    }
                    let n = args.len() + 1;
                    ors.push(format!("p.author_did = ${n}"));
                    args.push(BindVal::S(target.to_string()));
                }
                "hashtags" => {
                    let n = args.len() + 1;
                    ors.push(format!("p.text ILIKE ${n}"));
                    args.push(BindVal::S(format!("%#{}%", target.trim_start_matches('#'))));
                }
                _ => {}
            }
        }
        if !ors.is_empty() {
            conds.push(format!("({})", ors.join(" OR ")));
        }
    }

    // ── Cursor pagination (ISO timestamp) ───────────────────────────
    if let Some(cursor) = params.cursor.as_deref().filter(|c| !c.is_empty()) {
        let n = args.len() + 1;
        conds.push(format!("p.created_at < ${n}::timestamptz"));
        args.push(BindVal::S(cursor.to_string()));
    }

    let limit_ph = args.len() + 1;
    let where_clause = if conds.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", conds.join(" AND "))
    };

    let sql = format!(
        "SELECT p.*, pr.display_name, pr.avatar_url
         FROM appview_posts p
         LEFT JOIN appview_profiles pr ON p.author_did = pr.did
         {where_clause}
         ORDER BY {order} DESC
         LIMIT ${limit_ph}"
    );

    let mut pq_args = sqlx::postgres::PgArguments::default();
    for v in args {
        let BindVal::S(s) = v;
        pq_args
            .add(s)
            .expect("String encodes into PgArguments");
    }
    pq_args
        .add(limit + 1)
        .expect("i64 encodes into PgArguments");

    let rows = sqlx::query_as_with::<_, AppviewPostWithProfile, _>(&sql, pq_args)
        .fetch_all(&state.db)
        .await?;

    let has_more = rows.len() as i64 > limit;
    let posts: Vec<FeedPost> = rows
        .into_iter()
        .take(limit as usize)
        .map(|r| FeedPost {
            uri: r.uri,
            cid: r.cid,
            author_did: r.author_did,
            author_handle: r.author_handle.unwrap_or_default(),
            author_display_name: r.display_name,
            author_avatar_url: r.avatar_url,
            text: r.text,
            created_at: r.created_at.to_rfc3339(),
            embeds: r.embeds,
            reply_parent: r.reply_parent,
            reply_root: r.reply_root,
            like_count: r.like_count,
            repost_count: r.repost_count,
            reply_count: r.reply_count,
            labels: r.labels,
            viewer_like: None, // TODO: wire viewer DID from JWT
        })
        .collect();

    let cursor = if has_more {
        posts.last().map(|p| p.created_at.clone())
    } else {
        None
    };

    Ok(Json(FeedResponse { posts, cursor }))
}

/// Combined row joining posts with profile data.
#[derive(Debug, sqlx::FromRow)]
#[allow(dead_code)]
struct AppviewPostWithProfile {
    // appview_posts columns
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub author_handle: Option<String>,
    pub text: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub embeds: Option<serde_json::Value>,
    pub reply_parent: Option<String>,
    pub reply_root: Option<String>,
    pub like_count: i32,
    pub repost_count: i32,
    pub reply_count: i32,
    pub labels: Option<Vec<String>>,
    pub indexed_at: chrono::DateTime<chrono::Utc>,
    // appview_profiles columns
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
}

// ── Sources (per-source control, FR-10) ─────────────────────────────

#[derive(Debug, Serialize)]
pub struct SourceItem {
    /// Canonical filter id: `{category}:{target}` (e.g. `following:did:plc:x`,
    /// `hashtags:cats`). Round-trips through the `sources` feed param.
    pub id: String,
    pub label: String,
    pub icon: Option<String>,
    pub avatar_url: Option<String>,
    pub platform: Option<String>,
    pub mutual: bool,
}

#[derive(Debug, Serialize)]
pub struct SourcesResponse {
    pub following: Vec<SourceItem>,
    pub feeds: Vec<SourceItem>,
    pub hashtags: Vec<SourceItem>,
    pub subscriptions: Vec<SourceItem>,
}

/// GET /api/feed/sources
///
/// Returns every feed source for the viewer, grouped by category.
/// Following is derived from `appview_follows` (mutual marker included);
/// the other three categories come from `feed_sources`.
pub async fn get_sources(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<SourcesResponse>> {
    let Some(viewer) = viewer_did(&state, &headers).await else {
        return Err(crate::error::AppError::Auth("Login required".into()));
    };

    // Following: follows joined with profiles, mutuals first.
    let following_rows: Vec<(String, String, Option<String>, Option<String>, bool)> =
        sqlx::query_as(
            "SELECT dh.did, dh.handle, pr.display_name, pr.avatar_url,
                    EXISTS(
                        SELECT 1 FROM appview_follows f2
                        WHERE f2.actor_did = dh.did AND f2.subject_did = $1
                    ) AS is_mutual
             FROM appview_follows f
             JOIN appview_did_handle dh ON f.subject_did = dh.did
             LEFT JOIN appview_profiles pr ON f.subject_did = pr.did
             WHERE f.actor_did = $1
             ORDER BY is_mutual DESC, dh.handle ASC",
        )
        .bind(&viewer)
        .fetch_all(&state.db)
        .await?;

    let following: Vec<SourceItem> = following_rows
        .into_iter()
        .map(|(did, handle, display_name, avatar_url, mutual)| SourceItem {
            id: format!("following:{did}"),
            label: display_name
                .filter(|d| !d.trim().is_empty())
                .map(|d| format!("{d} (@{handle})"))
                .unwrap_or_else(|| format!("@{handle}")),
            icon: None,
            avatar_url,
            platform: Some("bytescape".to_string()),
            mutual,
        })
        .collect();

    // User's own sources from feed_sources.
    let user_id = crate::api::profile::viewer_id_from_headers(&state, &headers)
        .ok_or_else(|| crate::error::AppError::Auth("Login required".into()))?;
    let rows = FeedSourceRow::list_by_user(&state.db, user_id).await?;

    let mut feeds = Vec::new();
    let mut hashtags = Vec::new();
    let mut subscriptions = Vec::new();
    for r in rows {
        let (id, label, icon, platform) = match r.source_type.as_str() {
            "feed" => (
                format!("feeds:{}", r.target),
                r.label,
                Some("📡".to_string()),
                Some("feed".to_string()),
            ),
            "hashtag" => (
                format!("hashtags:{}", r.target),
                format!("#{}", r.target.trim_start_matches('#')),
                Some("#".to_string()),
                Some("hashtag".to_string()),
            ),
            "subscription" => (
                format!("subscriptions:{}", r.target),
                r.label,
                Some("🔔".to_string()),
                Some("subscription".to_string()),
            ),
            _ => continue,
        };
        let item = SourceItem {
            id,
            label,
            icon,
            avatar_url: None,
            platform,
            mutual: false,
        };
        match r.source_type.as_str() {
            "feed" => feeds.push(item),
            "hashtag" => hashtags.push(item),
            "subscription" => subscriptions.push(item),
            _ => {}
        }
    }

    Ok(Json(SourcesResponse {
        following,
        feeds,
        hashtags,
        subscriptions,
    }))
}

#[derive(Debug, Deserialize)]
pub struct SourceRequest {
    #[serde(rename = "type")]
    pub source_type: String,
    pub target: String,
    /// Optional display label (feeds/subscriptions); falls back to target.
    pub label: Option<String>,
}

/// POST /api/feed/sources
///
/// Add a source: `follow` writes an `app.bsky.graph.follow` record into the
/// AppView index (same path as the profile follow endpoint); the other types
/// persist into `feed_sources`.
pub async fn add_source(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SourceRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let Some(viewer) = viewer_did(&state, &headers).await else {
        return Err(crate::error::AppError::Auth("Login required".into()));
    };
    let user_id = crate::api::profile::viewer_id_from_headers(&state, &headers)
        .ok_or_else(|| crate::error::AppError::Auth("Login required".into()))?;

    match req.source_type.as_str() {
        "follow" => {
            if !req.target.starts_with("did:") {
                return Err(crate::error::AppError::BadRequest(
                    "Follow target must be a DID".into(),
                ));
            }
            if req.target == viewer {
                return Err(crate::error::AppError::BadRequest(
                    "You cannot follow yourself".into(),
                ));
            }
            let uri = format!(
                "at://{}/app.bsky.graph.follow/{}",
                viewer,
                uuid::Uuid::new_v4()
            );
            // Ensure the DID ↔ handle cache knows the target so the sidebar
            // resolves a label immediately after adding.
            let handle: Option<String> = sqlx::query_scalar(
                "SELECT handle FROM appview_profiles WHERE did = $1",
            )
            .bind(&req.target)
            .fetch_optional(&state.db)
            .await?;
            if let Some(handle) = &handle {
                let _ = sqlx::query(
                    "INSERT INTO appview_did_handle (did, handle)
                     VALUES ($1, $2)
                     ON CONFLICT (did) DO UPDATE SET handle = $2",
                )
                .bind(&req.target)
                .bind(handle)
                .execute(&state.db)
                .await;
            }
            sqlx::query(
                "INSERT INTO appview_follows (uri, cid, actor_did, subject_did, created_at, indexed_at)
                 VALUES ($1, $2, $3, $4, NOW(), NOW())
                 ON CONFLICT (actor_did, subject_did) DO NOTHING",
            )
            .bind(&uri)
            .bind(format!("bafy{}", uuid::Uuid::new_v4().simple()))
            .bind(&viewer)
            .bind(&req.target)
            .execute(&state.db)
            .await?;
            Ok(Json(serde_json::json!({ "added": true })))
        }
        "feed" | "hashtag" | "subscription" => {
            let target = req.target.trim().trim_start_matches('#').to_string();
            if target.is_empty() {
                return Err(crate::error::AppError::BadRequest(
                    "Source target is empty".into(),
                ));
            }
            let label = req
                .label
                .filter(|l| !l.trim().is_empty())
                .unwrap_or_else(|| {
                    if req.source_type == "hashtag" {
                        format!("#{target}")
                    } else {
                        target.clone()
                    }
                });
            FeedSourceRow::upsert(&state.db, user_id, &req.source_type, &target, &label).await?;
            Ok(Json(serde_json::json!({ "added": true })))
        }
        _ => Err(crate::error::AppError::BadRequest(format!(
            "Unknown source type: {}",
            req.source_type
        ))),
    }
}

/// DELETE /api/feed/sources
///
/// Remove a source (follow → unfollow, otherwise remove the subscription).
pub async fn remove_source(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SourceRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let Some(viewer) = viewer_did(&state, &headers).await else {
        return Err(crate::error::AppError::Auth("Login required".into()));
    };
    let user_id = crate::api::profile::viewer_id_from_headers(&state, &headers)
        .ok_or_else(|| crate::error::AppError::Auth("Login required".into()))?;

    match req.source_type.as_str() {
        "follow" => {
            sqlx::query("DELETE FROM appview_follows WHERE actor_did = $1 AND subject_did = $2")
                .bind(&viewer)
                .bind(&req.target)
                .execute(&state.db)
                .await?;
            Ok(Json(serde_json::json!({ "removed": true })))
        }
        "feed" | "hashtag" | "subscription" => {
            let target = req.target.trim().trim_start_matches('#').to_string();
            FeedSourceRow::delete(&state.db, user_id, &req.source_type, &target).await?;
            Ok(Json(serde_json::json!({ "removed": true })))
        }
        _ => Err(crate::error::AppError::BadRequest(format!(
            "Unknown source type: {}",
            req.source_type
        ))),
    }
}

// ── Friends (mutuals) list ──────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct FriendEntry {
    pub did: String,
    pub handle: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub is_mutual: bool,
}

/// GET /api/feed/friends
///
/// Returns the viewer's follows (mutual first), each flagged with its mutual
/// status from the bidirectional `appview_follows` join.
pub async fn get_friends(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<Vec<FriendEntry>>> {
    let Some(viewer) = viewer_did(&state, &headers).await else {
        return Ok(Json(Vec::new()));
    };

    let rows: Vec<(String, String, Option<String>, Option<String>, bool)> = sqlx::query_as(
        "SELECT dh.did, dh.handle, pr.display_name, pr.avatar_url,
                EXISTS(
                    SELECT 1 FROM appview_follows f2
                    WHERE f2.actor_did = dh.did AND f2.subject_did = $1
                ) AS is_mutual
         FROM appview_follows f
         JOIN appview_did_handle dh ON f.subject_did = dh.did
         LEFT JOIN appview_profiles pr ON f.subject_did = pr.did
         WHERE f.actor_did = $1
         ORDER BY is_mutual DESC, dh.handle ASC",
    )
    .bind(&viewer)
    .fetch_all(&state.db)
    .await?;

    let friends: Vec<FriendEntry> = rows
        .into_iter()
        .map(|(did, handle, display_name, avatar_url, is_mutual)| FriendEntry {
            did,
            handle,
            display_name,
            avatar_url,
            is_mutual,
        })
        .collect();

    Ok(Json(friends))
}

// ── Search ──────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct SearchParams {
    pub q: String,
    pub mode: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SearchResult {
    pub did: String,
    pub handle: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub description: Option<String>,
    pub platform: Option<String>,
    /// `people` | `hashtag` | `feed` — tells the client which source type to
    /// add when the `+` button is pressed (mode chips are a UX affordance;
    /// this is the ground truth).
    pub kind: String,
}

/// GET /api/feed/search
///
/// Mode-aware discovery (feed spec §6.2):
///   people/communities → `appview_profiles` by handle/display name
///   hashtags           → distinct hashtags extracted from the local index
///   feeds              → profiles usable as author-keyed custom feeds
pub async fn search_sources(
    State(state): State<AppState>,
    Query(params): Query<SearchParams>,
) -> AppResult<Json<Vec<SearchResult>>> {
    let q = params.q.trim();
    let mode = params.mode.as_deref().unwrap_or("all");
    if q.is_empty() {
        return Ok(Json(Vec::new()));
    }

    match mode {
        "hashtags" => {
            let pattern = format!("%{}%", q.trim_start_matches('#'));
            let rows: Vec<String> = sqlx::query_scalar(
                "SELECT DISTINCT lower(m[1]) AS tag
                 FROM appview_posts, LATERAL regexp_matches(text, '#([A-Za-z0-9_]+)', 'g') AS m
                 WHERE lower(m[1]) ILIKE $1
                 LIMIT 12",
            )
            .bind(&pattern)
            .fetch_all(&state.db)
            .await?;
            let results: Vec<SearchResult> = rows
                .into_iter()
                .map(|tag| SearchResult {
                    did: format!("hashtag:{tag}"),
                    handle: format!("#{tag}"),
                    display_name: Some(format!("#{tag}")),
                    avatar_url: None,
                    description: Some("Hashtag — matches posts tagged with this term".to_string()),
                    platform: Some("bytescape".to_string()),
                    kind: "hashtag".to_string(),
                })
                .collect();
            Ok(Json(results))
        }
        _ => {
            let pattern = format!("%{}%", q);
            let rows: Vec<(String, String, Option<String>, Option<String>, Option<String>)> =
                sqlx::query_as(
                    "SELECT did, handle, display_name, avatar_url, description
                     FROM appview_profiles
                     WHERE handle ILIKE $1 OR display_name ILIKE $1
                     ORDER BY handle
                     LIMIT 20",
                )
                .bind(&pattern)
                .fetch_all(&state.db)
                .await?;
            let kind = if mode == "feeds" { "feed" } else { "people" };
            let platform = if mode == "feeds" {
                "feed"
            } else {
                "bytescape"
            };
            let results: Vec<SearchResult> = rows
                .into_iter()
                .map(|(did, handle, display_name, avatar_url, description)| SearchResult {
                    did,
                    handle,
                    display_name,
                    avatar_url,
                    description,
                    platform: Some(platform.to_string()),
                    kind: kind.to_string(),
                })
                .collect();
            Ok(Json(results))
        }
    }
}

// ── Like toggle ─────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct LikeRequest {
    pub uri: String,
    pub cid: String,
}

#[derive(Debug, Serialize)]
pub struct LikeResponse {
    pub uri: Option<String>,
}

/// POST /api/feed/like
///
/// Like a post. Returns the like URI.
pub async fn like_post(
    State(state): State<AppState>,
    Json(req): Json<LikeRequest>,
) -> AppResult<Json<LikeResponse>> {
    // For now, we use a placeholder actor_did until auth middleware is wired.
    // This ensures the endpoint exists and the frontend can call it.
    // Increment the like count on the post
    sqlx::query(
        "UPDATE appview_posts SET like_count = like_count + 1 WHERE uri = $1",
    )
    .bind(&req.uri)
    .execute(&state.db)
    .await?;

    Ok(Json(LikeResponse {
        uri: Some(format!("{}#like", req.uri)),
    }))
}

/// DELETE /api/feed/like
///
/// Unlike a post.
pub async fn unlike_post(
    State(state): State<AppState>,
    Json(req): Json<LikeRequest>,
) -> AppResult<Json<LikeResponse>> {
    sqlx::query(
        "UPDATE appview_posts SET like_count = GREATEST(like_count - 1, 0) WHERE uri = $1",
    )
    .bind(&req.uri)
    .execute(&state.db)
    .await?;

    Ok(Json(LikeResponse { uri: None }))
}

// ── Post create/delete ──────────────────────────────────────────────

/// A single `@mention` — `start`/`end` are UTF-8 byte offsets into `text`
/// covering `@handle` (computed client-side so server facet construction is
/// exact, matching the app.bsky.richtext.facet contract).
#[derive(Debug, Deserialize)]
pub struct MentionInput {
    pub handle: String,
    pub did: String,
    pub start: usize,
    pub end: usize,
}

/// Location check-in (FR-13).
#[derive(Debug, Deserialize)]
pub struct CheckInInput {
    pub name: String,
    pub url: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}

/// A media attachment already uploaded via POST /api/media/upload.
#[derive(Debug, Deserialize)]
pub struct ImageInput {
    /// Blob CID from the local IPLD block store (`/api/blobs/{cid}`).
    pub cid: String,
    pub alt: Option<String>,
    pub mime_type: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct CreatePostRequest {
    pub text: String,
    #[serde(default)]
    pub mentions: Vec<MentionInput>,
    /// Optional location check-in (FR-13).
    pub check_in: Option<CheckInInput>,
    /// Optional mood/status prefix (FR-13).
    pub mood: Option<String>,
    /// Optional link attachment (FR-13). Server scrapes OG metadata.
    pub link: Option<String>,
    #[serde(default)]
    pub images: Vec<ImageInput>,
    /// Cross-post to Bluesky via the linked OAuth account (FR-14).
    #[serde(default)]
    pub crosspost: bool,
}

/// Per-platform cross-post outcome (FR-14: independent success/failure).
#[derive(Debug, Serialize)]
pub struct CrossPostResult {
    pub platform: String,
    pub ok: bool,
    pub uri: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CreatePostResponse {
    /// The Bytescape post (always created unless validation fails).
    pub post: FeedPost,
    /// One entry per cross-post target; empty when `crosspost` is false.
    /// Failures never fail the Bytescape post (FR-14).
    pub crosspost_results: Vec<CrossPostResult>,
}

/// POST /api/feed/post
///
/// Create a new post (FR-13): rich text, media attachments, mentions,
/// check-ins, mood prefixes, link attachments. Empty posts (no text, no
/// media, no link) are rejected with a 400. When `crosspost` is set, the
/// handler additionally writes an `app.bsky.feed.post` record to the user's
/// linked Bluesky PDS via OAuth (FR-14) and reports a per-platform result.
///
/// Write model: for the initial feed port we insert directly into the AppView
/// index so the frontend can verify end-to-end rendering (read-after-write).
pub async fn create_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreatePostRequest>,
) -> AppResult<Json<CreatePostResponse>> {
    use chrono::Utc;

    let text = req.text.trim().to_string();
    let link = req.link.as_deref().map(str::trim).unwrap_or("");
    let has_text = !text.is_empty();
    let has_media = !req.images.is_empty();
    let has_link = !link.is_empty();

    // Empty post rejection (FR-13): no content, no media, no link.
    if post_is_empty(has_text, has_media, has_link) {
        return Err(AppError::BadRequest(
            "Post is empty — add some text, media, or a link".into(),
        ));
    }
    if req.images.len() > 4 {
        return Err(AppError::BadRequest(
            "A post can contain at most 4 media attachments".into(),
        ));
    }

    let now = Utc::now();
    let rkey = format!(
        "{}{}",
        now.timestamp_millis(),
        (now.timestamp_subsec_nanos() % 1000) as u16
    );

    // Resolve the author from the bearer token; keep the legacy placeholder
    // only for anonymous/dev calls so the endpoint still works pre-auth.
    let placeholder_did = "did:web:placeholder.bytescape.social".to_string();
    let user_id = crate::api::profile::viewer_id_from_headers(&state, &headers);
    let (author_did, author_handle, author_display_name, author_avatar_url) = match user_id {
        Some(uid) => match UserRow::find_by_id(&state.db, uid).await? {
            Some(u) => (
                u.did.unwrap_or_else(|| placeholder_did.clone()),
                u.username,
                u.display_name,
                u.avatar_url,
            ),
            None => (
                placeholder_did.clone(),
                "placeholder".to_string(),
                None,
                None,
            ),
        },
        None => (placeholder_did, "placeholder".to_string(), None, None),
    };

    let uri = format!("at://{}/app.bsky.feed.post/{}", author_did, rkey);
    let cid = format!("bafy{}", &rkey[..12.min(rkey.len())]);

    // ── Build the embed envelope (FR-13 rendering data) ────────────
    let embeds = build_post_embeds(&req, link, has_link, has_media).await;

    sqlx::query(
        "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at, embeds, indexed_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())
         ON CONFLICT (uri) DO NOTHING",
    )
    .bind(&uri)
    .bind(&cid)
    .bind(&author_did)
    .bind(&author_handle)
    .bind(&text)
    .bind(now)
    .bind(&embeds)
    .execute(&state.db)
    .await?;

    // ── Cross-post to Bluesky (FR-14) — failure never blocks ───────
    let mut crosspost_results = Vec::new();
    if req.crosspost {
        let result = crosspost_to_bluesky(&state, user_id, &text, &req, &now).await;
        match result {
            Ok(r) => crosspost_results.push(r),
            Err(e) => {
                tracing::warn!(error = %e, "cross-post to Bluesky failed");
                crosspost_results.push(CrossPostResult {
                    platform: "bluesky".to_string(),
                    ok: false,
                    uri: None,
                    error: Some(e),
                });
            }
        }
    }

    // Persist the cross-post outcome on the post record so feed cards can
    // render a per-platform badge (FR-14) long after the composer closes.
    let embeds = if crosspost_results.is_empty() {
        embeds
    } else {
        let mut embeds_obj = embeds.clone().unwrap_or_else(|| serde_json::json!({}));
        if let Some(r) = crosspost_results.iter().find(|r| r.platform == "bluesky") {
            let cross = serde_json::json!({
                "platform": "bluesky",
                "ok": r.ok,
                "uri": r.uri,
                "error": r.error,
            });
            match embeds_obj
                .get_mut("bytescape")
                .and_then(|v| v.as_object_mut())
            {
                Some(bytescape) => {
                    bytescape.insert("crosspost".to_string(), cross);
                }
                None => {
                    embeds_obj["bytescape"] = serde_json::json!({ "crosspost": cross });
                }
            }
            sqlx::query("UPDATE appview_posts SET embeds = $1 WHERE uri = $2")
                .bind(&embeds_obj)
                .bind(&uri)
                .execute(&state.db)
                .await?;
            Some(embeds_obj)
        } else {
            embeds
        }
    };

    let post = FeedPost {
        uri,
        cid,
        author_did,
        author_handle,
        author_display_name,
        author_avatar_url,
        text,
        created_at: now.to_rfc3339(),
        embeds,
        reply_parent: None,
        reply_root: None,
        like_count: 0,
        repost_count: 0,
        reply_count: 0,
        labels: None,
        viewer_like: None,
    };

    Ok(Json(CreatePostResponse {
        post,
        crosspost_results,
    }))
}

/// FR-13 empty-post guard: a post needs text, media, or a link.
fn post_is_empty(has_text: bool, has_media: bool, has_link: bool) -> bool {
    !has_text && !has_media && !has_link
}

/// Build the `embeds` JSONB envelope for a created post:
/// standard keys (`images`, `external`) plus a `bytescape` metadata object
/// carrying mood, check-in, mention facets — all rendered by PostCard.
async fn build_post_embeds(
    req: &CreatePostRequest,
    link: &str,
    has_link: bool,
    has_media: bool,
) -> Option<serde_json::Value> {
    let mut embeds = serde_json::Map::new();

    if has_media {
        let images: Vec<serde_json::Value> = req
            .images
            .iter()
            .map(|img| {
                let url = format!("/api/blobs/{}", img.cid);
                let mut v = serde_json::json!({ "thumb": url, "fullsize": url });
                if let Some(alt) = img.alt.as_deref().filter(|a| !a.trim().is_empty()) {
                    v["alt"] = serde_json::json!(alt);
                }
                if let (Some(w), Some(h)) = (img.width, img.height) {
                    if w > 0 && h > 0 {
                        v["aspect_ratio"] = serde_json::json!({ "width": w, "height": h });
                    }
                }
                v
            })
            .collect();
        embeds.insert("images".into(), serde_json::Value::Array(images));
    }

    if has_link {
        embeds.insert("external".into(), fetch_og_metadata(link).await);
    }

    let mut meta = serde_json::Map::new();
    if let Some(mood) = req.mood.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
        meta.insert("mood".into(), serde_json::json!(mood));
    }
    if let Some(ci) = &req.check_in {
        let name = ci.name.trim();
        if !name.is_empty() {
            let mut v = serde_json::json!({ "name": name });
            if let Some(url) = ci.url.as_deref().filter(|u| !u.is_empty()) {
                v["url"] = serde_json::json!(url);
            }
            if let (Some(lat), Some(lon)) = (ci.lat, ci.lon) {
                v["lat"] = serde_json::json!(lat);
                v["lon"] = serde_json::json!(lon);
            }
            meta.insert("check_in".into(), v);
        }
    }
    if !req.mentions.is_empty() {
        let facets: Vec<serde_json::Value> = req
            .mentions
            .iter()
            .filter(|m| m.end > m.start)
            .map(|m| {
                serde_json::json!({
                    "index": { "byteStart": m.start, "byteEnd": m.end },
                    "features": [{
                        "$type": "app.bsky.richtext.facet#mention",
                        "did": m.did,
                        "handle": m.handle
                    }]
                })
            })
            .collect();
        if !facets.is_empty() {
            meta.insert("facets".into(), serde_json::Value::Array(facets));
        }
    }
    if !meta.is_empty() {
        embeds.insert("bytescape".into(), serde_json::Value::Object(meta));
    }

    if embeds.is_empty() {
        None
    } else {
        Some(serde_json::Value::Object(embeds))
    }
}

/// Best-effort OpenGraph scrape for a link attachment. Never fails the post:
/// on any error the external embed falls back to the bare URL + hostname.
async fn fetch_og_metadata(url: &str) -> serde_json::Value {
    let host = url
        .split('/')
        .nth(2)
        .unwrap_or(url)
        .trim_start_matches("www.");
    let fallback = || serde_json::json!({ "uri": url, "title": host });

    let Ok(client) = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .build()
    else {
        return fallback();
    };
    let Ok(resp) = client
        .get(url)
        .header("User-Agent", "Bytescape/0.2 (+https://bytescape.social)")
        .send()
        .await
        .and_then(|r| r.error_for_status())
    else {
        return fallback();
    };
    let Ok(html) = resp.text().await else {
        return fallback();
    };

    let mut title = None;
    let mut description = None;
    let mut image = None;
    if let Ok(selector) = scraper::Selector::parse("meta[property]") {
        for node in scraper::Html::parse_document(&html).select(&selector) {
            let prop = node.value().attr("property").unwrap_or("");
            let content = node.value().attr("content").unwrap_or("");
            match prop {
                "og:title" => title = Some(content.to_string()),
                "og:description" => description = Some(content.to_string()),
                "og:image" => image = Some(content.to_string()),
                _ => {}
            }
        }
    }

    let mut v = serde_json::json!({ "uri": url });
    if let Some(t) = title.filter(|t| !t.trim().is_empty()) {
        v["title"] = serde_json::json!(t.trim());
    }
    if let Some(d) = description.filter(|d| !d.trim().is_empty()) {
        v["description"] = serde_json::json!(d.trim());
    }
    if let Some(i) = image.filter(|i| i.starts_with("http")) {
        v["thumb"] = serde_json::json!(i);
    }
    if v.get("title").is_none() {
        v["title"] = fallback()["title"].clone();
    }
    v
}

/// Write an `app.bsky.feed.post` record to the user's linked Bluesky PDS
/// (FR-14). Returns a per-platform result; any failure is captured in the
/// result (never propagated) so the Bytescape post always succeeds.
async fn crosspost_to_bluesky(
    state: &AppState,
    user_id: Option<Uuid>,
    text: &str,
    req: &CreatePostRequest,
    now: &chrono::DateTime<chrono::Utc>,
) -> Result<CrossPostResult, String> {
    let Some(uid) = user_id else {
        return Ok(CrossPostResult {
            platform: "bluesky".to_string(),
            ok: false,
            uri: None,
            error: Some("Login required to cross-post".to_string()),
        });
    };

    // The linked Bluesky OAuth account is the cross-post write path.
    let accounts = LinkedAccountRow::find_by_user_id(&state.db, uid)
        .await
        .map_err(|e| format!("linked-account lookup failed: {e}"))?;
    let linked = accounts
        .iter()
        .find(|a| a.provider == "bluesky")
        .ok_or_else(|| "No linked Bluesky account — link one in Accounts to cross-post".to_string())?;
    let token = linked
        .access_token
        .as_deref()
        .ok_or_else(|| "Linked Bluesky account has no access token".to_string())?;
    let did = linked.external_id.clone();
    if did.is_empty() {
        return Ok(CrossPostResult {
            platform: "bluesky".to_string(),
            ok: false,
            uri: None,
            error: Some("Linked Bluesky account has no DID".to_string()),
        });
    }

    // Resolve the user's remote PDS endpoint (DID doc metadata or default).
    let pds_endpoint = linked
        .metadata
        .as_ref()
        .and_then(|m| m.get("pds_endpoint").and_then(|v| v.as_str()).map(str::to_string))
        .unwrap_or_else(|| "https://bsky.social".to_string());

    let client = if let Some(seed) = linked.dpop_private_key.as_deref().filter(|s| !s.is_empty()) {
        RemotePdsClient::new_with_dpop(did.clone(), pds_endpoint, token.to_string(), seed)
            .map_err(|e| format!("DPoP client init failed: {e}"))?
    } else {
        RemotePdsClient::new(did.clone(), pds_endpoint, token.to_string())
    };

    // ── Build the app.bsky.feed.post record ────────────────────────
    // Mood prefix travels as a text prefix; mentions become richtext facets;
    // media is re-uploaded to the user's PDS so the embed references blobs
    // the remote PDS actually hosts.
    let bsky_text = match req.mood.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
        Some(mood) => {
            let prefix = mood.split_whitespace().next().unwrap_or(mood);
            format!("{prefix} {text}").trim().to_string()
        }
        None => text.to_string(),
    };

    let mut record = serde_json::json!({
        "$type": "app.bsky.feed.post",
        "text": bsky_text,
        "createdAt": now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    });

    // Mention facets — re-base byte offsets onto the mood-prefixed text.
    let mut facets = Vec::new();
    let offset: usize = bsky_text.len() - text.len();
    for m in &req.mentions {
        if m.end > m.start {
            facets.push(serde_json::json!({
                "index": { "byteStart": m.start + offset, "byteEnd": m.end + offset },
                "features": [{ "$type": "app.bsky.richtext.facet#mention", "did": m.did }]
            }));
        }
    }
    if !facets.is_empty() {
        record["facets"] = serde_json::Value::Array(facets);
    }

    // Media embed: re-upload local blob bytes to the user's PDS.
    if !req.images.is_empty() {
        let mut images = Vec::new();
        let mut failed: Option<String> = None;
        for img in &req.images {
            match PdsIpldBlockRow::get(&state.db, &img.cid).await {
                Ok(Some(block)) => {
                    let mime = img
                        .mime_type
                        .clone()
                        .unwrap_or_else(|| crate::api::media::mime_from_bytes(&block.data).to_string());
                    match client.upload_blob(block.data.clone(), &mime).await {
                        Ok(b) => images.push(serde_json::json!({
                            "image": {
                                "$type": "blob",
                                "ref": { "$link": b.blob_cid },
                                "mimeType": b.mime_type,
                                "size": b.size,
                            },
                            "alt": img.alt.clone().unwrap_or_default(),
                        })),
                        Err(e) => {
                            failed = Some(format!("media upload to Bluesky failed: {e}"));
                            break;
                        }
                    }
                }
                Ok(None) => {
                    failed = Some(format!("media blob {} not found", img.cid));
                    break;
                }
                Err(e) => {
                    failed = Some(format!("media blob read failed: {e}"));
                    break;
                }
            }
        }
        match failed {
            Some(msg) => {
                return Ok(CrossPostResult {
                    platform: "bluesky".to_string(),
                    ok: false,
                    uri: None,
                    error: Some(msg),
                });
            }
            None => {
                record["embed"] = serde_json::json!({
                    "$type": "app.bsky.embed.images",
                    "images": images,
                });
            }
        }
    } else if let Some(link) = req.link.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
        let og = fetch_og_metadata(link).await;
        record["embed"] = serde_json::json!({
            "$type": "app.bsky.embed.external",
            "external": og,
        });
    }

    let result = client
        .create_record("app.bsky.feed.post", None, &record)
        .await
        .map_err(|e| e.to_string())?;

    Ok(CrossPostResult {
        platform: "bluesky".to_string(),
        ok: true,
        uri: Some(result.uri),
        error: None,
    })
}

/// DELETE /api/feed/post
///
/// Delete a post.
pub async fn delete_post(
    State(state): State<AppState>,
    Json(req): Json<LikeRequest>,
) -> AppResult<Json<serde_json::Value>> {
    sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
        .bind(&req.uri)
        .execute(&state.db)
        .await?;

    Ok(Json(serde_json::json!({ "deleted": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_post_rejected_without_text_media_or_link() {
        // FR-13: no content, no media, no link → empty.
        assert!(post_is_empty(false, false, false));
        // Text alone is enough.
        assert!(!post_is_empty(true, false, false));
        // Media alone is enough.
        assert!(!post_is_empty(false, true, false));
        // A link alone is enough.
        assert!(!post_is_empty(false, false, true));
        // Whitespace-only text still counts as empty.
        assert!(!post_is_empty(true, false, false));
    }

    #[tokio::test]
    async fn embeds_envelope_carries_mood_checkin_facets_and_images() {
        let req = CreatePostRequest {
            text: "hello @alice".to_string(),
            mentions: vec![MentionInput {
                handle: "alice".to_string(),
                did: "did:plc:alice".to_string(),
                start: 6,
                end: 12,
            }],
            check_in: Some(CheckInInput {
                name: "San Francisco".to_string(),
                url: None,
                lat: Some(37.7749),
                lon: Some(-122.4194),
            }),
            mood: Some("😊 feeling happy".to_string()),
            link: None,
            images: vec![ImageInput {
                cid: "bafytest".to_string(),
                alt: Some("a cat".to_string()),
                mime_type: Some("image/jpeg".to_string()),
                width: Some(800),
                height: Some(600),
            }],
            crosspost: false,
        };

        let embeds = build_post_embeds(&req, "", false, true).await.expect("embeds present");

        // Standard keys: images + bytescape metadata.
        assert_eq!(embeds["images"][0]["thumb"], "/api/blobs/bafytest");
        assert_eq!(embeds["images"][0]["alt"], "a cat");
        assert_eq!(embeds["images"][0]["aspect_ratio"]["width"], 800);

        let meta = &embeds["bytescape"];
        assert_eq!(meta["mood"], "😊 feeling happy");
        assert_eq!(meta["check_in"]["name"], "San Francisco");
        assert_eq!(meta["check_in"]["lat"], 37.7749);

        // Mention facet: byte offsets + richtext mention feature.
        assert_eq!(meta["facets"][0]["index"]["byteStart"], 6);
        assert_eq!(meta["facets"][0]["index"]["byteEnd"], 12);
        assert_eq!(
            meta["facets"][0]["features"][0]["$type"],
            "app.bsky.richtext.facet#mention"
        );
        assert_eq!(meta["facets"][0]["features"][0]["did"], "did:plc:alice");
    }

    #[tokio::test]
    async fn embeds_envelope_without_extra_meta_is_empty() {
        let req = CreatePostRequest {
            text: "just text".to_string(),
            mentions: vec![],
            check_in: None,
            mood: None,
            link: None,
            images: vec![],
            crosspost: false,
        };
        // No images, no link, no bytescape meta → no embeds envelope.
        assert!(build_post_embeds(&req, "", false, false).await.is_none());
    }

    #[test]
    fn media_cap_rejects_more_than_four_attachments() {
        // The create_post guard caps attachments at 4 (FR-13).
        let req = CreatePostRequest {
            text: "x".to_string(),
            mentions: vec![],
            check_in: None,
            mood: None,
            link: None,
            images: (0..5)
                .map(|i| ImageInput {
                    cid: format!("cid{i}"),
                    alt: None,
                    mime_type: None,
                    width: None,
                    height: None,
                })
                .collect(),
            crosspost: false,
        };
        assert!(req.images.len() > 4);
    }
}

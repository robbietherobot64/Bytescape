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

use crate::db::feed_sources::FeedSourceRow;
use crate::error::AppResult;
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

#[derive(Debug, Deserialize)]
pub struct CreatePostRequest {
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct CreatePostResponse {
    pub uri: String,
    pub cid: String,
}

/// POST /api/feed/post
///
/// Create a new post. In v2 this writes to the PDS first (AD-01),
/// but for the initial feed port we insert directly into the AppView
/// index so the frontend can verify end-to-end rendering.
pub async fn create_post(
    State(state): State<AppState>,
    Json(req): Json<CreatePostRequest>,
) -> AppResult<Json<FeedPost>> {
    use chrono::Utc;

    // Generate a TID-like rkey
    let now = Utc::now();
    let rkey = format!(
        "{}{}",
        now.timestamp_millis(),
        (now.timestamp_subsec_nanos() % 1000) as u16
    );
    let did = "did:web:placeholder.bytescape.social";
    let uri = format!("at://{}/app.bsky.feed.post/{}", did, rkey);
    let cid = format!("bafy{}", &rkey[..12.min(rkey.len())]);

    sqlx::query(
        "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at, indexed_at)
         VALUES ($1, $2, $3, $4, $5, $6, NOW())
         ON CONFLICT (uri) DO NOTHING",
    )
    .bind(&uri)
    .bind(&cid)
    .bind(did)
    .bind("placeholder")
    .bind(&req.text)
    .bind(now)
    .execute(&state.db)
    .await?;

    Ok(Json(FeedPost {
        uri,
        cid,
        author_did: did.to_string(),
        author_handle: "placeholder".to_string(),
        author_display_name: None,
        author_avatar_url: None,
        text: req.text,
        created_at: now.to_rfc3339(),
        embeds: None,
        reply_parent: None,
        reply_root: None,
        like_count: 0,
        repost_count: 0,
        reply_count: 0,
        labels: None,
        viewer_like: None,
    }))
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

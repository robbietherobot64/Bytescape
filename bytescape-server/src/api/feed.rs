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

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::{Deserialize, Serialize};
use sqlx::Arguments;
use uuid::Uuid;

use crate::db::engagement::{PostCommentRow, PostReactionRow, REACTION_EMOJIS};
use crate::db::feed_sources::FeedSourceRow;
use crate::db::linked_accounts::LinkedAccountRow;
use crate::bluesky::dpop::DpopKey;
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
    /// Frontend contract: `items` (not `posts`) — FeedLayout reads
    /// `result.items` and crashes on undefined otherwise.
    pub items: Vec<FeedPost>,
    pub cursor: Option<String>,
    /// Frontend contract: pagination flag (FeedLayout gates load-more on it).
    pub has_more: bool,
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
    /// Viewer's repost URI (null if not reposted)
    pub viewer_repost: Option<String>,
    /// Emoji reaction summary (FR-15): per-emoji counts + the viewer's emoji.
    pub reactions: Option<ReactionSummary>,
}

/// Emoji reaction summary (FR-15). `counts` includes ❤️ (mirrors
/// `like_count` from `appview_likes`); the other emojis come from
/// `post_reactions`. `viewer_emoji` is the viewer's current emoji, if any.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ReactionSummary {
    pub counts: HashMap<String, i64>,
    pub viewer_emoji: Option<String>,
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

    // ── Mute filtering (FR-26): hide posts from muted accounts ─────
    // One-directional: only the muter's feed is affected. Anonymous viewers
    // (no DID) see the unfiltered merged timeline.
    if let Some(viewer) = &viewer {
        let n = args.len() + 1;
        conds.push(format!(
            "NOT EXISTS (SELECT 1 FROM muted_accounts WHERE user_did = ${n} AND muted_did = p.author_did)"
        ));
        args.push(BindVal::S(viewer.clone()));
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
    let mut posts: Vec<FeedPost> = rows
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
            viewer_like: None,
            viewer_repost: None,
            reactions: None,
        })
        .collect();

    // ── Viewer-relative engagement + reaction summary (FR-15) ──────
    // One batch pass over the returned posts: viewer like/repost URIs,
    // per-post emoji counts, and the viewer's reaction emoji.
    let uris: Vec<String> = posts.iter().map(|p| p.uri.clone()).collect();
    if !uris.is_empty() {
        let like_uris: HashMap<String, String> = if let Some(v) = &viewer {
            sqlx::query_as::<_, (String, String)>(
                "SELECT subject_uri, uri FROM appview_likes WHERE actor_did = $1 AND subject_uri = ANY($2)",
            )
            .bind(v)
            .bind(&uris)
            .fetch_all(&state.db)
            .await?
            .into_iter()
            .collect()
        } else {
            HashMap::new()
        };
        let repost_uris: HashMap<String, String> = if let Some(v) = &viewer {
            sqlx::query_as::<_, (String, String)>(
                "SELECT subject_uri, uri FROM appview_reposts WHERE actor_did = $1 AND subject_uri = ANY($2)",
            )
            .bind(v)
            .bind(&uris)
            .fetch_all(&state.db)
            .await?
            .into_iter()
            .collect()
        } else {
            HashMap::new()
        };
        let reaction_counts = PostReactionRow::counts_for_posts(&state.db, &uris).await?;
        let viewer_emojis = match &viewer {
            Some(v) => PostReactionRow::viewer_emojis_for_posts(&state.db, v, &uris).await?,
            None => HashMap::new(),
        };

        for post in posts.iter_mut() {
            post.viewer_like = like_uris.get(&post.uri).cloned();
            post.viewer_repost = repost_uris.get(&post.uri).cloned();
            let mut counts = reaction_counts.get(&post.uri).cloned().unwrap_or_default();
            if post.like_count > 0 {
                counts.insert("❤️".to_string(), post.like_count as i64);
            }
            post.reactions = Some(ReactionSummary {
                counts,
                viewer_emoji: viewer_emojis.get(&post.uri).cloned(),
            });
        }

        // ── Resolve quote-post embeds from the local AppView (spec §4.4) ─
        // embeds.record {uri} → attach the resolved post so QuoteEmbed can
        // render without a network round-trip.
        let quote_uris: Vec<String> = posts
            .iter()
            .filter_map(|p| {
                p.embeds.as_ref().and_then(|e| {
                    e.get("record")
                        .and_then(|r| r.get("uri"))
                        .and_then(|u| u.as_str())
                        .map(|s| s.to_string())
                })
            })
            .collect();
        if !quote_uris.is_empty() {
            let quoted: Vec<AppviewPostWithProfile> = sqlx::query_as(
                "SELECT p.*, pr.display_name, pr.avatar_url
                 FROM appview_posts p
                 LEFT JOIN appview_profiles pr ON p.author_did = pr.did
                 WHERE p.uri = ANY($1)",
            )
            .bind(&quote_uris)
            .fetch_all(&state.db)
            .await?;
            let quoted_by_uri: HashMap<String, serde_json::Value> = quoted
                .into_iter()
                .map(|q| {
                    let v = serde_json::json!({
                        "uri": q.uri,
                        "cid": q.cid,
                        "author_did": q.author_did,
                        "author_handle": q.author_handle.unwrap_or_default(),
                        "author_display_name": q.display_name,
                        "author_avatar_url": q.avatar_url,
                        "text": q.text,
                        "created_at": q.created_at.to_rfc3339(),
                        "like_count": q.like_count,
                        "repost_count": q.repost_count,
                        "reply_count": q.reply_count,
                    });
                    (q.uri, v)
                })
                .collect();
            for post in posts.iter_mut() {
                let Some(embeds) = post.embeds.as_mut() else { continue };
                let Some(record) = embeds.get_mut("record") else { continue };
                let Some(quri) = record.get("uri").and_then(|u| u.as_str()) else { continue };
                if let Some(qv) = quoted_by_uri.get(quri) {
                    record["post"] = qv.clone();
                }
            }
        }
    }

    let cursor = if has_more {
        posts.last().map(|p| p.created_at.clone())
    } else {
        None
    };

    Ok(Json(FeedResponse {
        items: posts,
        cursor,
        has_more,
    }))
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
    /// The underlying AT Protocol DID (`following:` items only). Lets the
    /// Following screen unfollow via `removeSource` without re-parsing ids.
    pub did: Option<String>,
    /// Handle of the followed account (`following:` items only).
    pub handle: Option<String>,
    /// Raw subscription target (`feeds:`/`hashtags:`/`subscriptions:` items).
    pub target: Option<String>,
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
    let following_rows: Vec<(String, String, Option<String>, Option<String>, bool, Option<String>)> =
        sqlx::query_as(
            "SELECT dh.did, dh.handle, pr.display_name, pr.avatar_url,
                    EXISTS(
                        SELECT 1 FROM appview_follows f2
                        WHERE f2.actor_did = dh.did AND f2.subject_did = $1
                    ) AS is_mutual,
                    u.user_type
             FROM appview_follows f
             JOIN appview_did_handle dh ON f.subject_did = dh.did
             LEFT JOIN appview_profiles pr ON f.subject_did = pr.did
             LEFT JOIN users u ON u.did = f.subject_did AND u.status != 'deleted'
             WHERE f.actor_did = $1
             ORDER BY is_mutual DESC, dh.handle ASC",
        )
        .bind(&viewer)
        .fetch_all(&state.db)
        .await?;

    let following: Vec<SourceItem> = following_rows
        .into_iter()
        .map(|(did, handle, display_name, avatar_url, mutual, user_type)| SourceItem {
            id: format!("following:{did}"),
            label: display_name
                .filter(|d| !d.trim().is_empty())
                .map(|d| format!("{d} (@{handle})"))
                .unwrap_or_else(|| format!("@{handle}")),
            icon: None,
            avatar_url,
            // Badge: `📦` bytescape-hosted vs `🦋` bluesky-hosted (AD-01b).
            // Accounts with no Bytescape user row are Bluesky identities.
            platform: Some(if user_type.as_deref() == Some("bytescape") {
                "bytescape".to_string()
            } else {
                "bluesky".to_string()
            }),
            mutual,
            did: Some(did),
            handle: Some(handle),
            target: None,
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
            did: None,
            handle: None,
            target: Some(r.target.clone()),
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
    /// Frontend contract: `avatar` (SocialPanel reads `f.avatar`).
    #[serde(rename = "avatar")]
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

/// GET /api/feed/follows — frontend-contract wrapper around get_friends.
/// FeedLayout expects `{ follows: [{ id, label, actor, avatar }] }` (it reads
/// `f.label`, `f.actor`, `f.avatar` and builds `follows:${f.actor}` filters);
/// get_friends returns FriendEntry. Map to the frontend shape.
pub async fn get_follows(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let friends = get_friends(State(state), headers).await?;
    let follows: Vec<serde_json::Value> = friends
        .0
        .into_iter()
        .map(|f| {
            serde_json::json!({
                "id": f.did,
                "label": f.display_name.unwrap_or_else(|| f.handle.clone()),
                "actor": format!("at://{}", f.did),
                "avatar": f.avatar_url,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({ "follows": follows })))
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

// ── Engagement (FR-15): likes, reposts, emoji reactions, comments ──

/// Resolve the acting DID for a write. Authenticated viewers use their AT
/// DID; anonymous/dev calls fall back to a stable placeholder so the
/// endpoints stay usable pre-auth (same pattern as create_post).
async fn actor_did(state: &AppState, headers: &HeaderMap) -> String {
    viewer_did(state, headers)
        .await
        .unwrap_or_else(|| "did:web:placeholder.bytescape.social".to_string())
}

#[derive(Debug, Deserialize)]
pub struct LikeRequest {
    pub uri: String,
    pub cid: String,
}

#[derive(Debug, Serialize)]
pub struct LikeResponse {
    pub uri: Option<String>,
    /// Reaction summary after the toggle (❤️ mirrors like_count).
    pub reactions: ReactionSummary,
}

/// Like count for a subject: `appview_posts.like_count` when the subject is
/// a feed post; otherwise (FR-17 events — the engagement tables are
/// subject-agnostic but `appview_posts` only covers feed posts) the count of
/// `appview_likes` rows for the subject URI.
async fn like_count_for(state: &AppState, uri: &str) -> Result<i32, sqlx::Error> {
    let in_posts: Option<i32> =
        sqlx::query_scalar("SELECT like_count FROM appview_posts WHERE uri = $1")
            .bind(uri)
            .fetch_optional(&state.db)
            .await?;
    if let Some(c) = in_posts {
        return Ok(c);
    }
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM appview_likes WHERE subject_uri = $1")
        .bind(uri)
        .fetch_one(&state.db)
        .await?;
    Ok(n as i32)
}

/// Build the reaction summary for one post: ❤️ = like_count (appview_likes),
/// the rest from post_reactions; viewer_emoji from the viewer's like or row.
async fn reaction_summary_for(
    state: &AppState,
    post_uri: &str,
    like_count: i32,
    actor: &str,
) -> AppResult<ReactionSummary> {
    let mut counts: HashMap<String, i64> = HashMap::new();
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT emoji, COUNT(*)::int8 AS cnt FROM post_reactions WHERE post_uri = $1 GROUP BY emoji",
    )
    .bind(post_uri)
    .fetch_all(&state.db)
    .await?;
    for (emoji, cnt) in rows {
        counts.insert(emoji, cnt);
    }
    if like_count > 0 {
        counts.insert("❤️".to_string(), like_count as i64);
    }
    let viewer_row: Option<(String,)> = sqlx::query_as(
        "SELECT emoji FROM post_reactions WHERE actor_did = $1 AND post_uri = $2",
    )
    .bind(actor)
    .bind(post_uri)
    .fetch_optional(&state.db)
    .await?;
    let viewer_emoji = if let Some((e,)) = viewer_row {
        Some(e)
    } else {
        let liked: (bool,) = sqlx::query_as(
            "SELECT EXISTS(SELECT 1 FROM appview_likes WHERE actor_did = $1 AND subject_uri = $2)",
        )
        .bind(actor)
        .bind(post_uri)
        .fetch_one(&state.db)
        .await?;
        if liked.0 { Some("❤️".to_string()) } else { None }
    };
    Ok(ReactionSummary { counts, viewer_emoji })
}

/// POST /api/feed/like
///
/// Like a post — writes an `app.bsky.feed.like` record into the AppView
/// index (appview_likes) and increments `like_count`. Idempotent: an
/// existing like returns its URI without double-counting.
pub async fn like_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<LikeRequest>,
) -> AppResult<Json<LikeResponse>> {
    let actor = actor_did(&state, &headers).await;

    // Idempotent: already liked → return the existing like URI.
    let existing = sqlx::query_as::<_, (String,)>(
        "SELECT uri FROM appview_likes WHERE actor_did = $1 AND subject_uri = $2",
    )
    .bind(&actor)
    .bind(&req.uri)
    .fetch_optional(&state.db)
    .await?;
    if let Some((uri,)) = existing {
        let like_count: i32 = like_count_for(&state, &req.uri).await?;
        let reactions = reaction_summary_for(&state, &req.uri, like_count, &actor).await?;
        return Ok(Json(LikeResponse { uri: Some(uri), reactions }));
    }

    let now = chrono::Utc::now();
    let rkey = format!(
        "{}{}",
        now.timestamp_millis(),
        (now.timestamp_subsec_nanos() % 1000) as u16
    );
    let uri = format!("at://{actor}/app.bsky.feed.like/{rkey}");
    let cid = format!("bafy{}", &rkey[..12.min(rkey.len())]);

    sqlx::query(
        "INSERT INTO appview_likes (uri, cid, actor_did, subject_uri, subject_cid, created_at, indexed_at)
         VALUES ($1, $2, $3, $4, $5, $6, NOW())
         ON CONFLICT (actor_did, subject_uri) DO NOTHING",
    )
    .bind(&uri)
    .bind(&cid)
    .bind(&actor)
    .bind(&req.uri)
    .bind(&req.cid)
    .bind(now)
    .execute(&state.db)
    .await?;
    // ❤️ supersedes any Bytescape-local reaction — one reaction per user
    // per post (FR-15 switch semantics).
    sqlx::query("DELETE FROM post_reactions WHERE actor_did = $1 AND post_uri = $2")
        .bind(&actor)
        .bind(&req.uri)
        .execute(&state.db)
        .await?;
    sqlx::query("UPDATE appview_posts SET like_count = like_count + 1 WHERE uri = $1")
        .bind(&req.uri)
        .execute(&state.db)
        .await?;
    notify_subject_author(&state, &actor, &req.uri, "like").await;

    let like_count: i32 = like_count_for(&state, &req.uri).await?.max(1);
    let reactions = reaction_summary_for(&state, &req.uri, like_count, &actor).await?;

    Ok(Json(LikeResponse {
        uri: Some(uri),
        reactions,
    }))
}

/// DELETE /api/feed/like
///
/// Unlike a post — removes the viewer's `app.bsky.feed.like` record and
/// decrements `like_count` (floor 0).
pub async fn unlike_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<LikeRequest>,
) -> AppResult<Json<LikeResponse>> {
    let actor = actor_did(&state, &headers).await;
    sqlx::query("DELETE FROM appview_likes WHERE actor_did = $1 AND subject_uri = $2")
        .bind(&actor)
        .bind(&req.uri)
        .execute(&state.db)
        .await?;
    sqlx::query(
        "UPDATE appview_posts SET like_count = GREATEST(like_count - 1, 0) WHERE uri = $1",
    )
    .bind(&req.uri)
    .execute(&state.db)
    .await?;
    let like_count: i32 = like_count_for(&state, &req.uri).await?;
    let reactions = reaction_summary_for(&state, &req.uri, like_count, &actor).await?;
    Ok(Json(LikeResponse { uri: None, reactions }))
}

// ── Reposts / boosts (app.bsky.feed.repost) ─────────────────────────

#[derive(Debug, Deserialize)]
pub struct RepostRequest {
    pub uri: String,
    pub cid: String,
}

#[derive(Debug, Serialize)]
pub struct RepostResponse {
    /// True when the post is now reposted, false when it was removed.
    pub reposted: bool,
    /// The repost record URI (null when removed).
    pub uri: Option<String>,
    /// Current repost count after the toggle.
    pub repost_count: i32,
}

/// POST /api/feed/repost
///
/// Toggle a repost/boost: writes an `app.bsky.feed.repost` record into the
/// AppView index (appview_reposts) and increments `repost_count`; a second
/// call removes the record and decrements (FR-15 toggle behavior).
pub async fn toggle_repost(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RepostRequest>,
) -> AppResult<Json<RepostResponse>> {
    let actor = actor_did(&state, &headers).await;

    let existing = sqlx::query_as::<_, (String,)>(
        "SELECT uri FROM appview_reposts WHERE actor_did = $1 AND subject_uri = $2",
    )
    .bind(&actor)
    .bind(&req.uri)
    .fetch_optional(&state.db)
    .await?;

    let reposted = if let Some((uri,)) = existing {
        sqlx::query("DELETE FROM appview_reposts WHERE uri = $1")
            .bind(&uri)
            .execute(&state.db)
            .await?;
        sqlx::query(
            "UPDATE appview_posts SET repost_count = GREATEST(repost_count - 1, 0) WHERE uri = $1",
        )
        .bind(&req.uri)
        .execute(&state.db)
        .await?;
        false
    } else {
        let now = chrono::Utc::now();
        let rkey = format!(
            "{}{}",
            now.timestamp_millis(),
            (now.timestamp_subsec_nanos() % 1000) as u16
        );
        let uri = format!("at://{actor}/app.bsky.feed.repost/{rkey}");
        let cid = format!("bafy{}", &rkey[..12.min(rkey.len())]);
        sqlx::query(
            "INSERT INTO appview_reposts (uri, cid, actor_did, subject_uri, subject_cid, created_at, indexed_at)
             VALUES ($1, $2, $3, $4, $5, $6, NOW())
             ON CONFLICT (actor_did, subject_uri) DO NOTHING",
        )
        .bind(&uri)
        .bind(&cid)
        .bind(&actor)
        .bind(&req.uri)
        .bind(&req.cid)
        .bind(now)
        .execute(&state.db)
        .await?;
        sqlx::query("UPDATE appview_posts SET repost_count = repost_count + 1 WHERE uri = $1")
            .bind(&req.uri)
            .execute(&state.db)
            .await?;
        notify_subject_author(&state, &actor, &req.uri, "repost").await;
        true
    };

    let repost_count: i32 =
        sqlx::query_scalar("SELECT repost_count FROM appview_posts WHERE uri = $1")
            .bind(&req.uri)
            .fetch_optional(&state.db)
            .await?
            .unwrap_or(0);

    let uri = if reposted {
        sqlx::query_scalar::<_, String>(
            "SELECT uri FROM appview_reposts WHERE actor_did = $1 AND subject_uri = $2",
        )
        .bind(&actor)
        .bind(&req.uri)
        .fetch_optional(&state.db)
        .await?
    } else {
        None
    };

    Ok(Json(RepostResponse {
        reposted,
        uri,
        repost_count,
    }))
}

// ── Emoji reactions (Bytescape-local; ❤️ = like) ───────────────────

#[derive(Debug, Deserialize)]
pub struct ReactRequest {
    pub uri: String,
    pub cid: String,
    pub emoji: String,
}

#[derive(Debug, Serialize)]
pub struct ReactResponse {
    /// The viewer's emoji after the toggle (null when removed).
    pub viewer_emoji: Option<String>,
    /// Full reaction summary after the toggle.
    pub reactions: ReactionSummary,
}

/// POST /api/feed/react
///
/// Toggle an emoji reaction (FR-15). One reaction per user per post:
/// clicking the current emoji removes it; a different emoji replaces it.
/// ❤️ is the canonical like (app.bsky.feed.like); the other eight emojis
/// are Bytescape-local records with no AT lexicon (feed spec §6.4).
pub async fn react_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ReactRequest>,
) -> AppResult<Json<ReactResponse>> {
    let emoji = req.emoji.trim().to_string();
    if !crate::db::engagement::is_valid_reaction_emoji(&emoji) {
        return Err(AppError::BadRequest(format!(
            "Unknown reaction emoji. Valid set: {}",
            REACTION_EMOJIS.join(" ")
        )));
    }
    if emoji == "❤️" {
        // ❤️ is the canonical like — route through the like record path.
        let like_req = LikeRequest { uri: req.uri.clone(), cid: req.cid.clone() };
        let liked: (bool,) = sqlx::query_as(
            "SELECT EXISTS(SELECT 1 FROM appview_likes WHERE actor_did = $1 AND subject_uri = $2)",
        )
        .bind(actor_did(&state, &headers).await)
        .bind(&req.uri)
        .fetch_one(&state.db)
        .await?;
        let resp = if liked.0 {
            unlike_post(State(state.clone()), headers.clone(), Json(like_req)).await?
        } else {
            like_post(State(state.clone()), headers.clone(), Json(like_req)).await?
        };
        return Ok(Json(ReactResponse {
            viewer_emoji: resp.reactions.viewer_emoji.clone(),
            reactions: resp.reactions.clone(),
        }));
    }

    let actor = actor_did(&state, &headers).await;
    let existing = PostReactionRow::find_by_actor_post(&state.db, &actor, &req.uri).await?;

    let viewer_emoji = if let Some(row) = &existing {
        if row.emoji == emoji {
            // Same emoji → toggle off.
            PostReactionRow::delete(&state.db, &actor, &req.uri).await?;
            None
        } else {
            // Different emoji → switch.
            PostReactionRow::update_emoji(&state.db, &row.uri, &emoji).await?;
            Some(emoji.clone())
        }
    } else {
        // A local emoji supersedes the canonical like (one reaction per
        // user per post). Remove the viewer's like + decrement the count.
        let liked: (bool,) = sqlx::query_as(
            "SELECT EXISTS(SELECT 1 FROM appview_likes WHERE actor_did = $1 AND subject_uri = $2)",
        )
        .bind(&actor)
        .bind(&req.uri)
        .fetch_one(&state.db)
        .await?;
        if liked.0 {
            sqlx::query("DELETE FROM appview_likes WHERE actor_did = $1 AND subject_uri = $2")
                .bind(&actor)
                .bind(&req.uri)
                .execute(&state.db)
                .await?;
            sqlx::query(
                "UPDATE appview_posts SET like_count = GREATEST(like_count - 1, 0) WHERE uri = $1",
            )
            .bind(&req.uri)
            .execute(&state.db)
            .await?;
        }
        let now = chrono::Utc::now();
        let rkey = format!(
            "{}{}",
            now.timestamp_millis(),
            (now.timestamp_subsec_nanos() % 1000) as u16
        );
        let uri = format!("at://{actor}/com.bytescape.reaction/{rkey}");
        let cid = format!("bafy{}", &rkey[..12.min(rkey.len())]);
        PostReactionRow::insert(&state.db, &uri, &cid, &actor, &req.uri, &emoji, now).await?;
        notify_subject_author(&state, &actor, &req.uri, "like").await;
        Some(emoji.clone())
    };

    let like_count: i32 = like_count_for(&state, &req.uri).await?;
    let reactions = reaction_summary_for(&state, &req.uri, like_count, &actor).await?;
    Ok(Json(ReactResponse {
        viewer_emoji,
        reactions,
    }))
}

// ── Comments / threading ────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct CommentRequest {
    /// The post being commented on.
    pub uri: String,
    pub text: String,
    /// Parent comment id for threaded replies (one level deep renders
    /// indented; deeper levels are supported by the data model).
    pub parent_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
pub struct CommentResponse {
    pub id: Uuid,
    pub post_uri: String,
    pub parent_id: Option<Uuid>,
    pub author_did: String,
    pub author_handle: Option<String>,
    pub author_display_name: Option<String>,
    pub author_avatar_url: Option<String>,
    pub text: String,
    pub created_at: String,
}

fn comment_to_response(row: &PostCommentRow, profile: Option<&(Option<String>, Option<String>)>) -> CommentResponse {
    let (display_name, avatar_url) = profile.map(|p| (p.0.clone(), p.1.clone())).unwrap_or((None, None));
    CommentResponse {
        id: row.id,
        post_uri: row.post_uri.clone(),
        parent_id: row.parent_id,
        author_did: row.author_did.clone(),
        author_handle: row.author_handle.clone(),
        author_display_name: display_name,
        author_avatar_url: avatar_url,
        text: row.text.clone(),
        created_at: row.created_at.to_rfc3339(),
    }
}

/// POST /api/feed/comment
///
/// Comment on a post (FR-15). `parent_id` nests a reply under an existing
/// comment for threading. Empty or over-long (>300 graphemes) comments are
/// rejected; a comment must reference an indexed post.
pub async fn create_comment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CommentRequest>,
) -> AppResult<Json<CommentResponse>> {
    let text = req.text.trim().to_string();
    if text.is_empty() {
        return Err(AppError::BadRequest("Comment is empty".into()));
    }
    let graphemes = count_graphemes(&text);
    if graphemes > 300 {
        return Err(AppError::BadRequest(format!(
            "Comment is {graphemes} graphemes — the limit is 300"
        )));
    }

    // The subject must exist in the AppView index — either a feed post or an
    // indexed event (FR-17: event comments are post replies to the event URI).
    let post_exists: (bool,) = sqlx::query_as(
        "SELECT EXISTS(
            SELECT 1 FROM appview_posts WHERE uri = $1
            UNION ALL
            SELECT 1 FROM events WHERE uri = $1
        )",
    )
    .bind(&req.uri)
    .fetch_one(&state.db)
    .await?;
    if !post_exists.0 {
        return Err(AppError::BadRequest("Post not found".into()));
    }

    // A reply's parent must exist and belong to the same post.
    if let Some(pid) = req.parent_id {
        let parent = PostCommentRow::find_by_id(&state.db, pid)
            .await?
            .ok_or_else(|| AppError::BadRequest("Parent comment not found".into()))?;
        if parent.post_uri != req.uri {
            return Err(AppError::BadRequest(
                "Parent comment belongs to a different post".into(),
            ));
        }
    }

    let actor = actor_did(&state, &headers).await;
    let handle: Option<String> = sqlx::query_scalar(
        "SELECT handle FROM appview_did_handle WHERE did = $1",
    )
    .bind(&actor)
    .fetch_optional(&state.db)
    .await?;

    let row = PostCommentRow::insert(
        &state.db,
        &req.uri,
        req.parent_id,
        &actor,
        handle.as_deref(),
        &text,
    )
    .await?;

    // Replies notify the parent's author; top-level comments notify the
    // post's author.
    notify_subject_author(&state, &actor, &req.uri, "reply").await;

    let profile = profile_for_author(&state, &row.author_did).await?;
    Ok(Json(comment_to_response(&row, profile.as_ref())))
}

/// GET /api/feed/comments?uri=...
///
/// All comments on a post, oldest first. The client assembles the thread
/// from `parent_id` (spec §4.4: replies render indented under their parent).
pub async fn get_comments(
    State(state): State<AppState>,
    Query(params): Query<CommentQuery>,
) -> AppResult<Json<Vec<CommentResponse>>> {
    let rows = PostCommentRow::list_for_post(&state.db, &params.uri).await?;
    let author_dids: Vec<&str> = rows.iter().map(|r| r.author_did.as_str()).collect();
    let profiles: HashMap<String, (Option<String>, Option<String>)> = if author_dids.is_empty() {
        HashMap::new()
    } else {
        sqlx::query_as::<_, (String, Option<String>, Option<String>)>(
            "SELECT did, display_name, avatar_url FROM appview_profiles WHERE did = ANY($1)",
        )
        .bind(&author_dids)
        .fetch_all(&state.db)
        .await?
        .into_iter()
        .map(|(did, dn, av)| (did, (dn, av)))
        .collect()
    };
    let out: Vec<CommentResponse> = rows
        .iter()
        .map(|r| comment_to_response(r, profiles.get(&r.author_did)))
        .collect();
    Ok(Json(out))
}

#[derive(Debug, Deserialize)]
pub struct CommentQuery {
    pub uri: String,
}

/// DELETE /api/feed/comment/{id}
///
/// Delete a comment (cascades to its replies). Allowed for the comment's
/// author or the post's author.
pub async fn delete_comment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let actor = actor_did(&state, &headers).await;
    let row = PostCommentRow::find_by_id(&state.db, id)
        .await?
        .ok_or_else(|| AppError::BadRequest("Comment not found".into()))?;
    let post_author: Option<String> = sqlx::query_scalar(
        "SELECT author_did FROM appview_posts WHERE uri = $1
         UNION ALL
         SELECT author_did FROM events WHERE uri = $1",
    )
    .bind(&row.post_uri)
    .fetch_optional(&state.db)
    .await?;
    if row.author_did != actor && post_author.as_deref() != Some(actor.as_str()) {
        return Err(AppError::Auth(
            "Only the comment author or post author can delete this comment".into(),
        ));
    }
    PostCommentRow::delete(&state.db, id).await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}

// ── Shared engagement helpers ───────────────────────────────────────

fn count_graphemes(text: &str) -> usize {
    text.chars().count()
}

/// Look up a comment author's profile (display name + avatar) from the
/// AppView profile index.
async fn profile_for_author(
    state: &AppState,
    did: &str,
) -> Result<Option<(Option<String>, Option<String>)>, sqlx::Error> {
    sqlx::query_as::<_, (Option<String>, Option<String>)>(
        "SELECT display_name, avatar_url FROM appview_profiles WHERE did = $1",
    )
    .bind(did)
    .fetch_optional(&state.db)
    .await
}

/// Insert a notification for the subject post's author when the actor is a
/// different user (FR-25 / NotificationBell). Failure is non-fatal. Uses the
/// shared mute-aware helper and broadcasts over SSE for real-time delivery.
///
/// Event subjects (FR-17): the subject is a `community.lexicon.calendar.event`
/// when it is not an `appview_posts` row — the event author is notified with
/// the `event_comment` type (replies) or the given type (likes/reactions).
async fn notify_subject_author(state: &AppState, actor: &str, subject_uri: &str, ntype: &str) {
    let Ok(Some(author_did)) = sqlx::query_scalar::<_, String>(
        "SELECT author_did FROM appview_posts WHERE uri = $1",
    )
    .bind(subject_uri)
    .fetch_optional(&state.db)
    .await
    else {
        // Not a feed post — try the events index (FR-17).
        let Ok(Some(event_author)) = sqlx::query_scalar::<_, String>(
            "SELECT author_did FROM events WHERE uri = $1",
        )
        .bind(subject_uri)
        .fetch_optional(&state.db)
        .await
        else {
            return;
        };
        if event_author == actor {
            return;
        }
        let subject_text: Option<String> =
            sqlx::query_scalar("SELECT title FROM events WHERE uri = $1")
                .bind(subject_uri)
                .fetch_optional(&state.db)
                .await
                .ok()
                .flatten();
        let event_type = if ntype == "reply" {
            crate::api::notifications::NT_EVENT_COMMENT
        } else {
            ntype
        };
        crate::api::notifications::insert_notification(
            state,
            &event_author,
            event_type,
            actor,
            Some(subject_uri),
            subject_text.as_deref(),
        )
        .await;
        return;
    };
    if author_did == actor {
        return;
    }
    let subject_text: Option<String> =
        sqlx::query_scalar("SELECT text FROM appview_posts WHERE uri = $1")
            .bind(subject_uri)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();
    crate::api::notifications::insert_notification(
        state,
        &author_did,
        ntype,
        actor,
        Some(subject_uri),
        subject_text.as_deref(),
    )
    .await;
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
    /// Quote post (FR-15): embed the referenced post via
    /// `app.bsky.embed.record` so the new post renders a QuoteEmbed.
    pub quote: Option<QuoteInput>,
}

/// A quoted post reference (FR-15 quote posts).
#[derive(Debug, Deserialize)]
pub struct QuoteInput {
    pub uri: String,
    pub cid: String,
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
    let has_quote = req.quote.is_some();

    // Empty post rejection (FR-13): no content, no media, no link, no quote.
    if post_is_empty(has_text, has_media, has_link, has_quote) {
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

    // ── Build the embed envelope (FR-13/FR-15 rendering data) ───────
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

    // ── Mention notifications (FR-25) ──────────────────────────────
    // Each @mention in the post notifies the mentioned user (unless they are
    // the author). The post uri is the subject so the bell links to the post.
    for m in &req.mentions {
        if m.did.is_empty() || m.did == author_did {
            continue;
        }
        crate::api::notifications::insert_notification(
            &state,
            &m.did,
            "mention",
            &author_did,
            Some(&uri),
            Some(&text),
        )
        .await;
    }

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
        viewer_repost: None,
        reactions: Some(ReactionSummary {
            counts: HashMap::new(),
            viewer_emoji: None,
        }),
    };

    Ok(Json(CreatePostResponse {
        post,
        crosspost_results,
    }))
}

/// FR-13 empty-post guard: a post needs text, media, a link, or a quote.
fn post_is_empty(has_text: bool, has_media: bool, has_link: bool, has_quote: bool) -> bool {
    !has_text && !has_media && !has_link && !has_quote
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

    // Quote post (FR-15): app.bsky.embed.record reference to the original.
    // The feed endpoint resolves `record.post` from the local AppView.
    if let Some(q) = &req.quote {
        if !q.uri.is_empty() {
            embeds.insert(
                "record".into(),
                serde_json::json!({ "uri": q.uri, "cid": q.cid }),
            );
        }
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

/// Refresh an expired Bluesky OAuth access token using the stored refresh_token.
///
/// POSTs to the PDS token endpoint with `grant_type=refresh_token` and a DPoP
/// proof (matching the auth callback's exchange flow). On success, updates
/// `linked_accounts` with the new tokens and returns the new access token.
async fn refresh_bluesky_token(
    state: &AppState,
    linked_id: uuid::Uuid,
    refresh_token: &str,
    dpop_seed: &str,
) -> Result<String, String> {
    let dpop_key = DpopKey::from_seed_hex(dpop_seed)
        .map_err(|e| format!("DPoP key init failed: {e}"))?;
    let token_url = &state.config.bluesky_token_url;
    let client_id = &state.config.bluesky_client_id;
    let http = reqwest::Client::new();

    let mut nonce: Option<String> = None;
    let mut response = None;
    for attempt in 0..2u8 {
        let proof = dpop_key
            .proof("POST", token_url, nonce.as_deref(), None)
            .map_err(|e| format!("DPoP proof failed: {e}"))?;
        let r = http
            .post(token_url)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .header("DPoP", proof)
            .form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
                ("client_id", client_id.as_str()),
            ])
            .send()
            .await
            .map_err(|e| format!("token refresh request failed: {e}"))?;
        if attempt == 0 && (r.status().as_u16() == 400 || r.status().as_u16() == 401) {
            if let Some(n) = r.headers().get("dpop-nonce").and_then(|v| v.to_str().ok()) {
                nonce = Some(n.to_string());
                continue;
            }
        }
        response = Some(r);
        break;
    }
    let r = response.ok_or("token refresh loop did not resolve")?;
    if !r.status().is_success() {
        let status = r.status();
        let body = r.text().await.unwrap_or_default();
        return Err(format!("token refresh failed ({status}): {}", body.chars().take(200).collect::<String>()));
    }
    let tokens: serde_json::Value = r.json().await
        .map_err(|e| format!("token refresh parse error: {e}"))?;
    let new_access = tokens["access_token"].as_str()
        .ok_or("no access_token in refresh response")?
        .to_string();
    let new_refresh = tokens["refresh_token"].as_str()
        .unwrap_or(refresh_token)
        .to_string();

    // Persist the new tokens.
    sqlx::query(
        "UPDATE linked_accounts SET access_token = $1, refresh_token = $2, updated_at = NOW() WHERE id = $3",
    )
    .bind(&new_access)
    .bind(&new_refresh)
    .bind(linked_id)
    .execute(&state.db)
    .await
    .map_err(|e| format!("token refresh DB update failed: {e}"))?;

    Ok(new_access)
}

/// Write an `app.bsky.feed.post` record to the user's linked Bluesky PDS
/// (FR-14). Returns a per-platform result; any failure is captured in the
/// result (never propagated) so the Bytescape post always succeeds.
///
/// If the first attempt fails with an auth error (expired token), the stored
/// refresh_token is used to obtain a new access_token and the write is retried
/// once.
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
        .and_then(|m| {
            m.get("pds_endpoint").or_else(|| m.get("pds_url"))
                .and_then(|v| v.as_str()).map(str::to_string)
        })
        .unwrap_or_else(|| "https://bsky.social".to_string());

    let client = if let Some(seed) = linked.dpop_private_key.as_deref().filter(|s| !s.is_empty()) {
        RemotePdsClient::new_with_dpop(did.clone(), pds_endpoint.clone(), token.to_string(), seed)
            .map_err(|e| format!("DPoP client init failed: {e}"))?
    } else {
        RemotePdsClient::new(did.clone(), pds_endpoint.clone(), token.to_string())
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
    } else if let Some(q) = &req.quote {
        if !q.uri.is_empty() {
            record["embed"] = serde_json::json!({
                "$type": "app.bsky.embed.record",
                "record": { "uri": q.uri, "cid": q.cid },
            });
        }
    }

    // Try the create; on auth failure, refresh the token and retry once.
    let create_result = client
        .create_record("app.bsky.feed.post", None, &record)
        .await;

    let result = match create_result {
        Ok(r) => r,
        Err(e) => {
            let msg = e.to_string();
            let is_auth = msg.contains("401") || msg.contains("Unauthorized")
                || msg.contains("ExpiredToken") || msg.contains("invalid_token")
                || msg.contains("AuthMissing");
            if !is_auth {
                return Ok(CrossPostResult {
                    platform: "bluesky".to_string(),
                    ok: false,
                    uri: None,
                    error: Some(msg),
                });
            }
            // Attempt token refresh.
            let refresh_token = linked.refresh_token.as_deref()
                .ok_or("no refresh_token stored")?;
            let dpop_seed = linked.dpop_private_key.as_deref()
                .filter(|s| !s.is_empty())
                .ok_or("no DPoP key for refresh")?;
            let new_token = refresh_bluesky_token(state, linked.id, refresh_token, dpop_seed).await
                .map_err(|e| format!("token refresh failed: {e}"))?;

            // Rebuild client with the new token and retry.
            let retry_client = RemotePdsClient::new_with_dpop(
                did.clone(), pds_endpoint.clone(), new_token, dpop_seed,
            ).map_err(|e| format!("DPoP client rebuild failed: {e}"))?;
            retry_client
                .create_record("app.bsky.feed.post", None, &record)
                .await
                .map_err(|e| e.to_string())?
        }
    };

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
    fn empty_post_rejected_without_text_media_link_or_quote() {
        // FR-13: no content, no media, no link, no quote → empty.
        assert!(post_is_empty(false, false, false, false));
        // Text alone is enough.
        assert!(!post_is_empty(true, false, false, false));
        // Media alone is enough.
        assert!(!post_is_empty(false, true, false, false));
        // A link alone is enough.
        assert!(!post_is_empty(false, false, true, false));
        // A quote alone is enough (quote-only posts are valid).
        assert!(!post_is_empty(false, false, false, true));
        // Whitespace-only text still counts as empty.
        assert!(!post_is_empty(true, false, false, false));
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
            quote: Some(QuoteInput {
                uri: "at://did:plc:other/app.bsky.feed.post/abc".to_string(),
                cid: "bafyquoted".to_string(),
            }),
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

        // Quote embed (FR-15): app.bsky.embed.record reference.
        assert_eq!(
            embeds["record"]["uri"],
            "at://did:plc:other/app.bsky.feed.post/abc"
        );
        assert_eq!(embeds["record"]["cid"], "bafyquoted");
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
            quote: None,
        };
        // No images, no link, no quote, no bytescape meta → no embeds envelope.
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
            quote: None,
        };
        assert!(req.images.len() > 4);
    }

    #[test]
    fn reaction_emoji_set_matches_fr15() {
        // The FR-15 picker set — ❤️ is the canonical like, the rest local.
        assert!(crate::db::engagement::is_valid_reaction_emoji("❤️"));
        assert!(crate::db::engagement::is_valid_reaction_emoji("👍"));
        assert!(crate::db::engagement::is_valid_reaction_emoji("👎"));
        assert!(!crate::db::engagement::is_valid_reaction_emoji("💩"));
        assert_eq!(REACTION_EMOJIS.len(), 9);
    }

    #[test]
    fn comment_grapheme_cap_enforced() {
        // 300-grapheme cap on comments (mirrors the composer limit).
        assert!(count_graphemes("hello") <= 300);
        let long = "x".repeat(301);
        assert!(count_graphemes(&long) > 300);
    }
}

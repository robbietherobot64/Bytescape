//! API — Feed routes.
//!
//! GET /api/feed                 — Aggregated feed from all linked sources
//! GET /api/feed/bluesky         — Bluesky home timeline
//! GET /api/feed/mastodon        — Mastodon home timeline
//! GET /api/feed/hashtag?tag=X   — Search hashtag across platforms
//! GET /api/feed/search?q=X      — Search across platforms
//! GET /api/discover             — Trending/discover content

use std::time::Duration;

use axum::{
    extract::{Query, State},
    http::HeaderMap,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::api::interest_sources;
use crate::{auth, db, error::AppError, oauth, AppState};

// ---------------------------------------------------------------------------
// Local AppView search — queries appview_posts table (relay firehose index)
// ---------------------------------------------------------------------------

/// Fetch recent AppView posts (trending Bluesky content) — used as fallback when feed is empty
async fn appview_recent(pool: &sqlx::PgPool, limit: i64) -> Vec<FeedPost> {
    // Simple query WITHOUT NSFW text filters (too slow with 20+ NOT ILIKE on 5M rows)
    // NSFW text filtering is done in Rust after fetching
    let rows = sqlx::query_as::<_, (String, String, String, Option<String>, Option<chrono::DateTime<chrono::Utc>>, Option<serde_json::Value>, Option<String>)>(
        r#"SELECT uri, cid, author_did, text, created_at, embeds, author_handle
           FROM appview_posts
           WHERE reply_parent IS NULL AND text IS NOT NULL AND text != ''
             AND (labels IS NULL OR labels::text NOT LIKE '%nsfw%'
                  AND labels::text NOT LIKE '%porn%'
                  AND labels::text NOT LIKE '%sexual%'
                  AND labels::text NOT LIKE '%!warn%')
           ORDER BY created_at DESC NULLS LAST
           LIMIT $1"#,
    )
    .bind(limit * 3) // fetch 3x more to compensate for NSFW filtering in Rust
    .fetch_all(pool)
    .await
    .unwrap_or_else(|e| { tracing::error!("[FEED] appview_recent query error: {}", e); vec![] });

    // NSFW hashtag filter in Rust (much faster than 20+ SQL NOT ILIKE)
    const NSFW_TAGS: &[&str] = &["#nsfw", "#porn", "#adultcontent", "#sexual", "#nude", "#lewd",
        "#18plus", "#xxx", "#boobs", "#nipples", "#pussy", "#dick",
        "#anal", "#cum", "#gayporn", "#furrynsfw", "#rule34", "#onlyfans"];

    let filtered: Vec<_> = rows.into_iter().filter(|row| {
        let text = &row.3;
        if let Some(t) = text {
            let lower = t.to_lowercase();
            !NSFW_TAGS.iter().any(|tag| lower.contains(tag))
        } else { false }
    }).take(limit as usize).collect();

    let did_set: Vec<String> = filtered.iter().map(|(_, _, did, _, _, _, _)| did.clone()).collect();
    let handle_map = resolve_handles_map(pool, &did_set).await;

    filtered.into_iter().map(|(uri, cid, did, text, created, embeds, author_handle)| {
        let display_handle = author_handle
            .as_deref().filter(|s| !s.is_empty()).map(|s| s.to_string())
            .or_else(|| handle_map.get(&did).map(|s| s.clone()))
            .unwrap_or_else(|| "unknown".to_string());

        let mut media = vec![];
        let mut embed_info = vec![];
        if let Some(ref emb) = embeds {
            if let Some(arr) = emb.as_array() {
                for e in arr {
                    let etype = e.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    match etype {
                        "image" => {
                            let img_cid = e.get("cid").and_then(|v| v.as_str()).unwrap_or("");
                            if !img_cid.is_empty() {
                                media.push(MediaAttachment {
                                    url: format!("https://cdn.bsky.app/img/feed_fullsize/plain/{}/{}@jpeg", did, img_cid),
                                    thumbnail_url: Some(format!("https://cdn.bsky.app/img/feed_thumbnail/plain/{}/{}@jpeg", did, img_cid)),
                                    mime_type: Some("image/jpeg".to_string()),
                                    width: None, height: None, alt_text: None,
                                });
                            }
                        }
                        "video" => {
                            let vid_cid = e.get("cid").and_then(|v| v.as_str()).unwrap_or("");
                            if !vid_cid.is_empty() {
                                media.push(MediaAttachment {
                                    url: format!("https://video.bsky.app/watch/{}/{}/playlist.m3u8", did, vid_cid),
                                    thumbnail_url: None,
                                    mime_type: Some("video/mp4".to_string()),
                                    width: None, height: None, alt_text: None,
                                });
                            }
                        }
                        "link" => {
                            let url = e.get("url").and_then(|v| v.as_str()).unwrap_or("");
                            let title = e.get("title").and_then(|v| v.as_str());
                            let desc = e.get("description").and_then(|v| v.as_str());
                            let thumb = e.get("thumbnail").and_then(|v| v.as_str()).filter(|s| !s.is_empty());
                            embed_info.push(EmbedInfo {
                                kind: "link".to_string(), url: url.to_string(),
                                title: title.map(|s| s.to_string()), description: desc.map(|s| s.to_string()),
                                thumbnail: thumb.map(|s| s.to_string()),
                            });
                        }
                        "quote" => {
                            let quote_uri = e.get("uri").and_then(|v| v.as_str()).unwrap_or("");
                            if !quote_uri.is_empty() {
                                embed_info.push(EmbedInfo {
                                    kind: "quote".to_string(), url: quote_uri.to_string(),
                                    title: None, description: None, thumbnail: None,
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        FeedPost {
            id: uri.clone(), source: "bluesky".to_string(),
            author: AuthorInfo { handle: format!("@{}", display_handle), display_name: None, avatar: None },
            content: text.unwrap_or_default(),
            content_type: if !media.is_empty() { "image" } else { "short" }.to_string(),
            media, embeds: embed_info,
            likes_count: 0, shares_count: 0, replies_count: 0,
            created_at: created.map(|c| c.to_rfc3339()).unwrap_or_default(),
            url: Some(uri.clone()), thread_id: Some(format!("bluesky:{}", uri)),
            start_time: None, end_time: None, location: None,
            display_name: None, action_text: None, group_name: None,
            reaction_counts: None, user_reaction: None,
            cid: Some(cid), author_url: Some(format!("https://bsky.app/profile/{}", did)),
            reposted_by: None, boosted_by: None, quoted_post_uri: None,
            is_reshare: Some(false), original_post: None,
            is_own: None, is_following: None, follow_pending: None,
            cross_posts: vec![], author_external_id: Some(did),
        }
    }).collect()
}

async fn appview_search(
    pool: &sqlx::PgPool,
    query: &str,
    limit: i64,
    cursor: Option<(&str, &str)>,
) -> Vec<FeedPost> {
    let hashtag_pattern = format!("%#{}%", query.replace('%', "\\%").replace('_', "\\_"));
    
    let rows = if let Some((ca, uri)) = cursor {
        sqlx::query_as::<_, (String, String, String, Option<String>, Option<chrono::DateTime<chrono::Utc>>, Option<serde_json::Value>, Option<serde_json::Value>, Option<String>)>(
            r#"SELECT uri, cid, author_did, text, created_at, embeds, labels, author_handle
               FROM appview_posts
               WHERE text ILIKE $1 AND text IS NOT NULL AND text != ''
                 AND reply_parent IS NULL
                 AND (labels IS NULL OR labels::text NOT LIKE '%nsfw%'
                      AND labels::text NOT LIKE '%porn%'
                      AND labels::text NOT LIKE '%sexual%'
                      AND labels::text NOT LIKE '%!warn%')
                 AND (created_at, uri) < ($3::timestamptz, $4::text)
               ORDER BY created_at DESC NULLS LAST
               LIMIT $2"#,
        )
        .bind(&hashtag_pattern)
        .bind(limit)
        .bind(ca)
        .bind(uri)
        .fetch_all(pool)
        .await
        .unwrap_or_default()
    } else {
        sqlx::query_as::<_, (String, String, String, Option<String>, Option<chrono::DateTime<chrono::Utc>>, Option<serde_json::Value>, Option<serde_json::Value>, Option<String>)>(
            r#"SELECT uri, cid, author_did, text, created_at, embeds, labels, author_handle
               FROM appview_posts
               WHERE text ILIKE $1 AND text IS NOT NULL AND text != ''
                 AND reply_parent IS NULL
                 AND (labels IS NULL OR labels::text NOT LIKE '%nsfw%'
                      AND labels::text NOT LIKE '%porn%'
                      AND labels::text NOT LIKE '%sexual%'
                      AND labels::text NOT LIKE '%!warn%')
               ORDER BY created_at DESC NULLS LAST
               LIMIT $2"#,
        )
        .bind(&hashtag_pattern)
        .bind(limit)
        .fetch_all(pool)
        .await
        .unwrap_or_default()
    };

    // NSFW text filtering in Rust (much faster than 20+ SQL NOT ILIKE)
    const NSFW_TAGS: &[&str] = &["#nsfw", "#porn", "#adultcontent", "#sexual", "#nude", "#lewd",
        "#18plus", "#xxx", "#boobs", "#nipples", "#pussy", "#dick",
        "#anal", "#cum", "#gayporn", "#furrynsfw", "#rule34", "#onlyfans"];
    let rows: Vec<_> = rows.into_iter().filter(|row| {
        let text = &row.3;
        if let Some(t) = text {
            let lower = t.to_lowercase();
            !NSFW_TAGS.iter().any(|tag| lower.contains(tag))
        } else { false }
    }).collect();

    // Pre-resolve handles for all DIDs in the result set
    // DISABLED: resolve_handles_map hits public.api.bsky.app which returns 403 from Hetzner IP.
    // Handle resolution happens in the AppView consumer instead. Posts without a handle show as @unknown.
    let handle_map: std::collections::HashMap<String, String> = std::collections::HashMap::new();

    rows.into_iter().map(|(uri, cid, did, text, created, embeds, _labels, author_handle)| {
        let display_handle = author_handle
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .or_else(|| handle_map.get(&did).map(|s| s.clone()))
            .unwrap_or_else(|| "unknown".to_string());
        
        // Parse embeds into MediaAttachment + EmbedInfo
        let mut media = vec![];
        let mut embed_info = vec![];
        if let Some(ref emb) = embeds {
            if let Some(arr) = emb.as_array() {
                for e in arr {
                    let etype = e.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    match etype {
                        "image" => {
                            let cid = e.get("cid").and_then(|v| v.as_str()).unwrap_or("");
                            let alt = e.get("alt").and_then(|v| v.as_str()).unwrap_or("");
                            let img_url = format!("https://cdn.bsky.app/img/feed_fullsize/plain/{}/{}@jpeg", did, cid);
                            let thumb_url = format!("https://cdn.bsky.app/img/feed_thumbnail/plain/{}/{}@jpeg", did, cid);
                            media.push(MediaAttachment {
                                url: img_url,
                                thumbnail_url: Some(thumb_url),
                                mime_type: Some("image/jpeg".to_string()),
                                width: None, height: None,
                                alt_text: if alt.is_empty() { None } else { Some(alt.to_string()) },
                            });
                        }
                        "video" => {
                            let cid = e.get("cid").and_then(|v| v.as_str()).unwrap_or("");
                            if !cid.is_empty() {
                                // HLS playlist URL: https://cdn.bsky.app/hls/{did}/{cid}/playlist.m3u8
                                let video_url = format!("https://video.bsky.app/watch/{}/{}/playlist.m3u8", did, cid);
                                let thumb_cid = e.get("thumbnail_cid").and_then(|v| v.as_str()).unwrap_or("");
                                let thumb_url = if !thumb_cid.is_empty() {
                                    Some(format!("https://cdn.bsky.app/img/feed_thumbnail/plain/{}/{}@jpeg", did, thumb_cid))
                                } else { None };
                                media.push(MediaAttachment {
                                    url: video_url,
                                    thumbnail_url: thumb_url,
                                    mime_type: Some("video/mp4".to_string()),
                                    width: None, height: None,
                                    alt_text: None,
                                });
                            }
                        }
                        "quote" => {
                            let uri = e.get("uri").and_then(|v| v.as_str()).unwrap_or("");
                            if !uri.is_empty() {
                                embed_info.push(EmbedInfo {
                                    kind: "quote".to_string(),
                                    url: uri.to_string(),
                                    title: None,
                                    description: None,
                                    thumbnail: None,
                                });
                            }
                        }
                        "link" => {
                            let url = e.get("url").and_then(|v| v.as_str()).unwrap_or("");
                            let title = e.get("title").and_then(|v| v.as_str());
                            let desc = e.get("description").and_then(|v| v.as_str());
                            let thumb = e.get("thumbnail").and_then(|v| v.as_str()).filter(|s| !s.is_empty());
                            embed_info.push(EmbedInfo {
                                kind: "link".to_string(),
                                url: url.to_string(),
                                title: title.map(|s| s.to_string()),
                                description: desc.map(|s| s.to_string()),
                                thumbnail: thumb.map(|s| s.to_string()),
                            });
                        }
                        _ => {}
                    }
                }
            }
        }
        
        FeedPost {
            id: uri.clone(),
            source: "bluesky".to_string(),
            author: AuthorInfo {
                handle: format!("@{}", display_handle),
                display_name: None,
                avatar: None,
            },
            content: text.unwrap_or_default(),
            content_type: if !media.is_empty() { "image" } else { "short" }.to_string(),
            media,
            embeds: embed_info,
            likes_count: 0, shares_count: 0, replies_count: 0,
            created_at: created.map(|c| c.to_rfc3339()).unwrap_or_default(),
            url: Some(uri.clone()),
            thread_id: Some(format!("bluesky:{}", uri)),
            start_time: None, end_time: None, location: None, display_name: None, action_text: None, group_name: None,
            reaction_counts: None, user_reaction: None,
            cid: Some(cid),
            author_url: Some(format!("https://bsky.app/profile/{}", did)),
            reposted_by: None, boosted_by: None, quoted_post_uri: None,
            is_reshare: Some(false), original_post: None,
            is_own: None, is_following: None, follow_pending: None,
            cross_posts: vec![], author_external_id: Some(did),
        }
    }).collect()
}

/// Batch-resolve DIDs to handles. Returns a HashMap of DID → handle.
async fn resolve_handles_map(pool: &sqlx::PgPool, dids: &[String]) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    
    if dids.is_empty() { return map; }
    
    // Get handles from local mapping table
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT did, handle FROM appview_did_handle WHERE did = ANY($1)"
    )
    .bind(dids)
    .fetch_all(pool)
    .await
    .unwrap_or_default();
    
    let unresolved: Vec<String> = dids.iter()
        .filter(|d| !rows.iter().any(|(rd, _)| rd == *d))
        .cloned()
        .collect();
    
    for (did, handle) in rows {
        if let Some(h) = handle {
            map.insert(did, h);
        }
    }
    
    if unresolved.is_empty() { return map; }
    
    // Batch-resolve via Bluesky AppView getProfiles (max 25 actors per request)
    let url = format!(
        "https://public.api.bsky.app/xrpc/app.bsky.actor.getProfiles?{}",
        unresolved.iter().take(25).map(|d| format!("actors={}", d)).collect::<Vec<_>>().join("&")
    );
    
    if let Ok(resp) = reqwest::get(&url).await {
        if let Ok(profiles) = resp.json::<serde_json::Value>().await {
            if let Some(arr) = profiles["profiles"].as_array() {
                for profile in arr {
                    let did = profile["did"].as_str().unwrap_or("");
                    let handle = profile["handle"].as_str().unwrap_or("");
                    if !did.is_empty() && !handle.is_empty() {
                        map.insert(did.to_string(), handle.to_string());
                        // Only update the mapping table, NOT all posts
                        let _ = sqlx::query("INSERT INTO appview_did_handle (did, handle, resolved_at) VALUES ($1, $2, now()) ON CONFLICT (did) DO UPDATE SET handle = EXCLUDED.handle")
                            .bind(did).bind(handle)
                            .execute(pool).await;
                    }
                }
            }
        }
    }
    
    map
}

async fn appview_author_feed(pool: &sqlx::PgPool, did: &str, limit: i64) -> Vec<FeedPost> {
    let rows = sqlx::query_as::<_, (String, String, Option<String>, Option<chrono::DateTime<chrono::Utc>>, Option<serde_json::Value>, Option<String>)>(
        r#"SELECT uri, cid, text, created_at, embeds, author_handle
           FROM appview_posts
           WHERE author_did = $1 AND reply_parent IS NULL
           ORDER BY created_at DESC NULLS LAST
           LIMIT $2"#,
    )
    .bind(did)
    .bind(limit)
    .fetch_all(pool)
    .await
    .unwrap_or_default();

    let dids = vec![did.to_string()];
    let handle_map = resolve_handles_map(pool, &dids).await;
    let resolved_handle = handle_map.get(did).cloned().unwrap_or_else(|| did.to_string());

    rows.into_iter().map(|(uri, cid, text, created, embeds, author_handle)| {
        let display_handle = author_handle
            .as_deref().filter(|s| !s.is_empty()).map(|s| s.to_string())
            .unwrap_or_else(|| resolved_handle.clone());

        // Parse embeds into MediaAttachment + EmbedInfo
        let mut media = vec![];
        let mut embed_info = vec![];
        if let Some(ref emb) = embeds {
            if let Some(arr) = emb.as_array() {
                for e in arr {
                    let etype = e.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    if etype == "image" {
                        let img_cid = e.get("cid").and_then(|v| v.as_str()).unwrap_or("");
                        if !img_cid.is_empty() {
                            media.push(MediaAttachment {
                                url: format!("https://cdn.bsky.app/img/feed_fullsize/plain/{}/{}@jpeg", did, img_cid),
                                thumbnail_url: Some(format!("https://cdn.bsky.app/img/feed_thumbnail/plain/{}/{}@jpeg", did, img_cid)),
                                mime_type: Some("image/jpeg".to_string()),
                                width: None, height: None, alt_text: None,
                            });
                        }
                    } else if etype == "video" {
                        let vid_cid = e.get("cid").and_then(|v| v.as_str()).unwrap_or("");
                        if !vid_cid.is_empty() {
                            media.push(MediaAttachment {
                                url: format!("https://video.bsky.app/watch/{}/{}/playlist.m3u8", did, vid_cid),
                                thumbnail_url: None,
                                mime_type: Some("video/mp4".to_string()),
                                width: None, height: None, alt_text: None,
                            });
                        }
                    } else if etype == "quote" {
                        let quote_uri = e.get("uri").and_then(|v| v.as_str()).unwrap_or("");
                        if !quote_uri.is_empty() {
                            embed_info.push(EmbedInfo {
                                kind: "quote".to_string(), url: quote_uri.to_string(),
                                title: None, description: None, thumbnail: None,
                            });
                        }
                    } else if etype == "link" {
                        let url = e.get("url").and_then(|v| v.as_str()).unwrap_or("");
                        let title = e.get("title").and_then(|v| v.as_str());
                        let desc = e.get("description").and_then(|v| v.as_str());
                        let thumb = e.get("thumbnail").and_then(|v| v.as_str()).filter(|s| !s.is_empty());
                        embed_info.push(EmbedInfo {
                            kind: "link".to_string(), url: url.to_string(),
                            title: title.map(|s| s.to_string()), description: desc.map(|s| s.to_string()),
                            thumbnail: thumb.map(|s| s.to_string()),
                        });
                    }
                }
            }
        }

        FeedPost {
            id: uri.clone(),
            source: "bluesky".to_string(),
            author: AuthorInfo {
                handle: format!("@{}", display_handle),
                display_name: None,
                avatar: None,
            },
            content: text.unwrap_or_default(),
            content_type: if !media.is_empty() { "image" } else { "short" }.to_string(),
            media, embeds: embed_info,
            likes_count: 0,
            shares_count: 0,
            replies_count: 0,
            created_at: created.map(|c| c.to_rfc3339()).unwrap_or_default(),
            url: Some(uri.clone()),
            thread_id: Some(format!("bluesky:{}", uri)),
            start_time: None, end_time: None, location: None, display_name: None, action_text: None, group_name: None,
            reaction_counts: None,
            user_reaction: None,
            cid: Some(cid),
            author_url: Some(format!("https://bsky.app/profile/{}", did)),
            reposted_by: None,
            boosted_by: None,
            quoted_post_uri: None,
            is_reshare: Some(false),
            original_post: None,
            is_own: None,
            is_following: None,
            follow_pending: None,
            cross_posts: vec![],
            author_external_id: Some(did.to_string()),
        }
    }).collect()
}

// ---------------------------------------------------------------------------
// Unified post format
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedPost {
    pub id: String,
    pub source: String,              // 'bluesky', 'mastodon', 'bytescape'
    pub author: AuthorInfo,
    pub content: String,
    pub content_type: String,        // 'short', 'long', 'image', 'video', 'link'
    pub media: Vec<MediaAttachment>,
    pub embeds: Vec<EmbedInfo>,
    pub likes_count: u32,
    pub shares_count: u32,
    pub replies_count: u32,
    pub created_at: String,
    pub url: Option<String>,
    pub thread_id: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub location: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reaction_counts: Option<std::collections::HashMap<String, u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_reaction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reposted_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boosted_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quoted_post_uri: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_reshare: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_post: Option<Box<FeedPost>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_own: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_following: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follow_pending: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cross_posts: Vec<CrossPostBadge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author_external_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthorInfo {
    pub handle: String,
    pub display_name: Option<String>,
    pub avatar: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaAttachment {
    pub url: String,
    pub thumbnail_url: Option<String>,
    pub mime_type: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub alt_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbedInfo {
    pub kind: String,                // 'youtube', 'soundcloud', 'bandcamp', 'link', 'image', 'video'
    pub url: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub thumbnail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrossPostBadge {
    pub platform: String,
    pub external_url: String,
    pub ok: bool,
}

#[derive(Debug, Serialize)]
pub struct FeedResponse {
    pub items: Vec<FeedPost>,
    pub cursor: Option<String>,
    pub has_more: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
}

/// GET /api/bluesky/post?uri=at://did:plc:.../app.bsky.feed.post/...
/// Proxies Bluesky's getPosts API to avoid CORS/rate-limit issues from the browser.
async fn get_bluesky_post(
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, AppError> {
    let uri = params.get("uri").ok_or_else(|| AppError::BadRequest("Missing uri parameter".into()))?;
    let url = format!("https://public.api.bsky.app/xrpc/app.bsky.feed.getPosts?uris={}", urlencoding::encode(uri));
    let http = reqwest::Client::new();
    let resp = http.get(&url).send().await.map_err(|e| AppError::Internal(format!("Bluesky API error: {e}")))?;
    let json: serde_json::Value = resp.json().await.map_err(|e| AppError::Internal(format!("JSON parse error: {e}")))?;
    Ok(Json(json))
}

// ---------------------------------------------------------------------------
// Routes
// ---------------------------------------------------------------------------
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/feed", get(aggregated_feed))
        .route("/api/feed/bluesky", get(bluesky_feed))
        .route("/api/feed/mastodon", get(mastodon_feed))
        .route("/api/feed/hashtag", get(hashtag_feed))
        .route("/api/feed/search", get(search_feed))
        .route("/api/feed/interests", get(interest_feed))
        .route("/api/feed/combined", get(combined_feed))
        .route("/api/feed/sources", get(sources_feed))
        .route("/api/discover", get(discover_feed))
        .route("/api/feed/comments", get(post_comments).post(create_reply))
        .route("/api/feed/reaction", post(post_reaction))
        .route("/api/feed/follow", post(feed_follow))
        .route("/api/feed/unfollow", post(feed_unfollow))
        .route("/api/feed/follows", get(list_follows))
        .route("/api/feed/search-communities", get(search_communities))
        .route("/api/bluesky/post", get(get_bluesky_post))
}

// ---------------------------------------------------------------------------
// Auth helper
// ---------------------------------------------------------------------------
fn extract_user_id(headers: &HeaderMap, secret: &str) -> Result<Uuid, AppError> {
    let auth = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Missing or invalid Authorization header".into()))?;

    let claims = auth::validate_token(auth, secret)?;
    Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("Invalid user ID in token".into()))
}

// ---------------------------------------------------------------------------
// Muted accounts helper
// ---------------------------------------------------------------------------
/// Fetch muted DIDs for the current user. Returns empty vec on any error.
async fn get_muted_dids(db: &sqlx::PgPool, headers: &HeaderMap, secret: &str) -> Vec<String> {
    if let Ok(user_id) = extract_user_id(headers, secret) {
        sqlx::query_scalar("SELECT muted_did FROM muted_accounts WHERE user_id = $1 AND muted_did IS NOT NULL")
            .bind(user_id)
            .fetch_all(db)
            .await
            .unwrap_or_default()
    } else {
        vec![]
    }
}

fn format_handle(raw_handle: &str, source: &str) -> String {
    if raw_handle.starts_with('@') {
        raw_handle.to_string()
    } else if raw_handle.contains('@') {
        format!("@{}", raw_handle)
    } else {
        match source {
            "bluesky" => format!("@{}@bsky.social", raw_handle),
            _ => format!("@{}@mastodon.social", raw_handle),
        }
    }
}

// ---------------------------------------------------------------------------
// Normalization: Bluesky → FeedPost
// ---------------------------------------------------------------------------
pub(crate) fn normalize_bluesky_post(item: &serde_json::Value) -> Option<FeedPost> {
    let post = item.get("post").unwrap_or(item);

    // Skip reply posts — they have post.record.reply
    if post.pointer("/record/reply").is_some() {
        return None;
    }

    // Extract repost info from reason field
    let reposted_by = item.get("reason")
        .and_then(|r| r.get("$type").and_then(|t| t.as_str()))
        .filter(|t| *t == "app.bsky.feed.defs#reasonRepost")
        .and_then(|_| item.pointer("/reason/by/handle"))
        .and_then(|h| h.as_str())
        .map(|h| format!("@{}", h));

    // Extract quote post URI from embed
    let quoted_post_uri = post.get("embed")
        .and_then(|e| {
            let t = e.get("$type").and_then(|v| v.as_str())?;
            if t == "app.bsky.embed.record" || t == "app.bsky.embed.recordWithMedia" {
                e.pointer("/record/uri").and_then(|v| v.as_str()).map(|s| s.to_string())
            } else {
                None
            }
        });

    let author = post.get("author")?;
    let record = post.get("record")?;

    let raw_handle = author["handle"].as_str().unwrap_or("unknown");
    let handle = format_handle(raw_handle, "bluesky");
    let display_name = author["displayName"].as_str();
    let avatar = author["avatar"].as_str();

    let text = record["text"].as_str().unwrap_or("");
    let created_at = record["createdAt"].as_str().unwrap_or("");

    let like_val = post["likeCount"].as_u64().unwrap_or(0) as u32;
    let repost_val = post["repostCount"].as_u64().unwrap_or(0) as u32;
    let reply_val = post["replyCount"].as_u64().unwrap_or(0) as u32;

    let uri = post["uri"].as_str();
    let cid = post["cid"].as_str().unwrap_or("");
    let _indexed_at = item["indexedAt"].as_str().unwrap_or("");

    // Detect content type
    let content_type = if text.len() > 500 {
        "long"
    } else {
        "short"
    };

    // Extract embeds
    let mut media = Vec::new();
    let mut embeds = Vec::new();

    if let Some(embed) = post.get("embed") {
        let embed_type = embed["$type"].as_str().unwrap_or("");

        if embed_type.contains("images") || embed_type.contains("image") {
            // Image embed
            if let Some(images) = embed.get("images").and_then(|v| v.as_array()) {
                for img in images {
                    let fullsize = img["fullsize"].as_str().or_else(|| img["image"]["ref"]["$link"].as_str()).unwrap_or("");
                    let thumb = img["thumb"].as_str().unwrap_or("");
                    let alt = img["alt"].as_str().unwrap_or("");

                    if !fullsize.is_empty() {
                        media.push(MediaAttachment {
                            url: fullsize.to_string(),
                            thumbnail_url: Some(thumb.to_string()).filter(|t| !t.is_empty()),
                            mime_type: Some("image/*".to_string()),
                            width: None,
                            height: None,
                            alt_text: Some(alt.to_string()).filter(|t| !t.is_empty()),
                        });
                    }
                }
            }
        } else if embed_type.contains("external") {
            // Link card
            let external = embed.get("external")?;
            embeds.push(EmbedInfo {
                kind: "link".to_string(),
                url: external["uri"].as_str().unwrap_or("").to_string(),
                title: external["title"].as_str().map(|s| s.to_string()),
                description: external["description"].as_str().map(|s| s.to_string()),
                thumbnail: external["thumb"].as_str().map(|s| s.to_string()),
            });
        } else if embed_type.contains("video") {
            // Video embed (Bluesky native video)
            if let Some(playlist) = embed.get("playlist").and_then(|v| v.as_str()) {
                media.push(MediaAttachment {
                    url: playlist.to_string(),
                    thumbnail_url: embed.get("thumbnail").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    mime_type: Some("video/*".to_string()),
                    width: None,
                    height: None,
                    alt_text: None,
                });
            }
        }
    }

    let author_url = format!("https://bsky.app/profile/{}", raw_handle);

    Some(FeedPost {
        id: uri.unwrap_or(cid).to_string(),
        source: "bluesky".to_string(),
        author: AuthorInfo {
            handle: handle.to_string(),
            display_name: display_name.map(|s| s.to_string()),
            avatar: avatar.map(|s| s.to_string()),
        },
        content: text.to_string(),
        content_type: content_type.to_string(),
        media,
        embeds,
        likes_count: like_val,
        shares_count: repost_val,
        replies_count: reply_val,
        created_at: created_at.to_string(),
        url: uri.map(|s| s.to_string()),
        thread_id: Some(format!("bluesky:{}", post["uri"].as_str().unwrap_or(cid))),
        start_time: None, end_time: None, location: None, display_name: None, action_text: None, group_name: None,
        reaction_counts: None,
        user_reaction: None,
        cid: Some(cid.to_string()),
        author_url: Some(author_url),
        reposted_by,
        boosted_by: None,
        quoted_post_uri,
        is_reshare: Some(false),
        original_post: None,
        is_own: None,
        is_following: None,
        follow_pending: None,
        cross_posts: vec![],
        author_external_id: None,
    })
}

// ---------------------------------------------------------------------------
// Normalization: Mastodon → FeedPost
// ---------------------------------------------------------------------------
pub(crate) fn normalize_mastodon_post(raw: &serde_json::Value) -> Option<FeedPost> {
    // Skip reply statuses
    let in_reply_to = raw["in_reply_to_id"].as_str();
    if in_reply_to.is_some_and(|s| !s.is_empty()) {
        return None;
    }

    // Handle boost/reblog: if status has a reblog field, use the reblog's content
    // but keep the top-level status's account as the booster
    let (boosted_by, status) = if let Some(reblog) = raw.get("reblog").filter(|v| !v.is_null()) {
        let booster = raw["account"]["acct"].as_str()
            .map(|s| format!("@{}", s));
        (booster, reblog)
    } else {
        (None, raw)
    };

    // NSFW filtering: skip posts with sensitive content flags or NSFW hashtags
    let sensitive = status["sensitive"].as_bool().unwrap_or(false);
    if sensitive {
        return None;
    }
    let content_html = status["content"].as_str().unwrap_or("");
    let content_lower = content_html.to_lowercase();
    let nsfw_tags = ["#nsfw", "#porn", "#adultcontent", "#sexual", "#nude", "#lewd",
                     "#18plus", "#xxx", "#boobs", "#nipples", "#pussy", "#dick",
                     "#anal", "#cum", "#gayporn", "#furrynsfw", "#rule34", "#onlyfans"];
    if nsfw_tags.iter().any(|tag| content_lower.contains(tag)) {
        return None;
    }

    let id = status["id"].as_str().or_else(|| status["uri"].as_str())?;
    let content_html = status["content"].as_str().unwrap_or("");
    // Strip HTML for plain text
    let content = strip_html(content_html);
    let created_at = status["created_at"].as_str().unwrap_or("");

    let account = status.get("account")?;
    let raw_handle = account["acct"].as_str().unwrap_or("unknown");
    let handle = format_handle(raw_handle, "mastodon");
    let display_name = account["display_name"].as_str().filter(|s| !s.is_empty());
    let avatar = account["avatar"].as_str().filter(|s| !s.is_empty());
    let url = status["url"].as_str();

    let favourites = status["favourites_count"].as_u64().unwrap_or(0) as u32;
    let boosts = status["reblogs_count"].as_u64().unwrap_or(0) as u32;
    let replies = status["replies_count"].as_u64().unwrap_or(0) as u32;

    let content_type = if content.len() > 500 { "long" } else { "short" };

    // Media attachments
    let mut media = Vec::new();
    let mut embeds = Vec::new();

    if let Some(media_attachments) = status["media_attachments"].as_array() {
        for m in media_attachments {
            let mtype = m["type"].as_str().unwrap_or("unknown");
            let url = m["url"].as_str().unwrap_or("");
            let preview = m["preview_url"].as_str().unwrap_or("");
            let alt = m["description"].as_str().unwrap_or("");

            if mtype == "image" || mtype == "gifv" {
                media.push(MediaAttachment {
                    url: url.to_string(),
                    thumbnail_url: Some(preview.to_string()).filter(|t| !t.is_empty()),
                    mime_type: Some(if mtype == "gifv" { "image/gif" } else { "image/*" }.to_string()),
                    width: m["meta"]["original"]["width"].as_u64().map(|w| w as u32),
                    height: m["meta"]["original"]["height"].as_u64().map(|h| h as u32),
                    alt_text: Some(alt.to_string()).filter(|t| !t.is_empty()),
                });
            } else if mtype == "video" || mtype == "audio" {
                media.push(MediaAttachment {
                    url: url.to_string(),
                    thumbnail_url: Some(preview.to_string()).filter(|t| !t.is_empty()),
                    mime_type: Some(if mtype == "video" { "video/mp4" } else { "audio/*" }.to_string()),
                    width: m["meta"]["original"]["width"].as_u64().map(|w| w as u32),
                    height: m["meta"]["original"]["height"].as_u64().map(|h| h as u32),
                    alt_text: Some(alt.to_string()).filter(|t| !t.is_empty()),
                });
            }
        }
    }

    // Check for card (link preview)
    if let Some(card) = status.get("card")
        && card["url"].as_str().is_some_and(|u| !u.is_empty()) {
            embeds.push(EmbedInfo {
                kind: "link".to_string(),
                url: card["url"].as_str().unwrap_or("").to_string(),
                title: card["title"].as_str().map(|s| s.to_string()),
                description: card["description"].as_str().map(|s| s.to_string()),
                thumbnail: card["image"].as_str().map(|s| s.to_string()),
            });
        }

    // Quote post (Mastodon 4.x+ / some instances)
    let quoted_post_uri = status.get("quote_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| status.get("quote").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(|s| s.to_string()));

    // If boosted, the status ID is from the original status (reblog), store the raw
    // top-level status url as the url so the boost interaction works
    let effective_url = if boosted_by.is_some() {
        raw["url"].as_str().or_else(|| status["url"].as_str())
    } else {
        url
    };

    let thread_parent = raw["in_reply_to_id"].as_str();
    let author_url = account["url"].as_str().map(|s| s.to_string());

    Some(FeedPost {
        id: id.to_string(),
        source: "mastodon".to_string(),
        author: AuthorInfo {
            handle: handle.to_string(),
            display_name: display_name.map(|s| s.to_string()),
            avatar: avatar.map(|s| s.to_string()),
        },
        content,
        content_type: content_type.to_string(),
        media,
        embeds,
        likes_count: favourites,
        shares_count: boosts,
        replies_count: replies,
        created_at: created_at.to_string(),
        url: effective_url.map(|s| s.to_string()),
        thread_id: thread_parent.map(|s| format!("mastodon:{}", s)),
        start_time: None, end_time: None, location: None, display_name: None, action_text: None, group_name: None,
        reaction_counts: None,
        user_reaction: None,
        cid: None,
        author_url,
        reposted_by: None,
        boosted_by,
        quoted_post_uri,
        is_reshare: Some(false),
        original_post: None,
        is_own: None,
        is_following: None,
        follow_pending: None,
        cross_posts: vec![],
        author_external_id: account["id"].as_str().map(|s| s.to_string()),
    })
}

fn normalize_lemmy_post(item: &serde_json::Value) -> Option<FeedPost> {
    let post = &item["post"];
    let creator = &item["creator"];
    let community = &item["community"];
    let counts = &item["counts"];

    let post_id = post["id"].as_i64().unwrap_or(0);
    let id = format!("lemmy:{}", post_id);
    let ap_id = post["ap_id"].as_str().unwrap_or("");

    let author_handle = creator["name"].as_str().unwrap_or("unknown");
    let author_display = creator["display_name"].as_str().unwrap_or(author_handle);
    let author_avatar = creator["avatar"].as_str().map(|s| s.to_string());

    // Use URL-safe name for links, title for display
    let community_name = community["name"].as_str().unwrap_or("unknown");
    let _community_title = community["title"].as_str().unwrap_or(community_name);
    let community_actor_id = community["actor_id"].as_str().unwrap_or("");

    let title = post["name"].as_str().unwrap_or("");
    let body = post["body"].as_str().unwrap_or("");
    let content = format!("{}\nPosted by @{} in c/{}\n{}",
        title,
        author_handle,
        community_name,
        strip_html(body)
    ).trim().to_string();
    if content.is_empty() { return None; }

    let created_at = post["published"].as_str()
        .or_else(|| post["updated"].as_str())
        .unwrap_or("");
    let url = post["ap_id"].as_str()
        .or_else(|| post["url"].as_str())
        .map(|s| s.to_string());

    // Extract the instance base URL from ap_id for building community links
    let instance_base = ap_id.split("/c/").next()
        .or_else(|| ap_id.split("/post/").next())
        .unwrap_or("");

    let likes = counts["score"].as_u64()
        .or_else(|| counts["upvotes"].as_u64())
        .unwrap_or(0) as u32;
    let replies = counts["comments"].as_u64().unwrap_or(0) as u32;

    // Extract media from markdown body
    let mut media = Vec::new();
    for cap in IMG_RE.captures_iter(body) {
        if let Some(url_match) = cap.get(1) {
            media.push(MediaAttachment {
                url: url_match.as_str().to_string(),
                thumbnail_url: None,
                mime_type: None,
                width: None,
                height: None,
                alt_text: cap.get(2).map(|m| m.as_str().to_string()),
            });
        }
    }

    // Extract link embeds
    let mut embeds = Vec::new();
    if let Some(embed_url) = post["url"].as_str()
        && !embed_url.is_empty() && embed_url != ap_id {
            embeds.push(EmbedInfo {
                kind: if embed_url.contains("youtube") || embed_url.contains("youtu.be") { "youtube".into() } else { "link".into() },
                url: embed_url.to_string(),
                title: post["embed_title"].as_str().map(|s| s.to_string()),
                description: post["embed_description"].as_str().map(|s| s.to_string()),
                thumbnail: post["thumbnail_url"].as_str().map(|s| s.to_string()),
            });
        }
    // Also check embed_video_url for video posts
    if let Some(video_url) = post["embed_video_url"].as_str()
        && !video_url.is_empty() {
            embeds.push(EmbedInfo {
                kind: "video".into(),
                url: video_url.to_string(),
                title: post["embed_title"].as_str().map(|s| s.to_string()),
                description: post["embed_description"].as_str().map(|s| s.to_string()),
                thumbnail: post["thumbnail_url"].as_str().map(|s| s.to_string()),
            });
        }

    Some(FeedPost {
        id,
        source: format!("lemmy|{}", instance_base),
        author: AuthorInfo {
            handle: author_handle.to_string(),
            display_name: Some(author_display.to_string()),
            avatar: author_avatar,
        },
        content,
        content_type: "long".to_string(),
        media,
        embeds,
        likes_count: likes,
        shares_count: 0,
        replies_count: replies,
        created_at: created_at.to_string(),
        url,
        thread_id: Some(format!("lemmy|{}|{}|{}", post_id, community_name, community_actor_id)),
        start_time: None, end_time: None, location: None, display_name: None, action_text: None, group_name: None,
        reaction_counts: None,
        user_reaction: None,
        cid: None,
        author_url: None,
        reposted_by: None,
        boosted_by: None,
        quoted_post_uri: None,
        is_reshare: Some(false),
        original_post: None,
        is_own: None,
        is_following: None,
        follow_pending: None,
        cross_posts: vec![],
        author_external_id: None,
    })
}

use regex::Regex;
use std::sync::LazyLock;
static IMG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"!\[([^\]]*)\]\(([^)]+)\)").unwrap());

fn strip_html(html: &str) -> String {
    // First convert HTML line breaks and paragraphs to newlines BEFORE stripping tags
    let with_newlines = html
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("</p><p>", "\n\n")
        .replace("</p>", "\n")
        .replace("<p>", "")
        .replace("</div><div>", "\n")
        .replace("</div>", "\n")
        .replace("<div>", "");

    // Then strip remaining HTML tags
    let mut result = String::new();
    let mut in_tag = false;
    for c in with_newlines.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => result.push(c),
            _ => {}
        }
    }
    // Decode common entities
    result
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        // Collapse excessive newlines (3+ → 2)
        .replace("\n\n\n", "\n\n")
        .trim()
        .to_string()
}

// ---------------------------------------------------------------------------
// Reaction enrichment helper
// ---------------------------------------------------------------------------

async fn enrich_with_reactions(
    db: &crate::db::DbPool,
    posts: &mut [FeedPost],
    user_id: Uuid,
) {
    if posts.is_empty() { return; }
    let post_ids: Vec<String> = posts.iter().map(|p| p.id.clone()).collect();

    // Fetch counts per emoji per post
    let counts = match crate::db::reactions::ReactionRow::counts_for_posts(db, &post_ids).await {
        Ok(c) => c,
        Err(_) => return,
    };

    // Fetch current user's reactions
    let user_reactions: std::collections::HashMap<String, String> = crate::db::reactions::ReactionRow::user_reactions_for_posts(db, &post_ids, user_id).await.unwrap_or_default();

    for post in posts.iter_mut() {
        if let Some(post_counts) = counts.get(&post.id) {
            let mut rc = std::collections::HashMap::new();
            for (emoji, cnt) in post_counts {
                rc.insert(emoji.clone(), *cnt as u32);
            }
            post.reaction_counts = Some(rc);
        }
        if let Some(emoji) = user_reactions.get(&post.id) {
            post.user_reaction = Some(emoji.clone());
        }
    }
}

// ---------------------------------------------------------------------------
// Feed endpoints
// ---------------------------------------------------------------------------

/// GET /api/feed — Aggregated feed from all linked sources
async fn aggregated_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<FeedResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    // Get linked accounts
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await
        .map_err(AppError::Database)?;

    let http = reqwest::Client::new();
    let mut all_posts: Vec<FeedPost> = Vec::new();

    // Fetch from each linked account
    for acct in &accounts {
        match acct.provider.as_str() {
            "bluesky" => {
                if let Ok(posts) = fetch_bluesky_timeline(&http, acct).await {
                    all_posts.extend(posts);
                }
            }
            "mastodon" => {
                if let Ok(posts) = fetch_mastodon_timeline(&http, acct).await {
                    all_posts.extend(posts);
                }
            }
            _ => {}
        }
    }

    // Fetch Bluesky saved feeds (category = 'feeds' for feed generators)
    if let Ok(feeds) = crate::db::subscriptions::SubscriptionRow::find_by_user_and_category(&state.db, user_id, "feeds").await {
        for feed in &feeds {
            if feed.source_id.starts_with("at://") {
                // Valid AT URI — fetch via external getFeed (feed generators)
                if let Ok(result) = oauth::bluesky::BlueskyPublicApi::get_feed(&feed.source_id, 20).await {
                    if let Some(feed_items) = result["feed"].as_array() {
                        for item in feed_items {
                            if let Some(post) = normalize_bluesky_post(item) {
                                all_posts.push(post);
                            }
                        }
                    }
                }
            } else {
                // Text label — search local AppView index
                let search_term = &feed.source_id;
                all_posts.extend(appview_search(&state.db, search_term, 20, None).await);
            }
        }
    }

    // Fetch interest-based content
    if let Ok(Some(user)) = crate::db::users::UserRow::find_by_id(&state.db, user_id).await {
        let interest_ids: Vec<String> = user.interests.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        if !interest_ids.is_empty() {
            let sources = interest_sources::get_all_sources_for_interests(&interest_ids);
            for (_interest_id, source) in &sources {
                if let Some(ref search_term) = source.bluesky_search {
                    // Search local AppView index for posts matching the interest
                    all_posts.extend(appview_search(&state.db, search_term, 10, None).await);
                }
                if let Some(ref feed_uri) = source.bluesky_feed {
                    if let Ok(result) = oauth::bluesky::BlueskyPublicApi::get_feed(feed_uri, 10).await {
                        if let Some(feed_items) = result["feed"].as_array() {
                            for item in feed_items {
                                if let Some(post) = normalize_bluesky_post(item) {
                                    all_posts.push(post);
                                }
                            }
                        }
                    }
                }
                for hashtag in &source.mastodon_hashtags {
                    let tag = hashtag.trim_start_matches('#');
                    let url = format!("https://mastodon.social/api/v1/timelines/tag/{}?limit=10", tag);
                    if let Ok(resp) = http.get(&url).header("Accept", "application/json").send().await {
                        if let Ok(statuses) = resp.json::<serde_json::Value>().await {
                            if let Some(arr) = statuses.as_array() {
                                for item in arr {
                                    if let Some(post) = normalize_mastodon_post(item) {
                                        all_posts.push(post);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // BS-287: Dedup own cross-posts from timeline
    // Query all cross_posts for this user and build lookup sets for dedup
    if let Ok(user_cross_posts) = db::cross_posts::CrossPostRow::find_by_user(&state.db, user_id).await {
        let mut bluesky_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut mastodon_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
        for cp in &user_cross_posts {
            if let Some(ref eid) = cp.external_id {
                match cp.platform.as_str() {
                    "bluesky" => { bluesky_ids.insert(eid.clone()); }
                    "mastodon" => { mastodon_ids.insert(eid.clone()); }
                    _ => {}
                }
            }
        }
        all_posts.retain(|post| {
            match post.source.as_str() {
                "bluesky" => {
                    // post.id is the AT-URI for Bluesky posts
                    !bluesky_ids.contains(&post.id)
                }
                "mastodon" => {
                    // post.id is the numeric status ID for Mastodon posts
                    !mastodon_ids.contains(&post.id)
                }
                _ => true,
            }
        });
    }

    // RSS feed items
    if let Ok(items) = crate::db::rss::RssFeedItemRow::feed_for_user_with_labels(&state.db, user_id, 50, 0).await {
        for item in items {
            let post_id = format!("rss:{}", item.link.as_deref().unwrap_or(&item.title.clone().unwrap_or_default()));
            let author_name = item.author.clone().unwrap_or_else(|| item.subscription_label.clone());
            let content_text = item.description.clone()
                .or_else(|| item.content.clone())
                .or_else(|| item.title.clone())
                .unwrap_or_else(|| "(no content)".to_string());
            let mut embeds = vec![];
            if let Some(ref link) = item.link {
                embeds.push(EmbedInfo {
                    kind: "link".to_string(),
                    url: link.clone(),
                    title: item.title.clone(),
                    description: None,
                    thumbnail: None,
                });
            }
            all_posts.push(FeedPost {
                id: post_id,
                source: "rss".to_string(),
                author: AuthorInfo {
                    handle: author_name.clone(),
                    display_name: Some(author_name),
                    avatar: None,
                },
                content: content_text,
                content_type: "link".to_string(),
                media: vec![],
                embeds,
                likes_count: 0,
                shares_count: 0,
                replies_count: 0,
                created_at: item.pub_date.to_rfc3339(),
                url: item.link.clone(),
                thread_id: None,
                start_time: None, end_time: None, location: None, display_name: None, action_text: None, group_name: None,
                reaction_counts: None,
                user_reaction: None,
                cid: None,
                author_url: None,
                reposted_by: None,
                boosted_by: None,
                quoted_post_uri: None,
        is_reshare: Some(false),
        original_post: None,
        is_own: None,
        is_following: None,
        follow_pending: None,
        cross_posts: vec![],
        author_external_id: None,
    })
}

    }

    // Always include discover content (Bluesky firehose, Mastodon public)
    if let Ok(discover) = discover_feed_inner(&http, &state.db).await {
        all_posts.extend(discover.0.items);
    }

    // Filter out muted accounts
    let muted_dids = get_muted_dids(&state.db, &headers, &state.config.jwt_secret).await;
    if !muted_dids.is_empty() {
        let muted_set: std::collections::HashSet<String> = muted_dids.iter().cloned().collect();
        all_posts.retain(|post| {
            // Filter by author_external_id (DID for Bluesky, numeric ID for Mastodon)
            if let Some(ref ext_id) = post.author_external_id {
                if muted_set.contains(ext_id) { return false; }
            }
            // Also filter by handle match
            let handle_clean = post.author.handle.trim_start_matches('@').to_lowercase();
            !muted_dids.iter().any(|m| m.to_lowercase() == handle_clean)
        });
    }

    // Sort by created_at descending
    all_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));

    // Limit to 50 posts
    all_posts.truncate(50);

    enrich_with_reactions(&state.db, &mut all_posts, user_id).await;

    // Set is_own based on linked accounts and local posts
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id).await.unwrap_or_default();
    for post in &mut all_posts {
        // Check if it's a local Bytescape post
        if post.source == "bytescape" {
            // For local posts, check if the author handle matches the user's username
            let user = crate::db::users::UserRow::find_by_id(&state.db, user_id).await.unwrap_or(None);
            if let Some(u) = user {
                let handle = post.author.handle.trim_start_matches('@').to_lowercase();
                let username = u.username.to_lowercase();
                if handle == username || handle.starts_with(&format!("{}@", username)) {
                    post.is_own = Some(true);
                }
            }
        }
        // Check if it's from a linked account
        for acct in &accounts {
            let provider = &acct.provider;
            if post.source.starts_with(provider) {
                let post_handle = post.author.handle.trim_start_matches('@').to_lowercase();
                // Check external_id (numeric Mastodon ID) — won't match handles
                let external_handle = acct.external_id.trim_start_matches('@').to_lowercase();
                if post_handle == external_handle || post_handle.starts_with(&format!("{}@", external_handle)) {
                    post.is_own = Some(true);
                }
                // Check external_username (e.g., "@user@mastodon.social") — this is the actual handle
                let ext_user = acct.external_username.trim_start_matches('@').to_lowercase();
                if post_handle == ext_user || post_handle.starts_with(&format!("{}@", ext_user)) {
                    post.is_own = Some(true);
                }
            }
        }
    }

    // BS-288: Populate cross_posts badges for local Bytescape posts
    for post in &mut all_posts {
        if post.source == "bytescape" {
            // Parse the Bytescape post UUID from the id field
            if let Ok(post_uuid) = uuid::Uuid::parse_str(&post.id) {
                if let Ok(cross_post_rows) = db::cross_posts::CrossPostRow::find_by_post(&state.db, post_uuid).await {
                    post.cross_posts = cross_post_rows.iter().map(|cp| CrossPostBadge {
                        platform: cp.platform.clone(),
                        external_url: cp.external_url.clone(),
                        ok: true,
                    }).collect();
                }
            }
        }
    }

    // BS-288: Exclude own posts from aggregated feed (own posts appear on profile only)
    all_posts.retain(|post| post.is_own != Some(true));

    // BS-295: Enrich with follow status for each author
    enrich_with_follow_status(&http, &state.db, &mut all_posts, user_id).await;

    Ok(Json(FeedResponse {
        cursor: None,
        has_more: false,
        items: all_posts,
        phase: None,
    }))
}

/// GET /api/feed/bluesky — Bluesky home timeline
async fn bluesky_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<FeedResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let accounts = crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "bluesky")
        .await
        .map_err(AppError::Database)?;

    if accounts.is_empty() {
        return Err(AppError::NotFound("No Bluesky account linked. Connect one in Settings.".into()));
    }

    let http = reqwest::Client::new();
    let mut posts = fetch_bluesky_timeline(&http, &accounts[0])
        .await
        .map_err(|e| AppError::Internal(format!("Failed to fetch Bluesky timeline: {}", e)))?;

    enrich_with_reactions(&state.db, &mut posts, user_id).await;

    // Set is_own for linked Bluesky account posts
    let all_accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id).await.unwrap_or_default();
    for post in &mut posts {
        for acct in &all_accounts {
            if acct.provider == "bluesky" {
                let post_handle = post.author.handle.trim_start_matches('@').to_lowercase();
                let external_handle = acct.external_id.trim_start_matches('@').to_lowercase();
                if post_handle == external_handle || post_handle.starts_with(&format!("{}@", external_handle)) {
                    post.is_own = Some(true);
                }
                let ext_user = acct.external_username.trim_start_matches('@').to_lowercase();
                if post_handle == ext_user || post_handle.starts_with(&format!("{}@", ext_user)) {
                    post.is_own = Some(true);
                }
            }
        }
    }

    Ok(Json(FeedResponse {
        cursor: None,
        has_more: false,
        items: posts,
        phase: None,
    }))
}

/// GET /api/feed/mastodon — Mastodon home timeline
async fn mastodon_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<FeedResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let accounts = crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "mastodon")
        .await
        .map_err(AppError::Database)?;

    if accounts.is_empty() {
        return Err(AppError::NotFound("No Mastodon account linked. Connect one in Settings.".into()));
    }

    let http = reqwest::Client::new();
    let mut posts = fetch_mastodon_timeline(&http, &accounts[0])
        .await
        .map_err(|e| AppError::Internal(format!("Failed to fetch Mastodon timeline: {}", e)))?;

    enrich_with_reactions(&state.db, &mut posts, user_id).await;

    // Set is_own for linked Mastodon account posts
    let all_accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id).await.unwrap_or_default();
    for post in &mut posts {
        for acct in &all_accounts {
            if acct.provider == "mastodon" {
                let post_handle = post.author.handle.trim_start_matches('@').to_lowercase();
                let external_handle = acct.external_id.trim_start_matches('@').to_lowercase();
                if post_handle == external_handle || post_handle.starts_with(&format!("{}@", external_handle)) {
                    post.is_own = Some(true);
                }
                let ext_user = acct.external_username.trim_start_matches('@').to_lowercase();
                if post_handle == ext_user || post_handle.starts_with(&format!("{}@", ext_user)) {
                    post.is_own = Some(true);
                }
            }
        }
    }

    enrich_with_follow_status(&http, &state.db, &mut posts, user_id).await;

    Ok(Json(FeedResponse {
        cursor: None,
        has_more: false,
        items: posts,
        phase: None,
    }))
}

#[derive(Deserialize)]
struct HashtagQuery {
    tag: String,
    provider: Option<String>,
}

/// GET /api/feed/hashtag?tag=X — Search hashtag across platforms
async fn hashtag_feed(
    State(_state): State<AppState>,
    Query(query): Query<HashtagQuery>,
) -> Result<Json<FeedResponse>, AppError> {
    let http = reqwest::Client::new();
    let mut all_posts: Vec<FeedPost> = Vec::new();

    // Fetch from Bluesky public API
    if query.provider.as_deref().is_none_or(|p| p == "bluesky")
        && let Ok(result) = oauth::bluesky::BlueskyPublicApi::search_posts(&query.tag, 20).await
            && let Some(feed) = result["posts"].as_array() {
                for item in feed {
                    if let Some(post) = normalize_bluesky_post(item) {
                        all_posts.push(post);
                    }
                }
            }

    // Fetch from Mastodon public API (via mastodon.social)
    if query.provider.as_deref().is_none_or(|p| p == "mastodon") {
        let mastodon_url = format!(
            "https://mastodon.social/api/v1/timelines/tag/{}?limit=20",
            query.tag
        );
        if let Ok(resp) = http.get(&mastodon_url).header("Accept", "application/json").send().await
            && let Ok(statuses) = resp.json::<serde_json::Value>().await
                && let Some(arr) = statuses.as_array() {
                    for item in arr {
                        if let Some(post) = normalize_mastodon_post(item) {
                            all_posts.push(post);
                        }
                    }
                }
    }

    all_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    all_posts.truncate(50);

    Ok(Json(FeedResponse {
        cursor: None,
        has_more: false,
        items: all_posts,
        phase: None,
    }))
}

/// GET /api/feed/sources?sources=hashtag:dogs,feed:at://...,follows:did:plc:...
/// Fetches posts from explicit source selections. Each source type fetches differently:
/// - hashtag:TAG → Mastodon /api/v1/timelines/tag/TAG + AppView posts with #TAG
/// - feed:URI → Bluesky getFeed by URI
/// - follows:DID → AppView getAuthorFeed by DID
/// - rss:ID → RSS feed items
/// No keyword text search — exact source matching only.
#[derive(Deserialize)]
struct SourcesQuery {
    sources: String, // comma-separated "type:id" pairs
}

async fn sources_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<SourcesQuery>,
) -> Result<Json<FeedResponse>, AppError> {
    let http = reqwest::Client::new();
    let mut all_posts: Vec<FeedPost> = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();

    let sources: Vec<String> = query.sources.split(',').filter(|s| !s.is_empty()).map(|s| s.to_string()).collect();

    // Collect all hashtag source tasks for parallel execution
    let hashtag_sources: Vec<String> = sources.iter()
        .filter(|s| s.starts_with("hashtag:"))
        .cloned()
        .collect();
    let other_sources: Vec<String> = sources.iter()
        .filter(|s| !s.starts_with("hashtag:"))
        .cloned()
        .collect();

    // Execute all hashtag sources in parallel
    let mut hashtag_futures = vec![];
    for source in hashtag_sources.iter() {
        let (_, tag) = source.split_once(':').unwrap_or(("hashtag", "unknown"));
        let tag = tag.trim_start_matches('#').to_string();
        let http = http.clone();
        let db = state.db.clone();
        hashtag_futures.push(async move {
            let mut posts = vec![];
            // Mastodon hashtag timeline
            let mastodon_url = format!("https://mastodon.social/api/v1/timelines/tag/{}?limit=20", tag);
            if let Ok(resp) = http.get(&mastodon_url).header("Accept", "application/json").send().await {
                if let Ok(statuses) = resp.json::<serde_json::Value>().await {
                    if let Some(arr) = statuses.as_array() {
                        for item in arr {
                            if let Some(post) = normalize_mastodon_post(item) {
                                posts.push(post);
                            }
                        }
                    }
                }
            }
            // Bluesky hashtag search (exact #tag match in AppView)
            let hashtag_pattern = format!("%#{}%", tag);
            let rows = sqlx::query_as::<_, (String, String, String, Option<String>, Option<chrono::DateTime<chrono::Utc>>, Option<serde_json::Value>, Option<String>)>(
                r#"SELECT uri, cid, author_did, text, created_at, embeds, author_handle
                   FROM appview_posts
                   WHERE text ILIKE $1 AND reply_parent IS NULL
                     AND (labels IS NULL OR labels::text NOT LIKE '%nsfw%'
                          AND labels::text NOT LIKE '%porn%'
                          AND labels::text NOT LIKE '%sexual%'
                          AND labels::text NOT LIKE '%!warn%')
                   ORDER BY created_at DESC NULLS LAST
                   LIMIT 20"#,
            )
            .bind(&hashtag_pattern)
            .fetch_all(&db)
            .await
            .unwrap_or_default();

            // Resolve handles for DIDs that don't have author_handle in DB
            let unresolved_dids: Vec<String> = rows.iter()
                .filter(|(_, _, did, _, _, _, h)| h.as_deref().filter(|s| !s.is_empty()).is_none())
                .map(|(_, _, did, _, _, _, _)| did.clone())
                .collect();
            let handle_map = resolve_handles_map(&db, &unresolved_dids).await;

            for (uri, cid, did, text, created, embeds, author_handle) in rows {
                let display_handle = author_handle
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .or_else(|| handle_map.get(&did).map(|s| s.clone()))
                    .unwrap_or_else(|| "unknown".to_string());
                let mut media = vec![];
                let mut embed_info = vec![];
            if let Some(emb) = &embeds {
                    if let Some(arr) = emb.as_array() {
                        for e in arr {
                            let etype = e.get("type").and_then(|v| v.as_str()).unwrap_or("");
                            if etype == "image" {
                                let img_cid = e.get("cid").and_then(|v| v.as_str()).unwrap_or("");
                                let alt = e.get("alt").and_then(|v| v.as_str()).unwrap_or("");
                                if !img_cid.is_empty() {
                                    media.push(MediaAttachment {
                                        url: format!("https://cdn.bsky.app/img/feed_fullsize/plain/{}/{}@jpeg", did, img_cid),
                                        thumbnail_url: Some(format!("https://cdn.bsky.app/img/feed_thumbnail/plain/{}/{}@jpeg", did, img_cid)),
                                        mime_type: Some("image/jpeg".to_string()),
                                        width: None, height: None,
                                        alt_text: if alt.is_empty() { None } else { Some(alt.to_string()) },
                                    });
                                }
                            } else if etype == "video" {
                                let vid_cid = e.get("cid").and_then(|v| v.as_str()).unwrap_or("");
                                if !vid_cid.is_empty() {
                                    media.push(MediaAttachment {
                                        url: format!("https://video.bsky.app/watch/{}/{}/playlist.m3u8", did, vid_cid),
                                        thumbnail_url: None,
                                        mime_type: Some("video/mp4".to_string()),
                                        width: None, height: None,
                                        alt_text: None,
                                    });
                                }
                            } else if etype == "link" {
                                let url = e.get("url").and_then(|v| v.as_str()).unwrap_or("");
                                let title = e.get("title").and_then(|v| v.as_str());
                                let desc = e.get("description").and_then(|v| v.as_str());
                                let thumb = e.get("thumbnail").and_then(|v| v.as_str()).filter(|s| !s.is_empty());
                                embed_info.push(EmbedInfo {
                                    kind: "link".to_string(), url: url.to_string(),
                                    title: title.map(|s| s.to_string()), description: desc.map(|s| s.to_string()),
                                    thumbnail: thumb.map(|s| s.to_string()),
                                });
                            } else if etype == "quote" {
                                let quote_uri = e.get("uri").and_then(|v| v.as_str()).unwrap_or("");
                                if !quote_uri.is_empty() {
                                    embed_info.push(EmbedInfo {
                                        kind: "quote".to_string(), url: quote_uri.to_string(),
                                        title: None, description: None, thumbnail: None,
                                    });
                                }
                            }
                        }
                    }
                }
                let post = FeedPost {
                    id: uri.clone(), source: "bluesky".to_string(),
                    author: AuthorInfo { handle: format!("@{}", display_handle), display_name: None, avatar: None },
                    content: text.unwrap_or_default(),
                    content_type: if !media.is_empty() { "image" } else { "short" }.to_string(),
                    media, embeds: embed_info,
                    likes_count: 0, shares_count: 0, replies_count: 0,
                    created_at: created.map(|c| c.to_rfc3339()).unwrap_or_default(),
                    url: Some(uri.clone()), thread_id: Some(format!("bluesky:{}", uri)),
                    start_time: None, end_time: None, location: None,
                    display_name: None, action_text: None, group_name: None,
                    reaction_counts: None, user_reaction: None,
                    cid: Some(cid), author_url: Some(format!("https://bsky.app/profile/{}", did)),
                    reposted_by: None, boosted_by: None, quoted_post_uri: None,
                    is_reshare: Some(false), original_post: None,
                    is_own: None, is_following: None, follow_pending: None,
                    cross_posts: vec![], author_external_id: Some(did),
                };
                posts.push(post);
            }
            posts
        });
    }

    // Run all hashtag fetches in parallel using tokio::spawn
    let mut handles = vec![];
    for fut in hashtag_futures {
        handles.push(tokio::spawn(async move { fut.await }));
    }
    let mut hashtag_results = vec![];
    for handle in handles {
        if let Ok(posts) = handle.await {
            hashtag_results.push(posts);
        }
    }
    for posts in hashtag_results {
        for post in posts {
            if seen_ids.insert(post.id.clone()) {
                all_posts.push(post);
            }
        }
    }

    // Handle other source types sequentially (feeds, follows, rss)
    for source in &other_sources {
        let (source_type, source_id) = match source.split_once(':') {
            Some((t, id)) => (t, id),
            None => continue,
        };

        match source_type {
            "feed" => {
                // Bluesky feed generator by URI
                if let Ok(result) = oauth::bluesky::BlueskyPublicApi::get_feed(source_id, 20).await {
                    if let Some(feed_items) = result["feed"].as_array() {
                        for item in feed_items {
                            if let Some(post) = normalize_bluesky_post(item) {
                                if seen_ids.insert(post.id.clone()) {
                                    all_posts.push(post);
                                }
                            }
                        }
                    }
                }
            }
            "follows" => {
                // Check if source_id is a Lemmy community URL or a Bluesky DID
                if source_id.starts_with("http") {
                    // Lemmy community
                    let posts = lemmy_community_feed(source_id, 20).await;
                    for post in posts {
                        if seen_ids.insert(post.id.clone()) {
                            all_posts.push(post);
                        }
                    }
                } else {
                    // Bluesky DID — AppView author feed
                    let posts = appview_author_feed(&state.db, source_id, 20).await;
                    for post in posts {
                        if seen_ids.insert(post.id.clone()) {
                            all_posts.push(post);
                        }
                    }
                }
            }
            "rss" => {
                // RSS feed by ID — fetch from existing RSS system
                let _ = source_id; // RSS handled by existing rssApi on frontend
            }
            _ => {}
        }
    }

    all_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    all_posts.truncate(200);

    if let Ok(user_id) = extract_user_id(&headers, &state.config.jwt_secret) {
        enrich_with_reactions(&state.db, &mut all_posts, user_id).await;
    }

    Ok(Json(FeedResponse {
        cursor: None,
        has_more: all_posts.len() >= 100,
        items: all_posts,
        phase: None,
    }))
}

/// GET /api/feed/search?q=X — Search across platforms
#[derive(Deserialize)]
struct SearchQuery {
    q: String,
}

async fn search_feed(Query(query): Query<SearchQuery>) -> Result<Json<FeedResponse>, AppError> {
    let _http = reqwest::Client::new();
    let mut all_posts: Vec<FeedPost> = Vec::new();

    // Bluesky search
    if let Ok(result) = oauth::bluesky::BlueskyPublicApi::search_posts(&query.q, 20).await
        && let Some(feed) = result["posts"].as_array() {
            for item in feed {
                if let Some(post) = normalize_bluesky_post(item) {
                    all_posts.push(post);
                }
            }
        }

    all_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    all_posts.truncate(50);

    Ok(Json(FeedResponse {
        cursor: None,
        has_more: false,
        items: all_posts,
        phase: None,
    }))
}

/// GET /api/discover — Trending/discover content
async fn discover_feed(
    State(state): State<AppState>,
) -> Result<Json<FeedResponse>, AppError> {
    let http = reqwest::Client::new();
    discover_feed_inner(&http, &state.db).await
}

#[derive(Deserialize)]
struct InterestQuery {
    ids: String,
}

/// GET /api/feed/interests?ids=cats,dogs,music — Feed from selected interests
async fn interest_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<InterestQuery>,
) -> Result<Json<FeedResponse>, AppError> {
    let interest_ids: Vec<String> = query
        .ids
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let sources = interest_sources::get_all_sources_for_interests(&interest_ids);

    let http = reqwest::Client::new();
    let mut all_posts: Vec<FeedPost> = Vec::new();
    let mut seen_ids: std::collections::HashSet<String> = std::collections::HashSet::new();

    for (_interest_id, source) in &sources {
        // 1. Bluesky search (keyword query)
        if let Some(search_term) = &source.bluesky_search
            && let Ok(result) = oauth::bluesky::BlueskyPublicApi::search_posts(search_term, 10).await
                && let Some(posts) = result["posts"].as_array() {
                    for item in posts {
                        if let Some(post) = normalize_bluesky_post(item)
                            && seen_ids.insert(post.id.clone()) {
                                all_posts.push(post);
                            }
                    }
                }

        // 2. Mastodon hashtags
        for hashtag in &source.mastodon_hashtags {
            let tag = hashtag.trim_start_matches('#');
            let url = format!(
                "https://mastodon.social/api/v1/timelines/tag/{}?limit=10",
                tag
            );
            if let Ok(resp) = http.get(&url).header("Accept", "application/json").send().await
                && let Ok(statuses) = resp.json::<serde_json::Value>().await
                    && let Some(arr) = statuses.as_array() {
                        for item in arr {
                            if let Some(post) = normalize_mastodon_post(item)
                                && seen_ids.insert(post.id.clone()) {
                                    all_posts.push(post);
                                }
                        }
                    }
        }

        // 3. Bluesky curated feed generators
        if let Some(feed_uri) = &source.bluesky_feed
            && let Ok(result) = oauth::bluesky::BlueskyPublicApi::get_feed(feed_uri, 10).await
                && let Some(feed_items) = result["feed"].as_array() {
                    for item in feed_items {
                        if let Some(post) = normalize_bluesky_post(item)
                            && seen_ids.insert(post.id.clone()) {
                                all_posts.push(post);
                            }
                    }
                }
    }

    // 4. Fetch from linked accounts if authenticated
    if let Ok(user_id) = extract_user_id(&headers, &state.config.jwt_secret)
        && let Ok(accounts) = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id).await {
            for acct in &accounts {
                match acct.provider.as_str() {
                    "bluesky" => {
                        if let Ok(posts) = fetch_bluesky_timeline(&http, acct).await {
                            for post in posts {
                                if seen_ids.insert(post.id.clone()) {
                                    all_posts.push(post);
                                }
                            }
                        }
                    }
                    "mastodon" => {
                        if let Ok(posts) = fetch_mastodon_timeline(&http, acct).await {
                            for post in posts {
                                if seen_ids.insert(post.id.clone()) {
                                    all_posts.push(post);
                                }
                            }
                        }
                    }
                    "lemmy" => {
                        if let Ok(posts) = fetch_lemmy_timeline(&http, acct).await {
                            for post in posts {
                                if seen_ids.insert(post.id.clone()) {
                                    all_posts.push(post);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
    }

    // 5. Fallback: if fewer than 20 posts, fetch recent AppView posts so feed is never empty
    if all_posts.len() < 20 {
        tracing::info!("[FEED] Fallback: {} posts, fetching recent AppView", all_posts.len());
        // Direct inline query — avoid potential issues with separate function
        let fallback_rows = sqlx::query_as::<_, (String, String, String, Option<String>, Option<chrono::DateTime<chrono::Utc>>, Option<serde_json::Value>, Option<String>)>(
            r#"SELECT uri, cid, author_did, text, created_at, embeds, author_handle
               FROM appview_posts
               WHERE reply_parent IS NULL AND text IS NOT NULL AND text != ''
                 AND (labels IS NULL OR labels::text NOT LIKE '%nsfw%')
               ORDER BY created_at DESC NULLS LAST
               LIMIT 30"#,
        )
        .fetch_all(&state.db)
        .await;

        match fallback_rows {
            Ok(rows) => {
                tracing::info!("[FEED] Fallback query returned {} rows", rows.len());

                // Pre-resolve handles for all DIDs in the fallback result set
                let fallback_dids: Vec<String> = rows.iter().map(|(_, _, did, _, _, _, _)| did.clone()).collect();
                let fallback_handle_map = resolve_handles_map(&state.db, &fallback_dids).await;

                for (uri, cid, did, text, created, embeds, author_handle) in rows {
                    // NSFW text filter in Rust
                    let is_nsfw = text.as_ref().map(|t| {
                        let lower = t.to_lowercase();
                        ["#nsfw", "#porn", "#adultcontent", "#sexual", "#nude", "#lewd",
                         "#18plus", "#xxx", "#boobs", "#nipples", "#pussy", "#dick",
                         "#anal", "#cum", "#gayporn", "#furrynsfw", "#rule34", "#onlyfans"
                        ].iter().any(|tag| lower.contains(tag))
                    }).unwrap_or(false);
                    if is_nsfw { continue; }

                    let display_handle = author_handle
                        .as_deref().filter(|s| !s.is_empty()).map(|s| s.to_string())
                        .or_else(|| fallback_handle_map.get(&did).map(|s| s.clone()))
                        .unwrap_or_else(|| "unknown".to_string());

                    let post = FeedPost {
                        id: uri.clone(), source: "bluesky".to_string(),
                        author: AuthorInfo { handle: format!("@{}", display_handle), display_name: None, avatar: None },
                content: text.clone().unwrap_or_default(),
                        content_type: "short".to_string(),
                        media: vec![], embeds: vec![],
                        likes_count: 0, shares_count: 0, replies_count: 0,
                        created_at: created.map(|c| c.to_rfc3339()).unwrap_or_default(),
                        url: Some(uri.clone()), thread_id: Some(format!("bluesky:{}", uri)),
                        start_time: None, end_time: None, location: None,
                        display_name: None, action_text: None, group_name: None,
                        reaction_counts: None, user_reaction: None,
                        cid: Some(cid), author_url: Some(format!("https://bsky.app/profile/{}", did)),
                        reposted_by: None, boosted_by: None, quoted_post_uri: None,
                        is_reshare: Some(false), original_post: None,
                        is_own: None, is_following: None, follow_pending: None,
                        cross_posts: vec![], author_external_id: Some(did),
                    };
                    if seen_ids.insert(post.id.clone()) {
                        all_posts.push(post);
                    }
                }
                tracing::info!("[FEED] Fallback added {} posts, total now {}", all_posts.len() - 0, all_posts.len());
            }
            Err(e) => {
                tracing::error!("[FEED] Fallback query error: {}", e);
            }
        }
    }

    all_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    all_posts.truncate(200);

    if let Ok(user_id) = extract_user_id(&headers, &state.config.jwt_secret) {
        enrich_with_reactions(&state.db, &mut all_posts, user_id).await;
    }

    Ok(Json(FeedResponse {
        cursor: None,
        has_more: all_posts.len() >= 100,
        items: all_posts,
        phase: None,
    }))
}

#[derive(Deserialize)]
struct CombinedQuery {
    ids: Option<String>,
    cursor: Option<String>,
    phase: Option<String>,
    since: Option<String>,
    sort: Option<String>,
}

/// GET /api/feed/combined?ids=cats,dogs — Merges interest-based public content + linked-account timeline
async fn combined_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<CombinedQuery>,
) -> Result<impl IntoResponse, AppError> {
    let mut interest_ids: Vec<String> = query
        .ids
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    // If no interest IDs were passed in the query, load them from the user's profile
    if interest_ids.is_empty() {
        if let Ok(user_id) = extract_user_id(&headers, &state.config.jwt_secret)
            && let Ok(Some(user)) = crate::db::users::UserRow::find_by_id(&state.db, user_id).await {
                interest_ids = user.interests.clone();
                if !interest_ids.is_empty() {
                    tracing::info!("[FEED] Loaded {} interests from user profile", interest_ids.len());
                }
            }
    }

    let sources = if !interest_ids.is_empty() {
        interest_sources::get_all_sources_for_interests(&interest_ids)
    } else {
        Vec::new()
    };

    // Parse cursor (base64-encoded JSON {"ca":"...","uri":"..."})
    let parsed_cursor: Option<(String, String)> = query.cursor.as_deref().and_then(|raw| {
        use base64::Engine;
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(raw).ok()?;
        let obj: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        let ca = obj.get("ca")?.as_str()?.to_string();
        let uri = obj.get("uri")?.as_str()?.to_string();
        Some((ca, uri))
    });
    let cursor_ref = parsed_cursor.as_ref().map(|(ca, uri)| (ca.as_str(), uri.as_str()));

    // -------------------------------------------------------------------------
    // PHASE: seed — social-graph-priority fast load, <500ms target
    // -------------------------------------------------------------------------
    if query.phase.as_deref() == Some("seed") {
        // Seed phase: load posts from the user's social graph first (mutuals → follows → global).
        // All NSFW filtering happens in Rust so SQL queries can use indexes.

        // NSFW label values (from self-labels in appview_posts.labels JSON array)
        const NSFW_LABELS: &[&str] = &["nsfw", "porn", "sexual", "nudity", "graphic-media", "adult"];
        // NSFW hashtag patterns (checked against post text) — use word-boundary-safe tags only
        const NSFW_TAGS: &[&str] = &["#nsfw", "#porn", "#adultcontent", "#sexual", "#nude", "#lewd",
            "#18plus", "#xxx", "#boobs", "#nipples", "#pussy",
            "#gayporn", "#furrynsfw", "#rule34", "#onlyfans",
            "#horny", "#kink", "#bdsm", "#fetish", "#milf",
            "#thot", "#slut", "#camgirl", "#naked"];

        /// Check if a post should be filtered as NSFW (labels + text hashtags).
        fn is_nsfw_post(text: &Option<String>, labels: &Option<serde_json::Value>) -> bool {
            // Check labels JSON array: ["nsfw", "porn", ...]
            if let Some(lbl) = labels {
                if let Some(arr) = lbl.as_array() {
                    if arr.iter().filter_map(|v| v.as_str()).any(|l| NSFW_LABELS.contains(&l)) {
                        return true;
                    }
                }
            }
            // Check text for NSFW hashtags
            if let Some(t) = text {
                let lower = t.to_lowercase();
                if NSFW_TAGS.iter().any(|tag| lower.contains(tag)) {
                    return true;
                }
            }
            false
        }

        // Row type: (uri, cid, author_did, text, created_at, embeds, labels, author_handle, like_count, repost_count, reply_count, indexed_at)
        type SeedRow = (String, String, String, Option<String>, Option<chrono::DateTime<chrono::Utc>>, Option<serde_json::Value>, Option<serde_json::Value>, Option<String>, Option<i32>, Option<i32>, Option<i32>, Option<chrono::DateTime<chrono::Utc>>);

        // Step 1: Get user's followed Bluesky handles from the follows table.
        // followed_actor contains URLs like "https://bsky.app/profile/handle.bsky.social"
        let followed_handles: Vec<String> = if let Ok(user_id) = extract_user_id(&headers, &state.config.jwt_secret) {
            sqlx::query_scalar::<_, Option<String>>(
                "SELECT DISTINCT
                    CASE
                        WHEN followed_actor LIKE 'https://bsky.app/profile/%' THEN
                            substring(followed_actor from 'https://bsky\\.app/profile/(.+)')
                        WHEN followed_actor LIKE 'http://bsky.app/profile/%' THEN
                            substring(followed_actor from 'http://bsky\\.app/profile/(.+)')
                        WHEN followed_actor LIKE 'did:plc:%' THEN followed_actor
                        ELSE NULL
                    END
                 FROM follows
                 WHERE follower_id = $1
                   AND source_platform = 'bluesky'
                   AND followed_actor IS NOT NULL"
            )
            .bind(user_id)
            .fetch_all(&state.db)
            .await
            .unwrap_or_default()
            .into_iter()
            .flatten()
            .collect()
        } else {
            vec![]
        };

        tracing::info!("[FEED] seed phase: {} followed Bluesky handles", followed_handles.len());

        // Step 1b: Resolve followed handles to DIDs via appview_did_handle table.
        // Most appview_posts have author_did but not author_handle, so we need DIDs.
        // Also build a did→handle map for display.
        let mut did_to_handle: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        let followed_dids: Vec<String> = if !followed_handles.is_empty() {
            // First try the local mapping table
            let local_rows: Vec<(String, String)> = sqlx::query_as(
                "SELECT DISTINCT did, handle FROM appview_did_handle WHERE handle = ANY($1::text[])"
            )
            .bind(&followed_handles)
            .fetch_all(&state.db)
            .await
            .unwrap_or_default();

            let local_dids: Vec<String> = local_rows.iter().map(|(d, _)| d.clone()).collect();
            for (d, h) in &local_rows {
                did_to_handle.insert(d.clone(), h.clone());
            }

            tracing::info!("[FEED] seed phase: {} DIDs resolved locally from handles", local_dids.len());

            // For handles not resolved locally, batch-resolve via Bluesky getProfiles API
            let unresolved: Vec<String> = followed_handles.iter()
                .filter(|h| !local_dids.iter().any(|d| d == *h))
                .cloned()
                .collect();

            let mut all_dids = local_dids;
            if !unresolved.is_empty() {
                // Batch resolve via Bluesky API (up to 25 at a time, repeated actors= params)
                for chunk in unresolved.chunks(25) {
                    let actors_query = chunk.iter().map(|h| format!("actors={}", h)).collect::<Vec<_>>().join("&");
                    let url = format!("https://public.api.bsky.app/xrpc/app.bsky.actor.getProfiles?{}", actors_query);
                    match reqwest::Client::new()
                        .get(&url)
                        .timeout(std::time::Duration::from_secs(3))
                        .send()
                        .await
                    {
                        Ok(resp) if resp.status().is_success() => {
                            if let Ok(json) = resp.json::<serde_json::Value>().await {
                                if let Some(profiles) = json.get("profiles").and_then(|p| p.as_array()) {
                                    for profile in profiles {
                                        if let (Some(handle), Some(did)) = (
                                            profile.get("handle").and_then(|h| h.as_str()),
                                            profile.get("did").and_then(|d| d.as_str())
                                        ) {
                                            // Cache the resolution
                                            let _ = sqlx::query(
                                                "INSERT INTO appview_did_handle (did, handle) VALUES ($1, $2)
                                                 ON CONFLICT (did) DO UPDATE SET handle = $2"
                                            )
                                            .bind(did).bind(handle)
                                            .execute(&state.db).await;
                                            all_dids.push(did.to_string());
                                            did_to_handle.insert(did.to_string(), handle.to_string());
                                        }
                                    }
                                }
                            }
                        }
                        Ok(resp) => {
                            tracing::warn!("[FEED] getProfiles returned {} for {} handles", resp.status(), chunk.len());
                        }
                        Err(e) => {
                            tracing::warn!("[FEED] getProfiles failed: {}", e);
                        }
                    }
                }
            }

            // Backfill: UPDATE appview_posts.author_handle for all posts by these DIDs.
            // This fixes the root cause — the consumer never populated author_handle.
            // Future queries will find the handle directly in the posts table.
            if !did_to_handle.is_empty() {
                let dids: Vec<String> = did_to_handle.keys().cloned().collect();
                let _ = sqlx::query(
                    "UPDATE appview_posts p SET author_handle = h.handle
                     FROM appview_did_handle h
                     WHERE p.author_did = h.did
                       AND p.author_handle IS NULL
                       AND h.did = ANY($1::text[])"
                )
                .bind(&dids)
                .execute(&state.db).await;
                tracing::info!("[FEED] seed phase: backfilled author_handle for {} DIDs", dids.len());
            }

            all_dids
        } else {
            vec![]
        };

        tracing::info!("[FEED] seed phase: {} followed DIDs resolved", followed_dids.len());

        // Step 1c: Fetch muted DIDs and filter them from followed list
        let muted_dids = get_muted_dids(&state.db, &headers, &state.config.jwt_secret).await;
        let muted_did_set: std::collections::HashSet<String> = muted_dids.iter().cloned().collect();
        let followed_dids: Vec<String> = followed_dids.into_iter()
            .filter(|d| !muted_did_set.contains(d))
            .collect();
        if !muted_did_set.is_empty() {
            tracing::info!("[FEED] seed phase: filtered {} muted DIDs from followed list", muted_did_set.len());
        }

        // ──────────────────────────────────────────────────────────────────────
        // Real "popular" feed: Bluesky hot-classic + Mastodon trending statuses
        // Filtered by user's interest hashtags for a tailored discover feed
        // ──────────────────────────────────────────────────────────────────────
        if query.sort.as_deref() == Some("popular") {
            let http = reqwest::Client::new();
            let mut popular_posts: Vec<FeedPost> = Vec::new();

            // Collect user's interest hashtags for filtering
            let mut interest_tags: Vec<String> = Vec::new();
            for (_, source) in &sources {
                for hashtag in &source.mastodon_hashtags {
                    let tag = hashtag.trim_start_matches('#').to_lowercase();
                    if !interest_tags.contains(&tag) { interest_tags.push(tag); }
                }
                if let Some(ref search_term) = source.bluesky_search {
                    for word in search_term.split_whitespace() {
                        let w = word.to_lowercase();
                        if !interest_tags.contains(&w) { interest_tags.push(w); }
                    }
                }
            }

            tracing::info!("[FEED] popular: filtering by {} interest tags: {:?}", interest_tags.len(), interest_tags.iter().take(10).collect::<Vec<_>>());

            // 1. Fetch Bluesky hot-classic feed (public, no auth required)
            // Fetch more (100) so we have enough after hashtag filtering
            let hot_url = "https://public.api.bsky.app/xrpc/app.bsky.feed.getFeed?feed=at://did:plc:z72i7hdynmk6r22z27h6tvur/app.bsky.feed.generator/hot-classic&limit=100";
            match http.get(hot_url).timeout(std::time::Duration::from_secs(5)).send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(json) = resp.json::<serde_json::Value>().await {
                        if let Some(feed) = json.get("feed").and_then(|f| f.as_array()) {
                            tracing::info!("[FEED] popular: Bluesky hot-classic returned {} items", feed.len());
                            for item in feed {
                                if let Some(post) = normalize_bluesky_post(item) {
                                    popular_posts.push(post);
                                }
                            }
                        }
                    }
                }
                Ok(resp) => tracing::warn!("[FEED] popular: Bluesky hot-classic status {}", resp.status()),
                Err(e) => tracing::warn!("[FEED] popular: Bluesky hot-classic error: {}", e),
            }

            // 2. Fetch Mastodon trending statuses from linked instance
            if let Ok(user_id) = extract_user_id(&headers, &state.config.jwt_secret) {
                if let Ok(accounts) = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id).await {
                    for acct in accounts.iter().filter(|a| a.provider == "mastodon") {
                        let instance = acct.metadata.get("instance").and_then(|v| v.as_str())
                            .unwrap_or_else(|| {
                                acct.external_username.rsplit('@').next().unwrap_or("mastodon.social")
                            });
                        let trending_url = format!("https://{}/api/v1/trends/statuses?limit=40", instance);
                        match http.get(&trending_url)
                            .timeout(std::time::Duration::from_secs(5))
                            .header("Authorization", format!("Bearer {}", acct.access_token))
                            .send().await
                        {
                            Ok(resp) if resp.status().is_success() => {
                                if let Ok(statuses) = resp.json::<serde_json::Value>().await {
                                    if let Some(arr) = statuses.as_array() {
                                        tracing::info!("[FEED] popular: Mastodon trending from {} returned {} items", instance, arr.len());
                                        for status in arr {
                                            if let Some(post) = normalize_mastodon_post(status) {
                                                popular_posts.push(post);
                                            }
                                        }
                                    }
                                }
                            }
                            Ok(resp) => tracing::warn!("[FEED] popular: Mastodon trending from {} status {}", instance, resp.status()),
                            Err(e) => tracing::warn!("[FEED] popular: Mastodon trending from {} error: {}", instance, e),
                        }
                    }
                }
            }

            // 3. Filter muted accounts
            popular_posts.retain(|p| {
                if let Some(ref ext_id) = p.author_external_id {
                    if muted_did_set.contains(ext_id) { return false; }
                }
                let handle_clean = p.author.handle.trim_start_matches('@').to_lowercase();
                !muted_dids.iter().any(|m| m.to_lowercase() == handle_clean)
            });

            // 4. Filter by interest hashtags (if user has interests)
            if !interest_tags.is_empty() {
                let before = popular_posts.len();
                popular_posts.retain(|p| {
                    let content_lower = p.content.to_lowercase();
                    // Check if post contains any of the user's interest hashtags
                    interest_tags.iter().any(|tag| {
                        content_lower.contains(&format!("#{}", tag)) ||
                        content_lower.contains(&format!(" {}", tag)) ||
                        content_lower.starts_with(tag)
                    })
                });
                tracing::info!("[FEED] popular: hashtag filter {} → {} posts", before, popular_posts.len());
            }

            // 5. Sort by engagement score (likes×3 + reposts×2 + replies×1)
            popular_posts.sort_by(|a, b| {
                let score_a = a.likes_count as i64 * 3 + a.shares_count as i64 * 2 + a.replies_count as i64;
                let score_b = b.likes_count as i64 * 3 + b.shares_count as i64 * 2 + b.replies_count as i64;
                score_b.cmp(&score_a).then_with(|| b.created_at.cmp(&a.created_at))
            });
            popular_posts.truncate(30);

            tracing::info!("[FEED] popular: returning {} posts (filtered by interests)", popular_posts.len());
            let mut resp_headers = HeaderMap::new();
            resp_headers.insert("Cache-Control", "no-store".parse().unwrap());
            return Ok((resp_headers, Json(FeedResponse {
                items: popular_posts,
                cursor: None,
                has_more: true,
                phase: Some("seed".to_string()),
            })));
        }

        // Step 2: Query recent posts from followed accounts by author_did (fast with index)
        let sort_mode = query.sort.as_deref().unwrap_or("popular");
        let seed_rows: Vec<SeedRow> = if !followed_dids.is_empty() {
            let (order_clause, time_filter) = match sort_mode {
                "popular" => (
                    "(COALESCE(like_count,0) * 3 + COALESCE(repost_count,0) * 2 + COALESCE(reply_count,0) * 1) DESC, created_at DESC NULLS LAST",
                    "AND created_at > now() - interval '24 hours'"
                ),
                "new" => (
                    "indexed_at DESC NULLS LAST",
                    ""
                ),
                _ => (
                    "created_at DESC NULLS LAST",
                    ""
                ),
            };
            let sql = format!(
                r#"SELECT uri, cid, author_did, text, created_at, embeds, labels, author_handle,
                          like_count, repost_count, reply_count, indexed_at
                   FROM appview_posts
                   WHERE author_did = ANY($1::text[])
                     AND reply_parent IS NULL
                     AND text IS NOT NULL AND text != ''
                     AND created_at <= now()
                     {}
                   ORDER BY {}
                   LIMIT 60"#,
                time_filter, order_clause
            );
            sqlx::query_as(&sql)
            .bind(&followed_dids)
            .fetch_all(&state.db)
            .await
            .unwrap_or_else(|e| { tracing::error!("[FEED] seed follows query error: {}", e); vec![] })
        } else {
            vec![]
        };

        tracing::info!("[FEED] seed phase: {} raw rows from followed accounts", seed_rows.len());

        // Step 2b: Fetch Mastodon timeline (if linked) in parallel with the DB query.
        // This adds Mastodon content to the seed without blocking on it.
        let mastodon_posts: Vec<FeedPost> = if let Ok(user_id) = extract_user_id(&headers, &state.config.jwt_secret) {
            if let Ok(accounts) = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id).await {
                let mastodon_accts: Vec<_> = accounts.iter().filter(|a| a.provider == "mastodon").collect();
                if !mastodon_accts.is_empty() {
                    let http = reqwest::Client::new();
                    let mut m_posts = Vec::new();
                    for acct in mastodon_accts {
                        if let Ok(posts) = fetch_mastodon_timeline(&http, acct).await {
                            m_posts.extend(posts);
                        }
                    }
                    tracing::info!("[FEED] seed phase: {} Mastodon posts fetched", m_posts.len());
                    m_posts
                } else {
                    vec![]
                }
            } else {
                vec![]
            }
        } else {
            vec![]
        };

        // Step 3: If not enough posts from follows, fall back to most recent posts.
        // Fetch 100 rows (extra for NSFW filtering), then filter in Rust, take 30.
        let seed_rows: Vec<SeedRow> = if seed_rows.len() < 20 {
            let (order_clause, time_filter) = match sort_mode {
                "popular" => (
                    "(COALESCE(like_count,0) * 3 + COALESCE(repost_count,0) * 2 + COALESCE(reply_count,0) * 1) DESC, created_at DESC NULLS LAST",
                    "AND created_at > now() - interval '24 hours'"
                ),
                "new" => (
                    "indexed_at DESC NULLS LAST",
                    ""
                ),
                _ => (
                    "created_at DESC NULLS LAST",
                    ""
                ),
            };
            let fallback_sql = format!(
                r#"SELECT uri, cid, author_did, text, created_at, embeds, labels, author_handle,
                          like_count, repost_count, reply_count, indexed_at
                   FROM appview_posts
                   WHERE reply_parent IS NULL
                     AND text IS NOT NULL AND text != ''
                     AND created_at <= now()
                     AND author_handle IS NOT NULL AND author_handle != ''
                     {}
                   ORDER BY {}
                   LIMIT 100"#,
                time_filter, order_clause
            );
            let fallback: Vec<SeedRow> = sqlx::query_as(&fallback_sql)
            .fetch_all(&state.db)
            .await
            .unwrap_or_else(|e| { tracing::error!("[FEED] seed fallback query error: {}", e); vec![] });

            tracing::info!("[FEED] seed phase: fallback returned {} rows", fallback.len());

            // Merge: followed posts first (deduped by URI), then fallback fill
            // Also filter out muted DIDs from fallback results
            let mut seen: std::collections::HashSet<String> = seed_rows.iter().map(|r| r.0.clone()).collect();
            let mut merged = seed_rows;
            for row in fallback {
                if seen.insert(row.0.clone()) && !muted_did_set.contains(&row.2) {
                    merged.push(row);
                }
            }
            merged
        } else {
            seed_rows
        };

        // Step 4: NSFW filtering, mute filtering, and deduplication in Rust
        // First pass: filter NSFW, muted accounts, and conservative video
        let filtered: Vec<&SeedRow> = seed_rows.iter().filter(|row| {
            // Filter muted accounts by DID
            if !muted_did_set.is_empty() && muted_did_set.contains(&row.2) { return false; }
            if is_nsfw_post(&row.3, &row.6) { return false; }
            // Conservative: if this is a fallback post (not from follows) with a video embed
            // and no labels at all, skip it — we can't verify video content.
            // Posts from followed accounts are trusted (user curated them).
            if row.6.is_none() || row.6.as_ref().map(|v| v.is_null()).unwrap_or(true) {
                if let Some(emb) = &row.5 {
                    if let Some(arr) = emb.as_array() {
                        let has_video = arr.iter().any(|e| e.get("type").and_then(|v| v.as_str()) == Some("video"));
                        let is_followed = followed_dids.iter().any(|d| row.2 == *d);
                        if has_video && !is_followed { return false; }
                    }
                }
            }
            true
        }).collect();

        // Second pass: deduplicate by (author_did + normalized text) to remove
        // automated repeated posts (e.g., "just went live" notifications)
        let mut seen_content: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();
        let seed_posts: Vec<FeedPost> = filtered.into_iter().filter(|row| {
            let text_key = row.3.as_deref().unwrap_or("").to_lowercase();
            // Normalize: strip URLs and whitespace for dedup comparison
            let normalized = text_key
                .split_whitespace()
                .filter(|w| !w.starts_with("http"))
                .collect::<Vec<_>>().join(" ");
            let key = (row.2.clone(), normalized);
            seen_content.insert(key)
        }).take(30).map(|(uri, cid, did, text, created, embeds, _labels, author_handle, like_count, repost_count, reply_count, _indexed_at)| {
            // Handle should now be populated by the backfill above.
            // Fall back to did_to_handle map if backfill hasn't committed yet.
            let display_handle = author_handle
                .as_deref().filter(|s| !s.is_empty()).map(|s| s.to_string())
                .or_else(|| did_to_handle.get(did).cloned())
                .unwrap_or_else(|| "unknown".to_string());

            let mut media = vec![];
            let mut embed_info = vec![];
            if let Some(emb) = &embeds {
                if let Some(arr) = emb.as_array() {
                    for e in arr {
                        let etype = e.get("type").and_then(|v| v.as_str()).unwrap_or("");
                        match etype {
                            "image" => {
                                let cid = e.get("cid").and_then(|v| v.as_str()).unwrap_or("");
                                if !cid.is_empty() {
                                    media.push(MediaAttachment {
                                        url: format!("https://cdn.bsky.app/img/feed_fullsize/plain/{}/{}@jpeg", did, cid),
                                        thumbnail_url: Some(format!("https://cdn.bsky.app/img/feed_thumbnail/plain/{}/{}@jpeg", did, cid)),
                                        mime_type: Some("image/jpeg".to_string()),
                                        width: None, height: None, alt_text: None,
                                    });
                                }
                            }
                            "video" => {
                                let vid_cid = e.get("cid").and_then(|v| v.as_str()).unwrap_or("");
                                if !vid_cid.is_empty() {
                                    media.push(MediaAttachment {
                                        url: format!("https://video.bsky.app/watch/{}/{}/playlist.m3u8", did, vid_cid),
                                        thumbnail_url: None,
                                        mime_type: Some("video/mp4".to_string()),
                                        width: None, height: None, alt_text: None,
                                    });
                                }
                            }
                            "link" => {
                                let url = e.get("url").and_then(|v| v.as_str()).unwrap_or("");
                                let title = e.get("title").and_then(|v| v.as_str());
                                embed_info.push(EmbedInfo {
                                    kind: "link".to_string(),
                                    url: url.to_string(),
                                    title: title.map(|s| s.to_string()),
                                    description: None, thumbnail: None,
                                });
                            }
                            _ => {}
                        }
                    }
                }
            }

            FeedPost {
                id: uri.clone(),
                source: "bluesky".to_string(),
                author: AuthorInfo {
                    handle: format!("@{}", display_handle),
                    display_name: None, avatar: None,
                },
                content: text.clone().unwrap_or_default(),
                content_type: if !media.is_empty() { "image" } else { "short" }.to_string(),
                media, embeds: embed_info,
                likes_count: like_count.unwrap_or(0) as u32,
                shares_count: repost_count.unwrap_or(0) as u32,
                replies_count: reply_count.unwrap_or(0) as u32,
                created_at: created.map(|c| c.to_rfc3339()).unwrap_or_default(),
                url: Some(uri.clone()),
                thread_id: Some(format!("bluesky:{}", uri)),
                start_time: None, end_time: None, location: None, display_name: None, action_text: None, group_name: None,
                reaction_counts: None, user_reaction: None,
                cid: Some(cid.clone()),
                author_url: Some(format!("https://bsky.app/profile/{}", did)),
                reposted_by: None, boosted_by: None, quoted_post_uri: None,
                is_reshare: Some(false), original_post: None,
                is_own: None, is_following: None, follow_pending: None,
                cross_posts: vec![], author_external_id: Some(did.clone()),
            }
        }).collect();

        // Merge Mastodon posts into the seed, filtering muted accounts
        let mut all_seed_posts = seed_posts;
        let mastodon_posts: Vec<FeedPost> = mastodon_posts.into_iter()
            .filter(|p| {
                // Filter by author_external_id (Mastodon numeric ID) if muted
                if let Some(ref ext_id) = p.author_external_id {
                    if muted_did_set.contains(ext_id) { return false; }
                }
                // Also filter by handle match against muted handles
                let handle_clean = p.author.handle.trim_start_matches('@').to_lowercase();
                !muted_dids.iter().any(|m| m.to_lowercase() == handle_clean)
            })
            .collect();
        all_seed_posts.extend(mastodon_posts);
        // Sort by the selected mode
        match sort_mode {
            "popular" => {
                all_seed_posts.sort_by(|a, b| {
                    let score_a = a.likes_count * 3 + a.shares_count * 2 + a.replies_count;
                    let score_b = b.likes_count * 3 + b.shares_count * 2 + b.replies_count;
                    score_b.cmp(&score_a).then_with(|| b.created_at.cmp(&a.created_at))
                });
            }
            "new" => {
                // For "new" sort, we don't have indexed_at in FeedPost, so fall back to created_at
                // (the DB query already ordered by indexed_at DESC)
                all_seed_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
            }
            _ => {
                all_seed_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
            }
        }
        // Take top 30
        all_seed_posts.truncate(30);

        let seed_cursor = if !all_seed_posts.is_empty() {
            let oldest = all_seed_posts.last().unwrap();
            let payload = serde_json::json!({"ca": oldest.created_at, "uri": oldest.id});
            use base64::Engine;
            Some(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload.to_string()))
        } else {
            None
        };

        tracing::info!("[FEED] seed phase returning {} posts", all_seed_posts.len());
        let mut resp_headers = HeaderMap::new();
        resp_headers.insert("Cache-Control", "no-store".parse().unwrap());
        return Ok((resp_headers, Json(FeedResponse {
            cursor: seed_cursor,
            has_more: true,
            items: all_seed_posts,
            phase: Some("seed".to_string()),
        })));
    }

    // -------------------------------------------------------------------------
    // PHASE: full (default) — existing 27-way parallel fanout
    // -------------------------------------------------------------------------
    let since_ca: Option<String> = query.since.as_ref().and_then(|raw| {
        use base64::Engine;
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(raw).ok()?;
        let obj: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        obj.get("ca")?.as_str().map(|s| s.to_string())
    });

    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());
    let mut all_posts: Vec<FeedPost> = Vec::new();
    let mut seen_ids: std::collections::HashSet<String> = std::collections::HashSet::new();

    // 1. Linked-account timelines — fetch all in parallel (so follows are never squeezed out)
    if let Ok(user_id) = extract_user_id(&headers, &state.config.jwt_secret) {
        if let Ok(accounts) = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id).await {
            let timeline_futs: Vec<_> = accounts.iter().map(|acct| {
                let http = &http;
                async move {
                    match acct.provider.as_str() {
                        "bluesky" => {
                            match tokio::time::timeout(Duration::from_secs(3), fetch_bluesky_timeline(http, acct)).await {
                                Ok(Ok(posts)) => posts,
                                Ok(Err(e)) => { tracing::warn!("[FEED] Bluesky timeline error: {}", e); vec![] }
                                Err(_) => { tracing::warn!("[FEED] Bluesky timeline timed out"); vec![] }
                            }
                        }
                        "mastodon" => {
                            match tokio::time::timeout(Duration::from_secs(3), fetch_mastodon_timeline(http, acct)).await {
                                Ok(Ok(posts)) => posts,
                                Ok(Err(e)) => { tracing::warn!("[FEED] Mastodon timeline error: {}", e); vec![] }
                                Err(_) => { tracing::warn!("[FEED] Mastodon timeline timed out"); vec![] }
                            }
                        }
                        "lemmy" => {
                            match tokio::time::timeout(Duration::from_secs(3), fetch_lemmy_timeline(http, acct)).await {
                                Ok(Ok(posts)) => posts,
                                Ok(Err(e)) => { tracing::warn!("[FEED] Lemmy timeline error: {}", e); vec![] }
                                Err(_) => { tracing::warn!("[FEED] Lemmy timeline timed out"); vec![] }
                            }
                        }
                        _ => vec![],
                    }
                }
            }).collect();

            let timeline_results: Vec<Vec<FeedPost>> = futures::future::join_all(timeline_futs).await;
            for posts in timeline_results {
                for post in posts {
                    if seen_ids.insert(post.id.clone()) {
                        all_posts.push(post);
                    }
                }
            }
        }
    }

    // 2. Imported posts (Facebook, Instagram, etc.)
    if let Ok(user_id) = extract_user_id(&headers, &state.config.jwt_secret)
        && let Ok(imported) = sqlx::query_as::<_, crate::db::posts::PostRow>(
            "SELECT * FROM posts WHERE user_id = $1 AND is_imported = true ORDER BY original_ts DESC LIMIT 50"
        )
        .bind(user_id)
        .fetch_all(&state.db)
        .await
        {
            for row in imported {
                let author_info = AuthorInfo {
                    handle: format!("@{}@{}", "user", crate::activitypub::actor::ap_domain()),
                    display_name: Some("User".to_string()),
                    avatar: None,
                };
                let post = crate::api::profile::post_row_to_feed_post(&row, &author_info, None);
                if seen_ids.insert(post.id.clone()) {
                    all_posts.push(post);
                }
            }
        }

    // 3. RSS feed items
    if let Ok(user_id) = extract_user_id(&headers, &state.config.jwt_secret) {
        if let Ok(items) = crate::db::rss::RssFeedItemRow::feed_for_user_with_labels(&state.db, user_id, 50, 0).await {
            for item in items {
                let post_id = format!("rss:{}", item.link.as_deref().unwrap_or(&item.title.clone().unwrap_or_default()));
                if seen_ids.insert(post_id.clone()) {
                    let author_name = item.author.clone().unwrap_or_else(|| item.subscription_label.clone());
                    let content_text = item.description.clone()
                        .or_else(|| item.content.clone())
                        .or_else(|| item.title.clone())
                        .unwrap_or_else(|| "(no content)".to_string());
                    let mut embeds = vec![];
                    if let Some(ref link) = item.link {
                        embeds.push(EmbedInfo {
                            kind: "link".to_string(),
                            url: link.clone(),
                            title: item.title.clone(),
                            description: None,
                            thumbnail: None,
                        });
                    }
                    all_posts.push(FeedPost {
                        id: post_id,
                        source: "rss".to_string(),
                        author: AuthorInfo {
                            handle: author_name.clone(),
                            display_name: Some(author_name),
                            avatar: None,
                        },
                        content: content_text,
                        content_type: "link".to_string(),
                        media: vec![],
                        embeds,
                        likes_count: 0,
                        shares_count: 0,
                        replies_count: 0,
                        created_at: item.pub_date.to_rfc3339(),
                        url: item.link.clone(),
                        thread_id: None,
                        start_time: None, end_time: None, location: None, display_name: None, action_text: None, group_name: None,
                        reaction_counts: None,
                        user_reaction: None,
                        cid: None,
                        author_url: None,
                        reposted_by: None,
                        boosted_by: None,
                        quoted_post_uri: None,
        is_reshare: Some(false),
        original_post: None,
        is_own: None,
        is_following: None,
        follow_pending: None,
        cross_posts: vec![],
        author_external_id: None,
    })
}
            }
        }
    }

    // 4. Interest-based public content (fill remaining slots)
    // Phase 4a: AppView searches — ALL IN PARALLEL (fast local DB)
    {
        // Dedupe interests — the user's interests list may have duplicates
        let mut seen_interests: std::collections::HashSet<String> = std::collections::HashSet::new();
        let unique_sources: Vec<&(_, _)> = sources.iter().filter(|(id, _)| seen_interests.insert(id.clone())).collect();
        
        // Collect all unique hashtags across all interests
        let mut all_tags: std::collections::HashSet<String> = std::collections::HashSet::new();
        for (_, source) in &unique_sources {
            for hashtag in &source.mastodon_hashtags {
                all_tags.insert(hashtag.trim_start_matches('#').to_string());
            }
            if let Some(ref search_term) = source.bluesky_search {
                for word in search_term.split_whitespace() {
                    all_tags.insert(word.to_string());
                }
            }
        }
        
        tracing::info!("[FEED] Phase 4a: searching AppView for {} unique hashtags", all_tags.len());
        
        // Run appview_search calls in parallel, throttled to 8 concurrent
        // (DB pool is ~10 connections; leave headroom for other queries)
        let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(8));
        let search_futs: Vec<_> = all_tags.iter().map(|tag| {
            let tag = tag.clone();
            let pool = state.db.clone();
            let sem = sem.clone();
            let cur = cursor_ref;
            async move {
                let _permit = sem.acquire().await.unwrap();
                let posts = appview_search(&pool, &tag, 15, cur).await;
                (tag, posts)
            }
        }).collect();
        
        let results = futures::future::join_all(search_futs).await;
        for (tag, posts) in results {
            tracing::debug!("[FEED] appview_search('{}') returned {} posts", tag, posts.len());
            for post in posts {
                // Skip posts already returned in seed phase
                if let Some(ref since) = since_ca {
                    if post.created_at.as_str() >= since.as_str() {
                        continue;
                    }
                }
                if seen_ids.insert(post.id.clone()) {
                    all_posts.push(post);
                }
            }
        }
    }

    // Phase 4b: External API calls — DISABLED for performance
    // The AppView has 14M+ posts indexed locally — external API calls (Mastodon hashtags,
    // Bluesky feed generators) are too slow and cause 30s+ feed load times.
    // These will be re-enabled as a background pre-fetch job in Sprint 8.
    // For now, AppView local DB searches (Phase 4a) provide all the content.

    // Debug: log source breakdown before sort
    let mut source_counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for p in &all_posts {
        *source_counts.entry(p.source.clone()).or_default() += 1;
    }
    tracing::debug!("[FEED] combined_feed returning {} posts: {:?}", all_posts.len(), source_counts);
    for p in all_posts.iter().take(10) {
        tracing::debug!("[FEED] sample: source={} author={} content={}", p.source, p.author.handle, p.content.chars().take(60).collect::<String>());
    }

    // Filter out muted accounts from full phase results
    let muted_dids_full = get_muted_dids(&state.db, &headers, &state.config.jwt_secret).await;
    if !muted_dids_full.is_empty() {
        let muted_set: std::collections::HashSet<String> = muted_dids_full.iter().cloned().collect();
        all_posts.retain(|post| {
            if let Some(ref ext_id) = post.author_external_id {
                if muted_set.contains(ext_id) { return false; }
            }
            let handle_clean = post.author.handle.trim_start_matches('@').to_lowercase();
            !muted_dids_full.iter().any(|m| m.to_lowercase() == handle_clean)
        });
    }

    all_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    all_posts.truncate(200);

    if let Ok(user_id) = extract_user_id(&headers, &state.config.jwt_secret) {
        enrich_with_reactions(&state.db, &mut all_posts, user_id).await;
    }

    // Build cursor from the oldest post in the result set
    let response_cursor = if !all_posts.is_empty() {
        let oldest = all_posts.last().unwrap();
        let payload = serde_json::json!({"ca": oldest.created_at, "uri": oldest.id});
        use base64::Engine;
        Some(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload.to_string()))
    } else {
        None
    };

    // Use a lower threshold so the "load more" button appears even when Phase 2
    // returns fewer than 100 posts. The frontend will set has_more=false if a
    // subsequent loadMore returns no new posts.
    let has_more = response_cursor.is_some() && all_posts.len() >= 20;
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert("Cache-Control", "no-store".parse().unwrap());
    Ok((resp_headers, Json(FeedResponse {
        cursor: response_cursor,
        has_more,
        items: all_posts,
        phase: Some("full".to_string()),
    })))
}

async fn discover_feed_inner(http: &reqwest::Client, pool: &sqlx::PgPool) -> Result<Json<FeedResponse>, AppError> {
    let mut all_posts: Vec<FeedPost> = Vec::new();

    // Bluesky discover feed — get recent posts from local AppView index (NSFW filtered)
    let rows = sqlx::query_as::<_, (String, String, String, Option<String>, Option<chrono::DateTime<chrono::Utc>>, Option<serde_json::Value>, Option<String>)>(
        r#"SELECT uri, cid, author_did, text, created_at, embeds, author_handle
           FROM appview_posts
           WHERE text IS NOT NULL AND text != '' AND reply_parent IS NULL
             AND (labels IS NULL OR labels::text NOT LIKE '%nsfw%'
                  AND labels::text NOT LIKE '%porn%'
                  AND labels::text NOT LIKE '%sexual%'
                  AND labels::text NOT LIKE '%!warn%')
           ORDER BY created_at DESC NULLS LAST
           LIMIT 30"#,
    )
    .fetch_all(pool)
    .await
    .unwrap_or_default();

    // Resolve handles for all DIDs in the result set
    let did_set: Vec<String> = rows.iter().map(|(_, _, did, _, _, _, _)| did.clone()).collect();
    let handle_map = resolve_handles_map(pool, &did_set).await;

    for (uri, cid, did, text, created, embeds, author_handle) in rows {
        let display_handle = author_handle
            .as_deref().filter(|s| !s.is_empty()).map(|s| s.to_string())
            .or_else(|| handle_map.get(&did).map(|s| s.clone()))
            .unwrap_or_else(|| "unknown".to_string());

        // Parse embeds into MediaAttachment + EmbedInfo
        let mut media = vec![];
        let mut embed_info = vec![];
        if let Some(ref emb) = embeds {
            if let Some(arr) = emb.as_array() {
                for e in arr {
                    let etype = e.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    if etype == "image" {
                        let img_cid = e.get("cid").and_then(|v| v.as_str()).unwrap_or("");
                        if !img_cid.is_empty() {
                            media.push(MediaAttachment {
                                url: format!("https://cdn.bsky.app/img/feed_fullsize/plain/{}/{}@jpeg", did, img_cid),
                                thumbnail_url: Some(format!("https://cdn.bsky.app/img/feed_thumbnail/plain/{}/{}@jpeg", did, img_cid)),
                                mime_type: Some("image/jpeg".to_string()),
                                width: None, height: None, alt_text: None,
                            });
                        }
                    } else if etype == "video" {
                        let vid_cid = e.get("cid").and_then(|v| v.as_str()).unwrap_or("");
                        if !vid_cid.is_empty() {
                            media.push(MediaAttachment {
                                url: format!("https://video.bsky.app/watch/{}/{}/playlist.m3u8", did, vid_cid),
                                thumbnail_url: None,
                                mime_type: Some("video/mp4".to_string()),
                                width: None, height: None, alt_text: None,
                            });
                        }
                    } else if etype == "link" {
                        let url = e.get("url").and_then(|v| v.as_str()).unwrap_or("");
                        let title = e.get("title").and_then(|v| v.as_str());
                        let desc = e.get("description").and_then(|v| v.as_str());
                        let thumb = e.get("thumbnail").and_then(|v| v.as_str()).filter(|s| !s.is_empty());
                        embed_info.push(EmbedInfo {
                            kind: "link".to_string(), url: url.to_string(),
                            title: title.map(|s| s.to_string()), description: desc.map(|s| s.to_string()),
                            thumbnail: thumb.map(|s| s.to_string()),
                        });
                    } else if etype == "quote" {
                        let quote_uri = e.get("uri").and_then(|v| v.as_str()).unwrap_or("");
                        if !quote_uri.is_empty() {
                            embed_info.push(EmbedInfo {
                                kind: "quote".to_string(), url: quote_uri.to_string(),
                                title: None, description: None, thumbnail: None,
                            });
                        }
                    }
                }
            }
        }

        all_posts.push(FeedPost {
            id: uri.clone(),
            source: "bluesky".to_string(),
            author: AuthorInfo {
                handle: format!("@{}", display_handle),
                display_name: None,
                avatar: None,
            },
            content: text.unwrap_or_default(),
            content_type: if !media.is_empty() { "image" } else { "short" }.to_string(),
            media, embeds: embed_info,
            likes_count: 0, shares_count: 0, replies_count: 0,
            created_at: created.map(|c| c.to_rfc3339()).unwrap_or_default(),
            url: Some(uri.clone()),
            thread_id: Some(format!("bluesky:{}", uri)),
            start_time: None, end_time: None, location: None, display_name: None, action_text: None, group_name: None,
            reaction_counts: None, user_reaction: None,
            cid: Some(cid),
            author_url: Some(format!("https://bsky.app/profile/{}", did)),
            reposted_by: None, boosted_by: None, quoted_post_uri: None,
            is_reshare: Some(false), original_post: None,
            is_own: None, is_following: None, follow_pending: None,
            cross_posts: vec![], author_external_id: Some(did),
        });
    }

    // Mastodon public timeline (from mastodon.social)
    let mastodon_url = "https://mastodon.social/api/v1/timelines/public?limit=20&local=false";
    let mastodon_result = tokio::time::timeout(Duration::from_secs(5), http.get(mastodon_url).header("Accept", "application/json").send()).await;
    match mastodon_result {
        Ok(Ok(resp)) => {
            if let Ok(statuses) = resp.json::<serde_json::Value>().await
                && let Some(arr) = statuses.as_array() {
                    for item in arr {
                        if let Some(post) = normalize_mastodon_post(item) {
                            all_posts.push(post);
                        }
                    }
                }
        }
        _ => tracing::warn!("[DISCOVER] Mastodon public timeline timed out or failed"),
    }

    all_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    all_posts.truncate(50);

    Ok(Json(FeedResponse {
        cursor: None,
        has_more: false,
        items: all_posts,
        phase: None,
    }))
}

// ---------------------------------------------------------------------------
// Fetch helpers
// ---------------------------------------------------------------------------

async fn fetch_bluesky_timeline(
    http: &reqwest::Client,
    acct: &crate::db::accounts::LinkedAccountRow,
) -> Result<Vec<FeedPost>, String> {
    let instance = crate::oauth::bluesky::get_pds_url(&acct.metadata);

    if let Some(dpop_hex) = &acct.dpop_private_key
        && !dpop_hex.is_empty() {
            let dpop_bytes = hex::decode(dpop_hex).map_err(|e| format!("Invalid DPoP key: {}", e))?;
            let client = oauth::bluesky::BlueskyApiClient::new(
                &acct.access_token,
                &dpop_bytes,
                &instance,
            )?;
            match client.get_timeline(100, None).await {
                Ok(result) => {
                    let mut posts = Vec::new();
                    if let Some(feed) = result["feed"].as_array() {
                        for item in feed {
                            if let Some(post) = normalize_bluesky_post(item) {
                                posts.push(post);
                            }
                        }
                    }
                    return Ok(posts);
                }
                Err(e) => {
                    tracing::error!("Bluesky DPoP timeline failed: {}; falling back to Bearer auth", e);
                }
            }
        }

    let url = format!("{}/xrpc/app.bsky.feed.getTimeline?limit=100", instance);
    tracing::info!("Fetching Bluesky timeline from {} with Bearer auth", url);

    let resp = http
        .get(&url)
        .header("Authorization", format!("Bearer {}", acct.access_token))
        .send()
        .await
        .map_err(|e| format!("Bluesky timeline fetch failed: {}", e))?;

    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("Read failed: {}", e))?;
    if !status.is_success() {
        let status_code = status.as_u16();
        let end = text.len().min(300);
        tracing::error!("Bluesky timeline error ({}): {}", status_code, &text[..end]);
        if status_code == 401 || status_code == 403 {
            return Err("Session expired — please re-link your Bluesky account in Settings.".into());
        }
        return Err(format!("Bluesky timeline error ({}): {}", status_code, text));
    }
    tracing::debug!("Bluesky timeline ok from {} ({} bytes)", instance, text.len());

    let result: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| format!("JSON parse failed: {} — body: {}", e, text))?;

    let mut posts = Vec::new();
    if let Some(feed) = result["feed"].as_array() {
        tracing::info!("[bluesky-feed] Timeline returned {} items from {}", feed.len(), instance);
        let mut skipped = 0;
        for item in feed {
            if let Some(post) = normalize_bluesky_post(item) {
                posts.push(post);
            } else {
                skipped += 1;
            }
        }
        tracing::info!("[bluesky-feed] Normalized {} posts, skipped {} ({} bytes)", posts.len(), skipped, text.len());
        if !posts.is_empty() {
            for p in posts.iter().take(3) {
                tracing::debug!("[bluesky-feed] Sample post: id={}, author={}", p.id, p.author.handle);
            }
        }
    } else {
        tracing::warn!("[bluesky-feed] No 'feed' array in response from {}", instance);
    }
    Ok(posts)
}

async fn fetch_mastodon_timeline(
    _http: &reqwest::Client,
    acct: &crate::db::accounts::LinkedAccountRow,
) -> Result<Vec<FeedPost>, String> {
    let instance = acct.metadata["instance"].as_str().unwrap_or("mastodon.social");
    let client = oauth::mastodon::MastodonApiClient::new(&acct.access_token, instance);
    let result = client.get_home_timeline(100).await?;

    let mut posts = Vec::new();
    if let Some(arr) = result.as_array() {
        for item in arr {
            if let Some(post) = normalize_mastodon_post(item) {
                posts.push(post);
            }
        }
    }

    Ok(posts)
}

async fn fetch_lemmy_timeline(
    http: &reqwest::Client,
    acct: &crate::db::accounts::LinkedAccountRow,
) -> Result<Vec<FeedPost>, String> {
    let instance = acct.metadata["instance"].as_str().unwrap_or("lemmy.world");
    let jwt = acct.metadata["jwt"].as_str().unwrap_or(&acct.access_token);

    let result = oauth::lemmy::get_subscribed_posts(http, instance, jwt, 20).await?;
    let mut posts = Vec::new();
    if let Some(arr) = result["posts"].as_array() {
        for item in arr {
            if let Some(post) = normalize_lemmy_post(item) {
                posts.push(post);
            }
        }
    }
    Ok(posts)
}

// ---------------------------------------------------------------------------
// Post comments (for post detail view)
// ---------------------------------------------------------------------------
#[derive(Deserialize)]
struct CommentsQuery {
    post_id: String,
    source: String,
}

#[derive(Serialize)]
struct CommentItem {
    id: String,
    author_handle: String,
    author_avatar: Option<String>,
    content: String,
    created_at: String,
    parent_id: Option<String>,
    likes_count: u32,
}

async fn post_comments(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<CommentsQuery>,
) -> Result<Json<Vec<CommentItem>>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await.map_err(AppError::Database)?;

    match query.source.as_str() {
        "bluesky" => {
            let at_uri = query.post_id.trim_start_matches("bluesky:");
            let encoded: String = url::form_urlencoded::byte_serialize(at_uri.as_bytes()).collect();
            let url = format!("https://public.api.bsky.app/xrpc/app.bsky.feed.getPostThread?uri={}", encoded);

            let http = reqwest::Client::new();
            let resp = http.get(&url)
                .send().await
                .map_err(|e| AppError::Internal(format!("Failed to fetch Bluesky comments: {}", e)))?;
            let status = resp.status();
            let text = resp.text().await
                .map_err(|e| AppError::Internal(format!("Failed to read response: {}", e)))?;
            if !status.is_success() {
                return Err(AppError::Internal(format!("Bluesky API error ({}): {}", status.as_u16(), &text[..text.len().min(300)])));
            }
            let result: serde_json::Value = serde_json::from_str(&text)
                .map_err(|e| AppError::Internal(format!("JSON parse failed: {}", e)))?;

            let mut comments = Vec::new();
            if let Some(replies) = result["thread"]["replies"].as_array() {
                for reply in replies {
                    let post = &reply["post"];
                    let uri = post["uri"].as_str().unwrap_or("").to_string();
                    if uri.is_empty() { continue; }
                    comments.push(CommentItem {
                        id: uri,
                        author_handle: post["author"]["handle"].as_str().unwrap_or("unknown").to_string(),
                        author_avatar: post["author"]["avatar"].as_str().map(|s| s.to_string()),
                        content: post["record"]["text"].as_str().unwrap_or("").to_string(),
                        created_at: post["record"]["createdAt"].as_str().unwrap_or("").to_string(),
                        parent_id: None,
                        likes_count: post["likeCount"].as_u64().unwrap_or(0) as u32,
                    });
                }
            }
            Ok(Json(comments))
        }
        "mastodon" => {
            let mastodon_acct = match accounts.iter().find(|a| a.provider == "mastodon") {
                Some(a) => a,
                None => return Ok(Json(vec![])),
            };
            let instance = mastodon_acct.metadata["instance"].as_str().unwrap_or("mastodon.social");
            let status_id = query.post_id.trim_start_matches("mastodon:");
            let url = format!("https://{}/api/v1/statuses/{}/context", instance, status_id);

            let http = reqwest::Client::new();
            let resp = http.get(&url)
                .send().await
                .map_err(|e| AppError::Internal(format!("Failed to fetch Mastodon comments: {}", e)))?;
            let status = resp.status();
            let text = resp.text().await
                .map_err(|e| AppError::Internal(format!("Failed to read response: {}", e)))?;
            if !status.is_success() {
                return Err(AppError::Internal(format!("Mastodon API error ({}): {}", status.as_u16(), &text[..text.len().min(300)])));
            }
            let result: serde_json::Value = serde_json::from_str(&text)
                .map_err(|e| AppError::Internal(format!("JSON parse failed: {}", e)))?;

            let mut comments = Vec::new();
            if let Some(descendants) = result["descendants"].as_array() {
                for c in descendants {
                    let id = c["id"].as_str().unwrap_or("").to_string();
                    if id.is_empty() { continue; }
                    comments.push(CommentItem {
                        id,
                        author_handle: c["account"]["acct"].as_str().unwrap_or("unknown").to_string(),
                        author_avatar: c["account"]["avatar"].as_str().map(|s| s.to_string()),
                        content: strip_html(c["content"].as_str().unwrap_or("")),
                        created_at: c["created_at"].as_str().unwrap_or("").to_string(),
                        parent_id: c["in_reply_to_id"].as_str().map(|s| s.to_string()),
                        likes_count: c["favourites_count"].as_u64().unwrap_or(0) as u32,
                    });
                }
            }
            Ok(Json(comments))
        }
        "lemmy" => {
            let lemmy_acct = accounts.iter().find(|a| a.provider == "lemmy")
                .ok_or_else(|| AppError::NotFound("No Lemmy account linked".into()))?;

            let instance = lemmy_acct.metadata["instance"].as_str().unwrap_or("lemmy.world");
            let jwt = lemmy_acct.metadata["jwt"].as_str().unwrap_or(&lemmy_acct.access_token);

            let numeric_id: i64 = query.post_id.trim_start_matches("lemmy:").parse()
                .map_err(|_| AppError::BadRequest("Invalid post ID".into()))?;

            let http = reqwest::Client::new();
            let result = oauth::lemmy::get_post_comments(&http, instance, jwt, numeric_id).await
                .map_err(|e| AppError::Internal(format!("Failed to fetch comments: {}", e)))?;

            let mut comments = Vec::new();
            if let Some(arr) = result["comments"].as_array() {
                for c in arr {
                    let comment = &c["comment"];
                    let creator = &c["creator"];
                    let counts = &c["counts"];
                    let cid = comment["id"].as_i64().map(|i| i.to_string()).unwrap_or_default();
                    if cid.is_empty() { continue; }
                    comments.push(CommentItem {
                        id: cid,
                        author_handle: creator["name"].as_str().unwrap_or("unknown").to_string(),
                        author_avatar: creator["avatar"].as_str().map(|s| s.to_string()),
                        content: strip_html(comment["content"].as_str().unwrap_or("")),
                        created_at: comment["published"].as_str().unwrap_or("").to_string(),
                        parent_id: comment["parent_id"].as_i64().map(|i| i.to_string()),
                        likes_count: counts["score"].as_u64().unwrap_or(0) as u32,
                    });
                }
            }

            Ok(Json(comments))
        }
        _ => {
            Ok(Json(vec![]))
        }
    }
}

// ---------------------------------------------------------------------------
// Create reply (POST /api/feed/comments)
// ───────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct CreateReplyReq {
    post_id: String,
    source: String,
    content: String,
    parent_reply_id: Option<String>,
}

async fn create_reply(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateReplyReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await.map_err(AppError::Database)?;

    match req.source.as_str() {
        "bluesky" => {
            let acct = accounts.iter().find(|a| a.provider == "bluesky")
                .ok_or_else(|| AppError::NotFound("No Bluesky account linked".into()))?;
            let pds = crate::oauth::bluesky::get_pds_url(&acct.metadata);
            let did = acct.metadata["did"].as_str().unwrap_or(&acct.external_id);
            let http = reqwest::Client::new();

            let root_uri = req.post_id.trim_start_matches("bluesky:");
            let parent_uri = req.parent_reply_id.as_deref().unwrap_or(root_uri);

            let record = serde_json::json!({
                "$type": "app.bsky.feed.post",
                "text": req.content,
                "reply": {
                    "root": { "uri": root_uri, "cid": "" },
                    "parent": { "uri": parent_uri, "cid": "" }
                },
                "createdAt": chrono::Utc::now().to_rfc3339()
            });

            let body = serde_json::json!({
                "repo": did,
                "collection": "app.bsky.feed.post",
                "record": record,
            });

            let url = format!("{}/xrpc/com.atproto.repo.createRecord", pds);
            let resp = http.post(&url)
                .header("Authorization", format!("Bearer {}", acct.access_token))
                .header("Content-Type", "application/json")
                .json(&body)
                .send()
                .await
                .map_err(|e| AppError::Internal(format!("Failed to post Bluesky reply: {}", e)))?;

            let status = resp.status();
            let text = resp.text().await.map_err(|e| AppError::Internal(format!("Read failed: {}", e)))?;
            if !status.is_success() {
                return Err(AppError::Internal(format!("Bluesky reply failed ({}): {}", status.as_u16(), &text[..text.len().min(300)])));
            }

            Ok(Json(serde_json::json!({ "ok": true, "source": "bluesky", "uri": text })))
        }
        "mastodon" => {
            let acct = accounts.iter().find(|a| a.provider == "mastodon")
                .ok_or_else(|| AppError::NotFound("No Mastodon account linked".into()))?;
            let instance = acct.metadata["instance"].as_str().unwrap_or("mastodon.social");
            let client = oauth::mastodon::MastodonApiClient::new(&acct.access_token, instance);

            let status_id = req.post_id.trim_start_matches("mastodon:");
            let in_reply_to_id = req.parent_reply_id.as_deref().unwrap_or(status_id);

            let body = serde_json::json!({
                "status": req.content,
                "in_reply_to_id": in_reply_to_id,
                "visibility": "public",
            });

            let result = client.post_json("/api/v1/statuses", &body).await
                .map_err(|e| AppError::Internal(format!("Failed to post Mastodon reply: {}", e)))?;

            Ok(Json(serde_json::json!({ "ok": true, "source": "mastodon", "id": result["id"] })))
        }
        _ => Err(AppError::BadRequest(format!("Unsupported source: {}", req.source))),
    }
}

// ---------------------------------------------------------------------------
// Post reactions (like/upvote/downvote)
// ───────────────────────────────────────────────────────────────────────────

// Emoji → vote mapping
// Upvotes (positive sentiment)
const POSITIVE_REACTIONS: &[&str] = &["❤️", "\u{2764}", "♥", "👍", "🔥", "😄", "😂", "😮"];
// Downvotes (negative sentiment)
const NEGATIVE_REACTIONS: &[&str] = &["😢", "😡", "👎", "👎🏻", "👎🏼", "👎🏽", "👎🏾", "👎🏿"];

#[derive(Deserialize)]
struct ReactionReq {
    post_id: String,
    source: String,
    reaction: String,
    url: Option<String>,
    cid: Option<String>,
}

async fn post_reaction(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ReactionReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    tracing::info!("[REACTION] Endpoint hit: post_id={} source={} reaction={}", req.post_id, req.source, req.reaction);
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    tracing::info!("[REACTION] user_id={}", user_id);
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await.map_err(AppError::Database)?;
    tracing::info!("[REACTION] linked accounts: {:?}", accounts.iter().map(|a| &a.provider).collect::<Vec<_>>());

    let is_negative = NEGATIVE_REACTIONS.contains(&req.reaction.as_str());

    // --- Find the user's existing reaction on this post ---
    let existing = crate::db::reactions::ReactionRow::find(
        &state.db,
        &req.post_id,
        user_id,
    ).await.ok().flatten();

    if let Some(ref row) = existing {
        if row.emoji == req.reaction {
            // ─── Toggle OFF ───
            tracing::info!("[REACTION] Toggling OFF: {} on {}", row.emoji, req.source);
            perform_platform_unreact(req.source.as_str(), &state.db, &accounts, &req.post_id, is_negative, req.url.as_deref(), user_id).await;
            // Remove from DB
            if let Err(e) = crate::db::reactions::ReactionRow::delete(&state.db, &req.post_id, user_id).await {
                tracing::info!("[REACTION] Failed to delete reaction: {}", e);
            }
        } else {
            // ─── Swap ───
            tracing::info!("[REACTION] Swapping: {} → {} on {}", row.emoji, req.reaction, req.source);
            let result = perform_platform_react(req.source.as_str(), &state.db, &accounts, &req.post_id, is_negative, req.url.as_deref(), user_id, req.cid.as_deref()).await;
            // overwrite in DB
            if let Err(e) = crate::db::reactions::ReactionRow::upsert(
                &state.db, &req.post_id, user_id, &req.reaction
            ).await {
                tracing::info!("[REACTION] Failed to upsert reaction: {}", e);
            }
            if let Some(rkey) = result {
                let _ = crate::db::reactions::update_metadata(
                    &state.db, user_id, &req.post_id, "bluesky",
                    serde_json::json!({"bluesky_like_rkey": rkey})
                ).await;
            }
        }
    } else {
        // ─── Add NEW ───
        tracing::info!("[REACTION] Adding NEW: {} on {}", req.reaction, req.source);
        let result = perform_platform_react(req.source.as_str(), &state.db, &accounts, &req.post_id, is_negative, req.url.as_deref(), user_id, req.cid.as_deref()).await;
        if let Err(e) = crate::db::reactions::ReactionRow::upsert(
            &state.db, &req.post_id, user_id, &req.reaction
        ).await {
            tracing::info!("[REACTION] Failed to upsert reaction: {}", e);
        }
        if let Some(rkey) = result {
            let _ = crate::db::reactions::update_metadata(
                &state.db, user_id, &req.post_id, "bluesky",
                serde_json::json!({"bluesky_like_rkey": rkey})
            ).await;
        }
    }

    let post_ids = vec![req.post_id.clone()];
    let counts = crate::db::reactions::ReactionRow::counts_for_posts(&state.db, &post_ids).await
        .unwrap_or_default();
    let user_reactions = crate::db::reactions::ReactionRow::user_reactions_for_posts(&state.db, &post_ids, user_id).await
        .unwrap_or_default();

    let reaction_counts = counts.get(&req.post_id).cloned().unwrap_or_default();
    let user_reaction = user_reactions.get(&req.post_id).cloned();

    Ok(Json(serde_json::json!({
        "ok": true,
        "reaction": req.reaction,
        "reaction_counts": reaction_counts,
        "user_reaction": user_reaction
    })))
}

/// Fire a platform *like/favourite/upvote*.  Log errors, don’t fail.
async fn perform_platform_react(
    source: &str,
    _db: &crate::db::DbPool,
    accounts: &[crate::db::accounts::LinkedAccountRow],
    post_id: &str,
    is_negative: bool,
    status_url: Option<&str>,
    _user_id: Uuid,
    cid: Option<&str>,
) -> Option<String> {
    match source {
        "bluesky" | "bsky" => {
            if let Some(acct) = accounts.iter().find(|a| a.provider == "bluesky") {
                let pds = crate::oauth::bluesky::get_pds_url(&acct.metadata);
                let did = acct.metadata["did"].as_str().unwrap_or(&acct.external_id);
                let http = reqwest::Client::new();
                if !is_negative {
                    match oauth::bluesky::like_post(&http, &pds, &acct.access_token, did, post_id, cid.unwrap_or("")).await {
                        Ok(rkey) => {
                            tracing::info!("[REACTION] Bluesky like OK: {}", post_id);
                            return Some(rkey);
                        }
                        Err(e) => tracing::warn!("Bluesky like FAILED: {} — {}", post_id, e),
                    }
                }
            } else {
                tracing::warn!("No Bluesky account linked for user");
            }
        }
        "mastodon" | "pixelfed" => {
            if let Some(acct) = accounts.iter().find(|a| a.provider == "mastodon") {
                let instance = acct.metadata["instance"].as_str().unwrap_or("mastodon.social");
                let client = oauth::mastodon::MastodonApiClient::new(&acct.access_token, instance);
                let status_id = post_id.trim_start_matches("mastodon:");
                let result = if is_negative {
                    client.unfavourite(status_id).await
                } else {
                    client.favourite(status_id).await
                };
                match result {
                    Ok(_) => tracing::info!("Mastodon like OK: {status_id}  on  {instance}"),
                    Err(e) => {
                        tracing::warn!("Mastodon like FAILED  ({e}),  trying to resolve via URL");
                        if let Some(url) = status_url {
                            match client.resolve_status_id(url).await {
                                Ok(local_id) => {
                                    tracing::info!("Resolved local ID: {status_id} → {local_id}");
                                    let _ = if is_negative {
                                        client.unfavourite(&local_id).await
                                    } else {
                                        client.favourite(&local_id).await
                                    };
                                }
                                Err(e2) => tracing::warn!("Status resolve failed: {e2}"),
                            }
                        } else {
                            tracing::warn!("No URL provided for resolve");
                        }
                    }
                }
            } else {
                tracing::warn!("No Mastodon account linked for user");
            }
        }
        "lemmy" => {
            if let Some(acct) = accounts.iter().find(|a| a.provider == "lemmy") {
                let instance = acct.metadata["instance"].as_str().unwrap_or("lemmy.world");
                let jwt = acct.metadata["jwt"].as_str().unwrap_or(&acct.access_token);
                let http = reqwest::Client::new();
                if let Ok(numeric_id) = post_id.trim_start_matches("lemmy:").parse::<i64>() {
                    let score: i32 = if is_negative { -1 } else { 1 };
                    let _ = oauth::lemmy::vote_post(&http, instance, jwt, numeric_id, score).await;
                }
            } else {
                tracing::warn!("No Lemmy account linked for user");
            }
        }
        _ => tracing::warn!("Unknown source: {source}"),
    }
    None
}

/// Fire a platform *unlike/unfavourite/neutral*. Log errors, don’t fail.
async fn perform_platform_unreact(
    source: &str,
    db: &crate::db::DbPool,
    accounts: &[crate::db::accounts::LinkedAccountRow],
    post_id: &str,
    _is_negative: bool,
    _status_url: Option<&str>,
    user_id: Uuid,
) {
    match source {
        "bluesky" | "bsky" => {
            if let Some(acct) = accounts.iter().find(|a| a.provider == "bluesky") {
                let pds = crate::oauth::bluesky::get_pds_url(&acct.metadata);
                let did = acct.metadata["did"].as_str().unwrap_or(&acct.external_id);
                if let Ok(Some(reaction)) = crate::db::reactions::ReactionRow::find_by_user_post_platform(db, user_id, post_id, "bluesky").await
                    && let Some(rkey) = reaction.metadata["bluesky_like_rkey"].as_str() {
                        let http = reqwest::Client::new();
                        if let Err(e) = oauth::bluesky::delete_like(&http, &pds, &acct.access_token, did, rkey).await {
                            tracing::warn!("Bluesky unlike FAILED: {} — {}", post_id, e);
                        } else {
                            tracing::info!("[REACTION] Bluesky unlike OK: {}", post_id);
                        }
                    }
            } else {
                tracing::warn!("No Bluesky account linked for user");
            }
        }
        "mastodon" | "pixelfed" => {
            if let Some(acct) = accounts.iter().find(|a| a.provider == "mastodon") {
                let instance = acct.metadata["instance"].as_str().unwrap_or("mastodon.social");
                let client = oauth::mastodon::MastodonApiClient::new(&acct.access_token, instance);
                let status_id = post_id.trim_start_matches("mastodon:");
                if let Err(e) = client.unfavourite(status_id).await {
                    tracing::warn!("Mastodon unlike FAILED: {}  ", e);
                } else {
                    tracing::info!("Mastodon unlike OK: {status_id}");
                }
            }
        }
        "lemmy" => {
            if let Some(acct) = accounts.iter().find(|a| a.provider == "lemmy") {
                let instance = acct.metadata["instance"].as_str().unwrap_or("lemmy.world");
                let jwt = acct.metadata["jwt"].as_str().unwrap_or(&acct.access_token);
                let http = reqwest::Client::new();
                if let Ok(numeric_id) = post_id.trim_start_matches("lemmy:").parse::<i64>() {
                    let _ = oauth::lemmy::vote_post(&http, instance, jwt, numeric_id, 0).await;
                }
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Platform-aware follow
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct FeedFollowReq {
    handle: String,       // e.g., "@user@mastodon.social" or "user.bsky.social"
    source: String,       // e.g., "mastodon", "bluesky", "bytescape"
}

#[derive(Serialize)]
struct FeedFollowStatusReq {
    handle: String,
    source: String,
}

async fn feed_follow(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<FeedFollowReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let http = reqwest::Client::new();

    let handle = req.handle.trim_start_matches('@');
    let source = req.source.to_lowercase();

    if source.starts_with("mastodon") {
        let accounts = crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "mastodon")
            .await
            .map_err(AppError::Database)?;
        let account = accounts.first()
            .ok_or_else(|| AppError::NotFound("No Mastodon account linked".into()))?;
        let instance = account.metadata.get("instance")
            .and_then(|v| v.as_str())
            .unwrap_or("https://mastodon.social");
        let instance = if instance.starts_with("http") { instance.to_string() } else { format!("https://{}", instance) };

        let client = oauth::mastodon::MastodonApiClient::new(&account.access_token, &instance);

        // Resolve handle to account ID
        let search_result = client.search_accounts(handle, 1).await
            .map_err(|e| AppError::Internal(format!("Mastodon search failed: {}", e)))?;
        let target_id = search_result.as_array()
            .and_then(|arr| arr.first())
            .and_then(|a| a["id"].as_str())
            .ok_or_else(|| AppError::NotFound(format!("Could not find Mastodon user: {}", handle)))?;

        let (following, requested) = client.follow_account(target_id).await
            .map_err(|e| AppError::Internal(format!("Mastodon follow failed: {}", e)))?;

        let status = if requested { "pending" } else if following { "following" } else { "none" };
        Ok(Json(serde_json::json!({ "status": status })))
    } else if source.starts_with("bluesky") {
        let accounts = crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "bluesky")
            .await
            .map_err(AppError::Database)?;
        let account = accounts.first()
            .ok_or_else(|| AppError::NotFound("No Bluesky account linked".into()))?;

        let pds_url = crate::oauth::bluesky::get_pds_url(&account.metadata);
        let did = account.metadata["did"].as_str().unwrap_or(&account.external_id);

        // Resolve handle to DID
        let subject_did = oauth::bluesky::resolve_handle(&http, handle).await
            .map_err(|e| AppError::Internal(format!("Bluesky resolve failed: {}", e)))?;

        let rkey = oauth::bluesky::follow_user(&http, &pds_url, &account.access_token, did, &subject_did).await
            .map_err(|e| AppError::Internal(format!("Bluesky follow failed: {}", e)))?;

        tracing::info!("[FOLLOW] Bluesky follow created: rkey={}", rkey);
        // Bluesky follows are immediate (no approval step)
        Ok(Json(serde_json::json!({ "status": "following" })))
    } else if source.starts_with("lemmy") {
        let accounts = crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "lemmy")
            .await
            .map_err(AppError::Database)?;
        let account = accounts.first()
            .ok_or_else(|| AppError::NotFound("No Lemmy account linked".into()))?;
        let instance = account.metadata["instance"].as_str().unwrap_or("lemmy.world");
        let jwt = account.metadata["jwt"].as_str().unwrap_or(&account.access_token);

        // Resolve community name to ID
        let community_id = oauth::lemmy::resolve_community_id(&http, instance, jwt, handle).await
            .map_err(|e| AppError::Internal(format!("Lemmy resolve community failed: {}", e)))?;

        oauth::lemmy::follow_community(&http, instance, jwt, community_id, true).await
            .map_err(|e| AppError::Internal(format!("Lemmy follow failed: {}", e)))?;

        Ok(Json(serde_json::json!({ "status": "following" })))
    } else {
        // Local Bytescape follow
        let username = handle.split('@').next().unwrap_or(handle);
        let target: Option<db::users::UserRow> = db::users::UserRow::find_by_username(&state.db, username)
            .await?;
        let target = target.ok_or_else(|| AppError::NotFound(format!("User {} not found", handle)))?;
        let target_actor_url = format!("https://{}/@{}", state.config.domain, target.username);
        db::follows::FollowRow::create(&state.db, user_id, &target_actor_url, "native", None).await?;
        db::follows::FollowRow::set_accepted(&state.db, user_id, &target_actor_url).await?;
        Ok(Json(serde_json::json!({ "status": "following" })))
    }
}

#[derive(Deserialize)]
struct FeedUnfollowReq {
    handle: String,
    source: String,
}

async fn feed_unfollow(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<FeedUnfollowReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let http = reqwest::Client::new();

    let handle = req.handle.trim_start_matches('@');
    let source = req.source.to_lowercase();

    if source.starts_with("mastodon") {
        let accounts = crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "mastodon")
            .await
            .map_err(AppError::Database)?;
        let account = accounts.first()
            .ok_or_else(|| AppError::NotFound("No Mastodon account linked".into()))?;
        let instance = account.metadata.get("instance")
            .and_then(|v| v.as_str())
            .unwrap_or("https://mastodon.social");
        let instance = if instance.starts_with("http") { instance.to_string() } else { format!("https://{}", instance) };

        let client = oauth::mastodon::MastodonApiClient::new(&account.access_token, &instance);

        let search_result = client.search_accounts(handle, 1).await
            .map_err(|e| AppError::Internal(format!("Mastodon search failed: {}", e)))?;
        let target_id = search_result.as_array()
            .and_then(|arr| arr.first())
            .and_then(|a| a["id"].as_str())
            .ok_or_else(|| AppError::NotFound(format!("Could not find Mastodon user: {}", handle)))?;

        client.unfollow_account(target_id).await
            .map_err(|e| AppError::Internal(format!("Mastodon unfollow failed: {}", e)))?;

        Ok(Json(serde_json::json!({ "status": "none" })))
    } else if source.starts_with("bluesky") {
        let accounts = crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "bluesky")
            .await
            .map_err(AppError::Database)?;
        let account = accounts.first()
            .ok_or_else(|| AppError::NotFound("No Bluesky account linked".into()))?;

        let pds_url = crate::oauth::bluesky::get_pds_url(&account.metadata);
        let did = account.metadata["did"].as_str().unwrap_or(&account.external_id);

        // Resolve handle to DID
        let subject_did = oauth::bluesky::resolve_handle(&http, handle).await
            .map_err(|e| AppError::Internal(format!("Bluesky resolve failed: {}", e)))?;

        // Find the follow record rkey by querying our follows list
        let followed_dids = oauth::bluesky::get_viewer_follows(&http, &account.access_token, &pds_url).await
            .map_err(|e| AppError::Internal(format!("Bluesky getFollows failed: {}", e)))?;

        if !followed_dids.contains(&subject_did) {
            return Ok(Json(serde_json::json!({ "status": "none" })));
        }

        // Find the follow record rkey by listing our follow records
        let list_url = format!("{}/xrpc/com.atproto.repo.listRecords?repo={}&collection=app.bsky.graph.follow&limit=100", pds_url, urlencoding::encode(did));
        let list_resp = http.get(&list_url)
            .header("Authorization", format!("Bearer {}", account.access_token))
            .send().await
            .map_err(|e| AppError::Internal(format!("Bluesky listRecords failed: {}", e)))?;
        let list_json: serde_json::Value = list_resp.json().await
            .map_err(|e| AppError::Internal(format!("Bluesky listRecords parse failed: {}", e)))?;

        let follow_rkey = list_json["records"].as_array()
            .and_then(|records| {
                records.iter().find_map(|r| {
                    let record_subject = r["value"]["subject"].as_str()?;
                    if record_subject == subject_did {
                        r["uri"].as_str().and_then(|uri| uri.rsplit('/').next()).map(|s| s.to_string())
                    } else {
                        None
                    }
                })
            })
            .ok_or_else(|| AppError::NotFound("Follow record not found".into()))?;

        oauth::bluesky::unfollow_user(&http, &pds_url, &account.access_token, did, &follow_rkey).await
            .map_err(|e| AppError::Internal(format!("Bluesky unfollow failed: {}", e)))?;

        Ok(Json(serde_json::json!({ "status": "none" })))
    } else if source.starts_with("lemmy") {
        let accounts = crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "lemmy")
            .await
            .map_err(AppError::Database)?;
        let account = accounts.first()
            .ok_or_else(|| AppError::NotFound("No Lemmy account linked".into()))?;
        let instance = account.metadata["instance"].as_str().unwrap_or("lemmy.world");
        let jwt = account.metadata["jwt"].as_str().unwrap_or(&account.access_token);

        let community_id = oauth::lemmy::resolve_community_id(&http, instance, jwt, handle).await
            .map_err(|e| AppError::Internal(format!("Lemmy resolve community failed: {}", e)))?;

        oauth::lemmy::follow_community(&http, instance, jwt, community_id, false).await
            .map_err(|e| AppError::Internal(format!("Lemmy unfollow failed: {}", e)))?;

        Ok(Json(serde_json::json!({ "status": "none" })))
    } else {
        // Local Bytescape unfollow
        let username = handle.split('@').next().unwrap_or(handle);
        let target: Option<db::users::UserRow> = db::users::UserRow::find_by_username(&state.db, username)
            .await?;
        let target = target.ok_or_else(|| AppError::NotFound(format!("User {} not found", handle)))?;
        let target_actor_url = format!("https://{}/@{}", state.config.domain, target.username);
        db::follows::FollowRow::delete_by_actor(&state.db, user_id, &target_actor_url).await?;
        Ok(Json(serde_json::json!({ "status": "none" })))
    }
}

async fn feed_follow_status(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(req): Query<FeedFollowStatusReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let handle = req.handle.trim_start_matches('@');
    let source = req.source.to_lowercase();

    // Check local follows table first
    let actor_url = if source.starts_with("mastodon") {
        let instance = handle.split('@').nth(1).unwrap_or("mastodon.social");
        let username = handle.split('@').next().unwrap_or(handle);
        format!("https://{}/@{}", instance, username)
    } else if source.starts_with("bluesky") {
        format!("https://bsky.app/profile/{}", handle)
    } else {
        format!("https://{}/@{}", state.config.domain, handle.split('@').next().unwrap_or(handle))
    };

    let existing: Option<db::follows::FollowRow> = db::follows::FollowRow::find_by_follower_and_actor(&state.db, user_id, &actor_url).await?;
    let following = existing.is_some();

    Ok(Json(serde_json::json!({ "following": following })))
}

// ---------------------------------------------------------------------------
// Follow status enrichment for feed posts
// ---------------------------------------------------------------------------

/// Enrich posts with is_following / follow_pending status for each author.
/// Queries external platform APIs in real-time to get current follow state.
async fn enrich_with_follow_status(
    http: &reqwest::Client,
    db: &crate::db::DbPool,
    posts: &mut [FeedPost],
    user_id: Uuid,
) {
    if posts.is_empty() { return; }

    let accounts = match crate::db::accounts::LinkedAccountRow::find_by_user(db, user_id).await {
        Ok(a) => a,
        Err(_) => return,
    };

    // Collect posts by source platform
    let mut mastodon_posts: Vec<(usize, String)> = Vec::new(); // (index, account_id)
    let mut bluesky_posts: Vec<(usize, String)> = Vec::new(); // (index, author_handle)
    let mut lemmy_posts: Vec<(usize, String, String)> = Vec::new(); // (index, instance, community_name)
    let mut bytescape_posts: Vec<(usize, String)> = Vec::new(); // (index, author_handle)

    for (i, post) in posts.iter().enumerate() {
        if post.source == "mastodon" {
            if let Some(ref acct_id) = post.author_external_id {
                mastodon_posts.push((i, acct_id.clone()));
            }
        } else if post.source == "bluesky" {
            bluesky_posts.push((i, post.author.handle.clone()));
        } else if post.source.starts_with("lemmy|") {
            // Extract community name from thread_id: "lemmy|{post_id}|{community_name}|{community_actor_id}"
            let community_name = post.thread_id.as_deref()
                .and_then(|tid| tid.split('|').nth(2))
                .unwrap_or("")
                .to_string();
            let instance = post.source.strip_prefix("lemmy|").unwrap_or("lemmy.world").to_string();
            lemmy_posts.push((i, instance, community_name));
        } else if post.source == "bytescape" {
            bytescape_posts.push((i, post.author.handle.clone()));
        }
    }

    // --- Mastodon: batch relationship query ---
    if let Some(mastodon_acct) = accounts.iter().find(|a| a.provider == "mastodon") {
        let instance = mastodon_acct.metadata["instance"].as_str().unwrap_or("https://mastodon.social");
        let instance = if instance.starts_with("http") { instance.to_string() } else { format!("https://{}", instance) };

        // Batch: collect unique account IDs and query relationships
        let account_ids: Vec<String> = mastodon_posts.iter().map(|(_, id)| id.clone()).collect();
        if !account_ids.is_empty() {
            let id_str = account_ids.join(",");
            let rel_url = format!("{}/api/v1/accounts/relationships?id={}", instance, id_str);
            if let Ok(rel_resp) = http.get(&rel_url)
                .header("Authorization", format!("Bearer {}", mastodon_acct.access_token))
                .send().await
                && let Ok(rel_json) = rel_resp.json::<serde_json::Value>().await
                && let Some(relations) = rel_json.as_array() {
                    for (idx, account_id) in &mastodon_posts {
                        if let Some(rel) = relations.iter().find(|r| r["id"].as_str() == Some(account_id.as_str())) {
                            let following = rel["following"].as_bool().unwrap_or(false);
                            let requested = rel["requested"].as_bool().unwrap_or(false);
                            posts[*idx].is_following = Some(following || requested);
                            posts[*idx].follow_pending = Some(requested && !following);
                        }
                    }
                }
        }
    }

    // --- Bluesky: get viewer's follows list and match ---
    if let Some(bluesky_acct) = accounts.iter().find(|a| a.provider == "bluesky") {
        let pds_url = crate::oauth::bluesky::get_pds_url(&bluesky_acct.metadata);

        if let Ok(followed_dids) = oauth::bluesky::get_viewer_follows(http, &bluesky_acct.access_token, &pds_url).await {
            // For each Bluesky post, resolve the author's DID and check
            for (idx, handle) in &bluesky_posts {
                let raw_handle = handle.trim_start_matches('@');
                // Try to resolve DID from handle
                if let Ok(author_did) = oauth::bluesky::resolve_handle(http, raw_handle).await {
                    posts[*idx].is_following = Some(followed_dids.contains(&author_did));
                    posts[*idx].follow_pending = Some(false); // Bluesky has no pending state
                }
            }
        }
    }

    // --- Lemmy: check community following via site response ---
    for (idx, instance, community_name) in &lemmy_posts {
        if let Some(lemmy_acct) = accounts.iter().find(|a| a.provider == "lemmy") {
            let acct_instance = lemmy_acct.metadata["instance"].as_str().unwrap_or("lemmy.world");
            let jwt = lemmy_acct.metadata["jwt"].as_str().unwrap_or(&lemmy_acct.access_token);
            if acct_instance == instance.as_str()
                && let Ok(community_id) = oauth::lemmy::resolve_community_id(http, instance, jwt, community_name).await
                && let Ok(followed) = oauth::lemmy::check_community_followed(http, instance, jwt, community_id).await {
                    posts[*idx].is_following = Some(followed);
                    posts[*idx].follow_pending = Some(false);
                }
        }
    }

    // --- Bytescape local: check follows table ---
    for (idx, handle) in &bytescape_posts {
        let username = handle.trim_start_matches('@').split('@').next().unwrap_or(handle);
        let actor_url = format!("https://{}/@{}", crate::activitypub::actor::ap_domain(), username);
        if let Ok(Some(_)) = crate::db::follows::FollowRow::find_by_follower_and_actor(db, user_id, &actor_url).await {
            posts[*idx].is_following = Some(true);
            posts[*idx].follow_pending = Some(false);
        }
    }
}

/// GET /api/feed/follows — list the user's native follows
async fn list_follows(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let rows = sqlx::query_as::<_, (uuid::Uuid, String, Option<String>, String, Option<String>)>(
        "SELECT id, followed_actor, label, status, source_platform FROM follows WHERE follower_id = $1 ORDER BY created_at DESC"
    )
    .bind(user_id)
    .fetch_all(&state.db)
    .await
    .map_err(AppError::Database)?;

    // Collect Bluesky handles to batch-resolve avatars
    let mut bsky_handles: Vec<String> = Vec::new();
    for (_, actor, _, _, platform) in &rows {
        let plat = platform.as_deref().unwrap_or("");
        if plat == "bluesky" || actor.contains("bsky.app/profile/") {
            if let Some(handle) = actor.split("/profile/").last() {
                bsky_handles.push(handle.to_string());
            }
        }
    }

    // Batch-resolve avatars from Bluesky public API (max 25 per request)
    let mut avatar_map: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for chunk in bsky_handles.chunks(25) {
        let url = format!(
            "https://public.api.bsky.app/xrpc/app.bsky.actor.getProfiles?{}",
            chunk.iter().map(|h| format!("actors={}", h)).collect::<Vec<_>>().join("&")
        );
        if let Ok(resp) = reqwest::get(&url).await {
            if let Ok(profiles) = resp.json::<serde_json::Value>().await {
                if let Some(arr) = profiles["profiles"].as_array() {
                    for profile in arr {
                        let handle = profile["handle"].as_str().unwrap_or("");
                        let avatar = profile["avatar"].as_str().unwrap_or("");
                        if !handle.is_empty() && !avatar.is_empty() {
                            avatar_map.insert(handle.to_string(), avatar.to_string());
                        }
                    }
                }
            }
        }
    }

    let follows: Vec<serde_json::Value> = rows.into_iter().map(|(id, actor, label, status, platform)| {
        let plat = platform.as_deref().unwrap_or("");
        // Extract avatar for Bluesky follows
        let avatar = if plat == "bluesky" || actor.contains("bsky.app/profile/") {
            actor.split("/profile/").last()
                .and_then(|handle| avatar_map.get(handle).cloned())
        } else {
            None
        };
        let mut val = serde_json::json!({
            "id": id.to_string(),
            "actor": actor,
            "label": label.unwrap_or_else(|| actor.split('/').last().unwrap_or(&actor).to_string()),
            "status": status,
            "platform": plat,
        });
        if let Some(av) = avatar {
            val["avatar"] = serde_json::json!(av);
        }
        val
    }).collect();

    Ok(Json(serde_json::json!({ "follows": follows })))
}

/// GET /api/feed/search-communities?q=query — search Lemmy communities
async fn search_communities(
    State(_state): State<AppState>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, AppError> {
    let q = params.get("q").map(|s| s.as_str()).unwrap_or("");
    if q.len() < 2 { return Ok(Json(serde_json::json!({ "communities": [] }))); }

    let http = reqwest::Client::new();
    // Search Lemmy.world communities
    let url = format!("https://lemmy.world/api/v3/search?q={}&&type_=Communities&sort=TopAll&limit=10", urlencoding::encode(q));
    let resp = http.get(&url).send().await.map_err(|e| AppError::Internal(format!("Lemmy search error: {e}")))?;
    let data: serde_json::Value = resp.json().await.map_err(|e| AppError::Internal(format!("JSON error: {e}")))?;

    let communities = data["communities"].as_array().cloned().unwrap_or_default();
    // Group by community name — multiple instances can host the same community name
    let mut grouped: std::collections::HashMap<String, Vec<serde_json::Value>> = std::collections::HashMap::new();
    for c in &communities {
        let community = &c["community"];
        let name = community["name"].as_str().unwrap_or("").to_string();
        grouped.entry(name.clone()).or_default().push(serde_json::json!({
            "label": name,
            "source_id": community["actor_id"].as_str().unwrap_or(""),
            "description": community["title"].as_str().unwrap_or(""),
            "instance": url::Url::parse(community["actor_id"].as_str().unwrap_or(""))
                .ok()
                .and_then(|u| u.host_str().map(|h| h.to_string()))
                .unwrap_or_default(),
        }));
    }
    // If multiple instances have the same name, merge them into one result with all instances listed
    let results: Vec<serde_json::Value> = grouped.into_iter().map(|(name, entries)| {
        if entries.len() == 1 {
            entries.into_iter().next().unwrap()
        } else {
            let instances: Vec<String> = entries.iter().filter_map(|e| e["instance"].as_str().map(|s| s.to_string())).collect();
            serde_json::json!({
                "label": name,
                "source_id": entries[0]["source_id"].as_str().unwrap_or(""),
                "description": format!("Available on: {}", instances.join(", ")),
            })
        }
    }).collect();

    Ok(Json(serde_json::json!({ "communities": results })))
}

/// Fetch posts from a Lemmy community
async fn lemmy_community_feed(community_actor_id: &str, limit: i64) -> Vec<FeedPost> {
    let http = reqwest::Client::new();
    let base_url = url::Url::parse(community_actor_id).ok();
    let (base, community_name) = match base_url {
        Some(u) => {
            let scheme = u.scheme();
            let host = u.host_str().unwrap_or("lemmy.world");
            let path = u.path().trim_start_matches("/c/");
            (format!("{}://{}", scheme, host), path.to_string())
        }
        None => return vec![],
    };

    let url = format!("{}/api/v3/post/list?community_name={}&sort=New&limit={}", base, urlencoding::encode(&community_name), limit);
    let resp = match http.get(&url).send().await {
        Ok(r) => r,
        Err(_) => return vec![],
    };
    let data: serde_json::Value = match resp.json().await {
        Ok(d) => d,
        Err(_) => return vec![],
    };

    let posts = data["posts"].as_array().cloned().unwrap_or_default();
    posts.into_iter().filter_map(|p| {
        let post = &p["post"];
        let name = post["name"].as_str().unwrap_or("").to_string();
        let body = post["body"].as_str().unwrap_or("").to_string();
        let content = if body.is_empty() { format!("{}\n", name) } else { format!("{}\n\n{}", name, body) };
        if content.trim().is_empty() { return None; }

        let creator = &p["creator"];
        let handle = creator["name"].as_str().unwrap_or("unknown").to_string();
        let display = creator["display_name"].as_str().or(creator["title"].as_str()).unwrap_or(&handle).to_string();
        let avatar = creator["avatar"].as_str().map(|s| s.to_string());

        let url = post["ap_id"].as_str().unwrap_or("").to_string();
        let created = post["published"].as_str()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.with_timezone(&chrono::Utc))
            .unwrap_or_else(chrono::Utc::now);

        let mut media = vec![];
        if let Some(img_url) = post["url"].as_str() {
            let lower = img_url.to_lowercase();
            if lower.ends_with(".jpg") || lower.ends_with(".png") || lower.ends_with(".gif") || lower.ends_with(".webp") || lower.ends_with(".jpeg") {
                media.push(MediaAttachment {
                    url: img_url.to_string(),
                    thumbnail_url: Some(img_url.to_string()),
                    mime_type: Some("image/jpeg".to_string()),
                    width: None,
                    height: None,
                    alt_text: Some(name.clone()),
                });
            }
        }

        let community = &p["community"];
        let community_title = community["title"].as_str().unwrap_or(&community_name).to_string();
        let upvotes = p["counts"]["upvotes"].as_i64().unwrap_or(0) as u32;
        let comments = p["counts"]["comments"].as_i64().unwrap_or(0) as u32;

        Some(FeedPost {
            id: url.clone(),
            source: "lemmy".to_string(),
            author: AuthorInfo {
                handle: format!("@{}", handle),
                display_name: Some(display),
                avatar,
            },
            content,
            content_type: "long".to_string(),
            media,
            embeds: vec![EmbedInfo {
                kind: "link".to_string(),
                url: post["url"].as_str().unwrap_or("").to_string(),
                title: Some(community_title.clone()),
                description: None,
                thumbnail: None,
            }],
            likes_count: upvotes,
            shares_count: 0,
            replies_count: comments,
            created_at: created.to_rfc3339(),
            url: Some(url),
            thread_id: None,
            start_time: None,
            end_time: None,
            location: None,
            display_name: None,
            action_text: None,
            group_name: Some(community_title),
            reaction_counts: None,
            user_reaction: None,
            cid: None,
            author_url: None,
            reposted_by: None,
            boosted_by: None,
            quoted_post_uri: None,
            is_reshare: None,
            original_post: None,
            is_own: None,
            is_following: None,
            follow_pending: None,
            cross_posts: vec![],
            author_external_id: None,
        })
    }).collect()
}

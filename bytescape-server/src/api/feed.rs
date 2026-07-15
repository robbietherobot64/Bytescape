//! API — Feed routes.
//!
//! GET /api/feed                 — Aggregated feed from all linked sources
//! GET /api/feed/bluesky         — Bluesky home timeline
//! GET /api/feed/mastodon        — Mastodon home timeline
//! GET /api/feed/hashtag?tag=X   — Search hashtag across platforms
//! GET /api/feed/search?q=X      — Search across platforms
//! GET /api/discover             — Trending/discover content

use axum::{
    extract::{Query, State},
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::api::interest_sources;
use crate::{auth, db, error::AppError, oauth, AppState};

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
        .route("/api/discover", get(discover_feed))
        .route("/api/feed/comments", get(post_comments).post(create_reply))
        .route("/api/feed/reaction", post(post_reaction))
        .route("/api/feed/follow", post(feed_follow))
        .route("/api/feed/unfollow", post(feed_unfollow))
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
        start_time: None,
        end_time: None,
        location: None,
        reaction_counts: None,
        user_reaction: None,
        cid: Some(cid.to_string()),
        author_url: Some(author_url),
        reposted_by,
        boosted_by: None,
        quoted_post_uri,
        is_reshare: Some(false),
        original_post: None,
        display_name: None,
        action_text: None,
        group_name: None,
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
        start_time: None,
        end_time: None,
        location: None,
        reaction_counts: None,
        user_reaction: None,
        cid: None,
        author_url,
        reposted_by: None,
        boosted_by,
        quoted_post_uri,
        is_reshare: Some(false),
        original_post: None,
        display_name: None,
        action_text: None,
        group_name: None,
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
        start_time: None,
        end_time: None,
        location: None,
        reaction_counts: None,
        user_reaction: None,
        cid: None,
        author_url: None,
        reposted_by: None,
        boosted_by: None,
        quoted_post_uri: None,
        is_reshare: Some(false),
        original_post: None,
        display_name: None,
        action_text: None,
        group_name: None,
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
    let mut result = String::new();
    let mut in_tag = false;
    for c in html.chars() {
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
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("</p><p>", "\n\n")
        .replace("<p>", "")
        .replace("</p>", "")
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
                // Valid AT URI — fetch via getFeed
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
                // Text label — search for actors matching this label, then fetch their posts
                let search_term = &feed.source_id;
                if let Ok(result) = oauth::bluesky::BlueskyPublicApi::search_actors(search_term, 5).await {
                    if let Some(actors) = result["actors"].as_array() {
                        for actor in actors {
                            if let Some(did) = actor["did"].as_str() {
                                if let Ok(feed_result) = oauth::bluesky::BlueskyPublicApi::get_author_feed(did, 5).await {
                                    if let Some(feed_items) = feed_result["feed"].as_array() {
                                        for item in feed_items {
                                            if let Some(post) = normalize_bluesky_post(item) {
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
        }
    }

    // Fetch interest-based content
    if let Ok(Some(user)) = crate::db::users::UserRow::find_by_id(&state.db, user_id).await {
        let interest_ids: Vec<String> = user.interests.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        if !interest_ids.is_empty() {
            let sources = interest_sources::get_all_sources_for_interests(&interest_ids);
            for (_interest_id, source) in &sources {
                if let Some(ref search_term) = source.bluesky_search {
                    // searchPosts is 403'd on public API — use searchActors + getAuthorFeed instead
                    if let Ok(result) = oauth::bluesky::BlueskyPublicApi::search_actors(search_term, 3).await {
                        if let Some(actors) = result["actors"].as_array() {
                            for actor in actors {
                                if let Some(did) = actor["did"].as_str() {
                                    if let Ok(feed_result) = oauth::bluesky::BlueskyPublicApi::get_author_feed(did, 5).await {
                                        if let Some(feed_items) = feed_result["feed"].as_array() {
                                            for item in feed_items {
                                                if let Some(post) = normalize_bluesky_post(item) {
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
                start_time: None,
                end_time: None,
                location: None,
                reaction_counts: None,
                user_reaction: None,
                cid: None,
                author_url: None,
                reposted_by: None,
                boosted_by: None,
                quoted_post_uri: None,
        is_reshare: Some(false),
        original_post: None,
        display_name: None,
        action_text: None,
        group_name: None,
        is_own: None,
        is_following: None,
        follow_pending: None,
        cross_posts: vec![],
        author_external_id: None,
    })
}

    }

    // Always include discover content (Bluesky firehose, Mastodon public)
    if let Ok(discover) = discover_feed_inner(&http).await {
        all_posts.extend(discover.0.items);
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
    }))
}

#[derive(Deserialize)]
struct SearchQuery {
    q: String,
}

/// GET /api/feed/search?q=X — Search across platforms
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
    }))
}

/// GET /api/discover — Trending/discover content
async fn discover_feed(
    State(_state): State<AppState>,
) -> Result<Json<FeedResponse>, AppError> {
    let http = reqwest::Client::new();
    discover_feed_inner(&http).await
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

    all_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    all_posts.truncate(100);

    if let Ok(user_id) = extract_user_id(&headers, &state.config.jwt_secret) {
        enrich_with_reactions(&state.db, &mut all_posts, user_id).await;
    }

    Ok(Json(FeedResponse {
        cursor: None,
        has_more: all_posts.len() >= 100,
        items: all_posts,
    }))
}

#[derive(Deserialize)]
struct CombinedQuery {
    ids: Option<String>,
}

/// GET /api/feed/combined?ids=cats,dogs — Merges interest-based public content + linked-account timeline
async fn combined_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<CombinedQuery>,
) -> Result<Json<FeedResponse>, AppError> {
    let interest_ids: Vec<String> = query
        .ids
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let sources = if !interest_ids.is_empty() {
        interest_sources::get_all_sources_for_interests(&interest_ids)
    } else {
        Vec::new()
    };

    let http = reqwest::Client::new();
    let mut all_posts: Vec<FeedPost> = Vec::new();
    let mut seen_ids: std::collections::HashSet<String> = std::collections::HashSet::new();

    // 1. Linked-account timelines first (so follows are never squeezed out)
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
                        start_time: None,
                        end_time: None,
                        location: None,
                        reaction_counts: None,
                        user_reaction: None,
                        cid: None,
                        author_url: None,
                        reposted_by: None,
                        boosted_by: None,
                        quoted_post_uri: None,
        is_reshare: Some(false),
        original_post: None,
        display_name: None,
        action_text: None,
        group_name: None,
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
    for (_interest_id, source) in &sources {
        if let Some(search_term) = &source.bluesky_search {
            // searchPosts is 403'd on public API — use searchActors + getAuthorFeed
            if let Ok(result) = oauth::bluesky::BlueskyPublicApi::search_actors(search_term, 3).await {
                if let Some(actors) = result["actors"].as_array() {
                    for actor in actors {
                        if let Some(did) = actor["did"].as_str() {
                            if let Ok(feed_result) = oauth::bluesky::BlueskyPublicApi::get_author_feed(did, 5).await {
                                if let Some(feed_items) = feed_result["feed"].as_array() {
                                    for item in feed_items {
                                        if let Some(post) = normalize_bluesky_post(item)
                                            && seen_ids.insert(post.id.clone()) {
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

        for hashtag in &source.mastodon_hashtags {
            let tag = hashtag.trim_start_matches('#');
            let url = format!("https://mastodon.social/api/v1/timelines/tag/{}?limit=20", tag);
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

        if let Some(feed_uri) = &source.bluesky_feed
            && let Ok(result) = oauth::bluesky::BlueskyPublicApi::get_feed(feed_uri, 20).await
                && let Some(feed_items) = result["feed"].as_array() {
                    for item in feed_items {
                        if let Some(post) = normalize_bluesky_post(item)
                            && seen_ids.insert(post.id.clone()) {
                                all_posts.push(post);
                            }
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
    }))
}

async fn discover_feed_inner(http: &reqwest::Client) -> Result<Json<FeedResponse>, AppError> {
    let mut all_posts: Vec<FeedPost> = Vec::new();

    // Bluesky discover feed (what's hot)
    if let Ok(result) = oauth::bluesky::BlueskyPublicApi::get_discover_feed(30).await
        && let Some(feed) = result["feed"].as_array() {
            for item in feed {
                if let Some(post) = normalize_bluesky_post(item) {
                    all_posts.push(post);
                }
            }
        }

    // Mastodon public timeline (from mastodon.social)
    let mastodon_url = "https://mastodon.social/api/v1/timelines/public?limit=20&local=false";
    if let Ok(resp) = http.get(mastodon_url).header("Accept", "application/json").send().await
        && let Ok(statuses) = resp.json::<serde_json::Value>().await
            && let Some(arr) = statuses.as_array() {
                for item in arr {
                    if let Some(post) = normalize_mastodon_post(item) {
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
    }))
}

// ---------------------------------------------------------------------------
// Fetch helpers
// ---------------------------------------------------------------------------

async fn fetch_bluesky_timeline(
    http: &reqwest::Client,
    acct: &crate::db::accounts::LinkedAccountRow,
) -> Result<Vec<FeedPost>, String> {
    let instance = acct.metadata["instance"].as_str().unwrap_or("https://bsky.social");

    if let Some(dpop_hex) = &acct.dpop_private_key
        && !dpop_hex.is_empty() {
            let dpop_bytes = hex::decode(dpop_hex).map_err(|e| format!("Invalid DPoP key: {}", e))?;
            let client = oauth::bluesky::BlueskyApiClient::new(
                &acct.access_token,
                &dpop_bytes,
                instance,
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
            let pds = acct.metadata["instance"].as_str().unwrap_or("https://bsky.social");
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
                let pds = acct.metadata["instance"].as_str().unwrap_or("https://bsky.social");
                let did = acct.metadata["did"].as_str().unwrap_or(&acct.external_id);
                let http = reqwest::Client::new();
                if !is_negative {
                    match oauth::bluesky::like_post(&http, pds, &acct.access_token, did, post_id, cid.unwrap_or("")).await {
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
                let pds = acct.metadata["instance"].as_str().unwrap_or("https://bsky.social");
                let did = acct.metadata["did"].as_str().unwrap_or(&acct.external_id);
                if let Ok(Some(reaction)) = crate::db::reactions::ReactionRow::find_by_user_post_platform(db, user_id, post_id, "bluesky").await
                    && let Some(rkey) = reaction.metadata["bluesky_like_rkey"].as_str() {
                        let http = reqwest::Client::new();
                        if let Err(e) = oauth::bluesky::delete_like(&http, pds, &acct.access_token, did, rkey).await {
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

        let instance = account.metadata.get("instance")
            .and_then(|v| v.as_str())
            .unwrap_or("https://bsky.social");
        let pds_url = if instance.starts_with("http") { instance.to_string() } else { format!("https://{}", instance) };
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

        let instance = account.metadata.get("instance")
            .and_then(|v| v.as_str())
            .unwrap_or("https://bsky.social");
        let pds_url = if instance.starts_with("http") { instance.to_string() } else { format!("https://{}", instance) };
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
        let instance = bluesky_acct.metadata.get("instance")
            .and_then(|v| v.as_str())
            .unwrap_or("https://bsky.social");
        let pds_url = if instance.starts_with("http") { instance.to_string() } else { format!("https://{}", instance) };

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

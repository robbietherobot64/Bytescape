//! API — Feed routes.
//!
//! GET /api/feed                 — Aggregated feed from all linked sources
//! GET /api/feed/bluesky         — Bluesky home timeline
//! GET /api/feed/mastodon        — Mastodon home timeline
//! GET /api/feed/hashtag?tag=X   — Search hashtag across platforms
//! GET /api/feed/search?q=X      — Search across platforms
//! GET /api/feed/combined        — Combined feed (clean rewrite)
//! GET /api/feed/sources         — Sources-based feed
//! GET /api/feed/interests       — Interest-based feed
//! GET /api/discover             — Trending/discover content
//! GET /api/feed/comments        — Post comments
//! POST /api/feed/comments       — Create reply
//! POST /api/feed/reaction       — Post reaction
//! POST /api/feed/follow         — Follow user
//! POST /api/feed/unfollow       — Unfollow user
//! GET /api/feed/follows         — List follows
//! GET /api/feed/search-communities — Search communities

pub mod filter;
pub mod normalize;
pub mod paginate;
pub mod sort;
pub mod sources;

use std::collections::HashSet;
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

use filter::{deduplicate, filter_by_interests, FeedFilters};
use normalize::{normalize_bluesky_api_post, normalize_mastodon_api_post, strip_html};
use paginate::Cursor;
use sort::SortMode;

// ---------------------------------------------------------------------------
// Unified post format
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedPost {
    pub id: String,
    pub source: String, // 'bluesky', 'mastodon', 'bytescape'
    pub author: AuthorInfo,
    pub content: String,
    pub content_type: String, // 'short', 'long', 'image', 'video', 'link'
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
    pub kind: String, // 'youtube', 'soundcloud', 'bandcamp', 'link', 'image', 'video'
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

// ---------------------------------------------------------------------------
// Re-export public normalizers for use by other modules (profile.rs, rss.rs)
// ---------------------------------------------------------------------------
pub use normalize::{
    normalize_bluesky_api_post as normalize_bluesky_post,
    normalize_mastodon_api_post as normalize_mastodon_post,
};

// ---------------------------------------------------------------------------
// CombinedQuery
// ---------------------------------------------------------------------------
#[derive(Deserialize)]
pub struct CombinedQuery {
    pub ids: Option<String>,
    pub cursor: Option<String>,
    pub phase: Option<String>,
    pub since: Option<String>,
    pub sort: Option<String>,
    pub author: Option<String>,
    pub source_categories: Option<String>,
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
        .route(
            "/api/feed/comments",
            get(post_comments).post(create_reply),
        )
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
    let auth_val = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Missing or invalid Authorization header".into()))?;

    let claims = auth::validate_token(auth_val, secret)?;
    Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("Invalid user ID in token".into()))
}

// ---------------------------------------------------------------------------
// Muted accounts helper
// ---------------------------------------------------------------------------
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

// ---------------------------------------------------------------------------
// Reaction enrichment helper
// ---------------------------------------------------------------------------
async fn enrich_with_reactions(
    db: &crate::db::DbPool,
    posts: &mut [FeedPost],
    user_id: Uuid,
) {
    if posts.is_empty() {
        return;
    }
    let post_ids: Vec<String> = posts.iter().map(|p| p.id.clone()).collect();

    let counts = match crate::db::reactions::ReactionRow::counts_for_posts(db, &post_ids).await {
        Ok(c) => c,
        Err(_) => return,
    };

    let user_reactions: std::collections::HashMap<String, String> =
        crate::db::reactions::ReactionRow::user_reactions_for_posts(db, &post_ids, user_id)
            .await
            .unwrap_or_default();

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
// Follow status enrichment
// ---------------------------------------------------------------------------
async fn enrich_with_follow_status(
    http: &reqwest::Client,
    db: &crate::db::DbPool,
    posts: &mut [FeedPost],
    user_id: Uuid,
    domain: &str,
) {
    if posts.is_empty() {
        return;
    }

    let accounts = match crate::db::accounts::LinkedAccountRow::find_by_user(db, user_id).await {
        Ok(a) => a,
        Err(_) => return,
    };

    let mut mastodon_posts: Vec<(usize, String)> = Vec::new();
    let mut bluesky_posts: Vec<(usize, String)> = Vec::new();
    let mut bytescape_posts: Vec<(usize, String)> = Vec::new();

    for (i, post) in posts.iter().enumerate() {
        if post.source == "mastodon" {
            if let Some(ref acct_id) = post.author_external_id {
                mastodon_posts.push((i, acct_id.clone()));
            }
        } else if post.source == "bluesky" {
            bluesky_posts.push((i, post.author.handle.clone()));
        } else if post.source == "bytescape" {
            bytescape_posts.push((i, post.author.handle.clone()));
        }
    }

    // --- Mastodon: batch relationship query ---
    if let Some(mastodon_acct) = accounts.iter().find(|a| a.provider == "mastodon") {
        let instance = mastodon_acct.metadata["instance"]
            .as_str()
            .unwrap_or("https://mastodon.social");
        let instance = if instance.starts_with("http") {
            instance.to_string()
        } else {
            format!("https://{}", instance)
        };

        let account_ids: Vec<String> = mastodon_posts.iter().map(|(_, id)| id.clone()).collect();
        if !account_ids.is_empty() {
            let id_str = account_ids.join(",");
            let rel_url = format!(
                "{}/api/v1/accounts/relationships?id={}",
                instance, id_str
            );
            if let Ok(rel_resp) = http
                .get(&rel_url)
                .header(
                    "Authorization",
                    format!("Bearer {}", mastodon_acct.access_token),
                )
                .send()
                .await
            {
                if let Ok(rel_json) = rel_resp.json::<serde_json::Value>().await {
                    if let Some(relations) = rel_json.as_array() {
                        for (idx, account_id) in &mastodon_posts {
                            if let Some(rel) = relations
                                .iter()
                                .find(|r| r["id"].as_str() == Some(account_id.as_str()))
                            {
                                let following = rel["following"].as_bool().unwrap_or(false);
                                let requested = rel["requested"].as_bool().unwrap_or(false);
                                posts[*idx].is_following = Some(following || requested);
                                posts[*idx].follow_pending = Some(requested && !following);
                            }
                        }
                    }
                }
            }
        }
    }

    // --- Bluesky: get viewer's follows list and match ---
    if let Some(bluesky_acct) = accounts.iter().find(|a| a.provider == "bluesky") {
        let pds_url = crate::oauth::bluesky::get_pds_url(&bluesky_acct.metadata);

        if let Ok(followed_dids) =
            oauth::bluesky::get_viewer_follows(http, &bluesky_acct.access_token, &pds_url).await
        {
            for (idx, handle) in &bluesky_posts {
                let raw_handle = handle.trim_start_matches('@');
                if let Ok(author_did) = oauth::bluesky::resolve_handle(http, raw_handle).await {
                    posts[*idx].is_following = Some(followed_dids.contains(&author_did));
                    posts[*idx].follow_pending = Some(false);
                }
            }
        }
    }

    // --- Bytescape local: check follows table ---
    for (idx, handle) in &bytescape_posts {
        let username = handle
            .trim_start_matches('@')
            .split('@')
            .next()
            .unwrap_or(handle);
        let actor_url = format!(
            "https://{}/@{}",
            domain,
            username
        );
        if let Ok(Some(_)) =
            crate::db::follows::FollowRow::find_by_follower_and_actor(db, user_id, &actor_url)
                .await
        {
            posts[*idx].is_following = Some(true);
            posts[*idx].follow_pending = Some(false);
        }
    }
}

// ---------------------------------------------------------------------------
// Combined Feed Handler (clean rewrite)
// ---------------------------------------------------------------------------

/// GET /api/feed/combined — The main combined feed endpoint.
///
/// Clean data flow:
/// 1. Parse params (sort, cursor, phase)
/// 2. Load user's follows, interests, muted accounts
/// 3. Fetch sources (parallel where possible)
/// 4. Normalize (ONE path per source)
/// 5. Filter (uniform pipeline)
/// 6. Deduplicate (by URI, then by author+content)
/// 7. Sort (by sort mode)
/// 8. Paginate (cursor-based, 30 per page)
/// 9. Response
async fn combined_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<CombinedQuery>,
) -> Result<impl IntoResponse, AppError> {
    let sort = SortMode::from_query(query.sort.as_deref());
    tracing::info!("[FEED] combined_feed sort={:?} phase={:?} author={:?}", sort, query.phase, query.author);
    let cursor = Cursor::decode(query.cursor.as_deref())?;

    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(8))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    // Load user context (interests, muted accounts, followed DIDs)
    let user_id = extract_user_id(&headers, &state.config.jwt_secret).ok();

    let mut interest_ids: Vec<String> = query
        .ids
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    // If no interest IDs passed, load from user profile
    if interest_ids.is_empty() {
        if let Some(uid) = user_id {
            if let Ok(Some(user)) = crate::db::users::UserRow::find_by_id(&state.db, uid).await {
                interest_ids = user.interests.clone();
            }
        }
    }

    let sources = if !interest_ids.is_empty() {
        interest_sources::get_all_sources_for_interests(&interest_ids)
    } else {
        Vec::new()
    };

    let interest_tags = filter::get_interest_tags(&state.db, &headers, &state.config.jwt_secret).await;

    // Parse source_categories (comma-separated, e.g. "following,hashtags")
    // When absent or empty, all categories are enabled (default)
    let source_categories: Option<HashSet<String>> = query.source_categories.as_ref().map(|s| {
        s.split(',').map(|c| c.trim().to_lowercase()).filter(|c| !c.is_empty()).collect()
    });
    let cat_allowed = |cat: &str| -> bool {
        source_categories.as_ref().map_or(true, |cats| cats.contains(cat))
    };

    // Load muted DIDs
    let muted_dids = get_muted_dids(&state.db, &headers, &state.config.jwt_secret).await;
    let muted_did_set: HashSet<String> = muted_dids.iter().cloned().collect();

    // Load followed DIDs (for seed phase)
    let (followed_dids, _did_to_handle) = if let Some(uid) = user_id {
        let handles = sources::get_followed_handles(&state.db, uid).await;
        let mut resolved = sources::resolve_followed_dids(&state.db, &handles).await;
        // Filter muted DIDs from followed list
        resolved.0 = resolved
            .0
            .into_iter()
            .filter(|d| !muted_did_set.contains(d))
            .collect();
        resolved
    } else {
        (Vec::new(), std::collections::HashMap::new())
    };

    // =========================================================================
    // SEED PHASE (fast, ~30 posts)
    // =========================================================================
    if query.phase.as_deref() != Some("full") {
        let mut posts: Vec<FeedPost> = Vec::new();

        match sort {
            SortMode::Popular => {
                // Popular: Bluesky hot-classic + Mastodon trending (public, no auth needed)
                // + Mastodon hashtag timelines (public)
                // All filtered by user's interest hashtags
                let (bluesky_result, mastodon_trending, mastodon_hashtags) = tokio::join!(
                    async {
                        if cat_allowed("feeds") || cat_allowed("following") {
                            sources::fetch_bluesky_popular(&http, 100).await.unwrap_or_default()
                        } else {
                            Vec::new()
                        }
                    },
                    async {
                        if cat_allowed("hashtags") {
                            sources::fetch_mastodon_trending_public(&http, 40).await
                        } else {
                            Vec::new()
                        }
                    },
                    async {
                        if cat_allowed("hashtags") && !interest_tags.is_empty() {
                            sources::fetch_mastodon_hashtags(&http, &interest_tags, 20).await
                        } else {
                            Vec::new()
                        }
                    }
                );
                posts.extend(bluesky_result);
                posts.extend(mastodon_trending);
                posts.extend(mastodon_hashtags);

                // STRICT hashtag filter — only posts matching user's subscribed hashtags
                if !interest_tags.is_empty() {
                    posts = filter_by_interests(posts, &interest_tags);
                    tracing::info!("[FEED] popular: after strict hashtag filter, {} posts from {} tags", posts.len(), interest_tags.len());
                }
            }
            _ => {
                // New: followed accounts + hashtag-matched posts + Mastodon hashtag timelines
                // All in parallel, all filtered by user's follows/interests
                let (appview_follows, appview_hashtags, mastodon_hashtags, mastodon_timeline) = tokio::join!(
                    // Followed accounts' posts from AppView DB
                    async {
                        if cat_allowed("following") && !followed_dids.is_empty() {
                            sources::fetch_appview_follows(
                                &state.db,
                                &followed_dids,
                                sort,
                                &cursor,
                                30,
                            ).await.unwrap_or_default()
                        } else {
                            Vec::new()
                        }
                    },
                    // AppView DB hashtag-matched posts (primary discovery source)
                    async {
                        if cat_allowed("hashtags") && !interest_tags.is_empty() {
                            sources::fetch_appview_hashtags(&state.db, &interest_tags, 30).await
                        } else {
                            Vec::new()
                        }
                    },
                    // Mastodon public hashtag timelines (no auth needed)
                    async {
                        if cat_allowed("hashtags") && !interest_tags.is_empty() {
                            sources::fetch_mastodon_hashtags(&http, &interest_tags, 20).await
                        } else {
                            Vec::new()
                        }
                    },
                    // Mastodon home timeline (if linked account exists)
                    async {
                        if cat_allowed("following") {
                            if let Some(uid) = user_id {
                                sources::fetch_mastodon_timeline_for_user(
                                    &state.db, &http, uid, 30,
                                ).await
                            } else {
                                Vec::new()
                            }
                        } else {
                            Vec::new()
                        }
                    }
                );
                posts.extend(appview_follows);
                posts.extend(appview_hashtags);
                posts.extend(mastodon_hashtags);
                posts.extend(mastodon_timeline);

                // Last resort: if all other sources yielded very few posts, pull
                // recent posts so the feed isn't empty. This replaces the old
                // raw firehose that ran unconditionally when followed_dids was empty.
                if posts.len() < 5 {
                    let recent_posts = tokio::time::timeout(
                        std::time::Duration::from_secs(3),
                        sources::fetch_appview_recent(&state.db, sort, &cursor, 30)
                    ).await.unwrap_or(Ok(Vec::new())).unwrap_or_default();
                    let recent_count = recent_posts.len();
                    posts.extend(recent_posts);
                    tracing::info!("[FEED] new: last-resort recent fallback added {} posts (total now {})", recent_count, posts.len());
                }

                // Filter by interest hashtags (same as Popular)
                if !interest_tags.is_empty() {
                    posts = filter_by_interests(posts, &interest_tags);
                    tracing::info!("[FEED] new: after strict hashtag filter, {} posts from {} tags", posts.len(), interest_tags.len());
                }
            }
        }

        // Apply uniform filters
        let filters = FeedFilters::from_user(&state.db, &headers, &state.config.jwt_secret).await?;
        posts.retain(|p| filters.should_keep(p));

        // Deduplicate
        posts = deduplicate(posts);

        // Sort
        sort.sort_posts(&mut posts);

        // Filter by author if specified — supports multiple comma-separated authors
        if let Some(ref author_filter) = query.author {
            let author_handles: Vec<String> = author_filter
                .split(',')
                .map(|a| a.trim().trim_start_matches('@').to_lowercase())
                .filter(|a| !a.is_empty())
                .collect();
            tracing::info!("[FEED] seed author filter: {} handles -> {:?}", author_handles.len(), author_handles);

            let mut all_author_posts: Vec<FeedPost> = Vec::new();
            let mut seen_uris: HashSet<String> = HashSet::new();

            for raw_handle in &author_handles {
                // Extract handle from URL if it looks like a URL
                let author_clean = if raw_handle.contains("bsky.app/profile/") {
                    raw_handle.split("bsky.app/profile/").last().unwrap_or(raw_handle).to_string()
                } else if raw_handle.contains("://") {
                    // Other URL pattern — try to get the last path segment
                    raw_handle.split('/').last().unwrap_or(raw_handle).to_string()
                } else {
                    raw_handle.clone()
                };
                tracing::info!("[FEED] seed author: {} -> cleaned: {}", raw_handle, author_clean);

                // Query appview_posts directly by author_handle or author_did (prefix match)
                let mut author_posts: Vec<FeedPost> = sqlx::query_as::<
                    _,
                    (String, String, String, Option<String>, Option<String>, Option<chrono::DateTime<chrono::Utc>>, Option<serde_json::Value>, Option<i32>, Option<i32>, Option<i32>),
                >(
                    r#"SELECT uri, cid, author_did, author_handle, text, created_at, embeds, like_count, repost_count, reply_count
                       FROM appview_posts
                       WHERE (author_handle ILIKE $1 || '%' OR author_did ILIKE $1 || '%')
                         AND author_handle IS NOT NULL AND author_handle != ''
                         AND reply_parent IS NULL
                         AND created_at <= now()
                       ORDER BY created_at DESC
                       LIMIT 50"#,
                )
                .bind(&author_clean)
                .fetch_all(&state.db)
                .await
                .unwrap_or_default()
                .into_iter()
                .filter_map(|(uri, cid, did, author_handle, text, created, embeds, likes, reposts, replies)| {
                    normalize::normalize_appview_post(
                        uri, cid, did, author_handle, text, created, embeds,
                        likes.unwrap_or(0), reposts.unwrap_or(0), replies.unwrap_or(0),
                    )
                })
                .collect();

                tracing::info!("[FEED] seed author DB returned {} posts for {}", author_posts.len(), author_clean);

                // If no posts found in DB, try Bluesky public API
                if author_posts.is_empty() {
                    let bsky_handle = author_clean.trim().trim_start_matches('@');
                    let feed_url = format!(
                        "https://public.api.bsky.app/xrpc/app.bsky.feed.getAuthorFeed?actor={}&limit=50",
                        urlencoding::encode(bsky_handle)
                    );
                    match http.get(&feed_url).timeout(std::time::Duration::from_secs(5)).send().await {
                        Ok(resp) if resp.status().is_success() => {
                            if let Ok(json) = resp.json::<serde_json::Value>().await {
                                if let Some(feed) = json.get("feed").and_then(|f| f.as_array()) {
                                    for item in feed {
                                        if let Some(post) = normalize::normalize_bluesky_api_post(item) {
                                            author_posts.push(post);
                                        }
                                    }
                                }
                            }
                        }
                        Ok(resp) => {
                            tracing::warn!("[FEED] getAuthorFeed returned {} for {}", resp.status(), bsky_handle);
                        }
                        Err(e) => {
                            tracing::warn!("[FEED] getAuthorFeed error: {}", e);
                        }
                    }
                    tracing::info!("[FEED] seed author after Bluesky fallback: {} posts for {}", author_posts.len(), author_clean);
                }

                // Deduplicate by URI across all authors
                for post in author_posts {
                    if seen_uris.insert(post.id.clone()) {
                        all_author_posts.push(post);
                    }
                }
            }

            // Sort by engagement (popular) or by date (new/chronological)
            if sort == SortMode::Popular {
                all_author_posts.sort_by(|a, b| {
                    let score_a = (a.likes_count as i64 * 3)
                        + (a.shares_count as i64 * 2)
                        + (a.replies_count as i64);
                    let score_b = (b.likes_count as i64 * 3)
                        + (b.shares_count as i64 * 2)
                        + (b.replies_count as i64);
                    score_b.cmp(&score_a)
                });
            } else {
                all_author_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
            }
            all_author_posts.truncate(50);

            tracing::info!("[FEED] seed author filter: {} total unique posts after sort", all_author_posts.len());
            posts = all_author_posts;
        }

        // Truncate to 30
        posts.truncate(30);

        // Final NSFW filter sweep — catch any posts that slipped through
        posts.retain(|p| {
            let text = p.content.as_str();
            let text_lower = text.to_lowercase();
            // Check text for NSFW hashtags
            if filter::NSFW_TAGS.iter().any(|tag| text_lower.contains(tag)) {
                tracing::debug!("[NSFW] Filtered by final sweep (text)");
                return false;
            }
            // Also run the full is_nsfw check
            if crate::api::feed::filter::FeedFilters::is_nsfw(&Some(p.content.clone()), &None) {
                tracing::debug!("[NSFW] Filtered by final sweep (is_nsfw)");
                return false;
            }
            true
        });

        let seed_cursor = Cursor::from_oldest(&posts).map(|c| c.encode()).flatten();

        tracing::info!("[FEED] seed phase returning {} posts", posts.len());
        let mut resp_headers = HeaderMap::new();
        resp_headers.insert("Cache-Control", "no-store".parse().unwrap());
        return Ok((
            resp_headers,
            Json(FeedResponse {
                items: posts,
                cursor: seed_cursor,
                has_more: true,
                phase: Some("seed".to_string()),
            }),
        ));
    }

    // =========================================================================
    // FULL PHASE (background pre-fetch, ~60 posts)
    // =========================================================================
    let mut posts: Vec<FeedPost> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    // 1. Linked-account timelines — fetch all in parallel
    if cat_allowed("following") {
        if let Some(uid) = user_id {
            if let Ok(accounts) =
                crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, uid).await
            {
                let timeline_futs: Vec<_> = accounts
                    .iter()
                    .map(|acct| {
                        let http = &http;
                        async move {
                            match acct.provider.as_str() {
                                "bluesky" => {
                                    match tokio::time::timeout(
                                        Duration::from_secs(3),
                                        fetch_bluesky_timeline(http, acct),
                                    )
                                    .await
                                    {
                                        Ok(Ok(posts)) => posts,
                                        Ok(Err(e)) => {
                                            tracing::warn!("[FEED] Bluesky timeline error: {}", e);
                                            vec![]
                                        }
                                        Err(_) => {
                                            tracing::warn!("[FEED] Bluesky timeline timed out");
                                            vec![]
                                        }
                                    }
                                }
                                "mastodon" => {
                                    match tokio::time::timeout(
                                        Duration::from_secs(3),
                                        sources::fetch_mastodon_timeline(http, acct, 100),
                                    )
                                    .await
                                    {
                                        Ok(Ok(posts)) => posts,
                                        Ok(Err(e)) => {
                                            tracing::warn!("[FEED] Mastodon timeline error: {}", e);
                                            vec![]
                                        }
                                        Err(_) => {
                                            tracing::warn!("[FEED] Mastodon timeline timed out");
                                            vec![]
                                        }
                                    }
                                }
                                "lemmy" => {
                                    match tokio::time::timeout(
                                        Duration::from_secs(3),
                                        fetch_lemmy_timeline(http, acct),
                                    )
                                    .await
                                    {
                                        Ok(Ok(posts)) => posts,
                                        Ok(Err(e)) => {
                                            tracing::warn!("[FEED] Lemmy timeline error: {}", e);
                                            vec![]
                                        }
                                        Err(_) => {
                                            tracing::warn!("[FEED] Lemmy timeline timed out");
                                            vec![]
                                        }
                                    }
                                }
                                _ => vec![],
                            }
                        }
                    })
                    .collect();

                let timeline_results: Vec<Vec<FeedPost>> =
                    futures::future::join_all(timeline_futs).await;
                for timeline_posts in timeline_results {
                    for post in timeline_posts {
                        if seen_ids.insert(post.id.clone()) {
                            posts.push(post);
                        }
                    }
                }
            }
        }
    }

    // 2. Imported posts (Facebook, Instagram, etc.)
    if cat_allowed("rss") {
        if let Some(uid) = user_id {
            if let Ok(imported) = sqlx::query_as::<_, crate::db::posts::PostRow>(
                "SELECT * FROM posts WHERE user_id = $1 AND is_imported = true ORDER BY original_ts DESC LIMIT 50",
            )
            .bind(uid)
            .fetch_all(&state.db)
            .await
            {
                for row in imported {
                    let author_info = AuthorInfo {
                        handle: format!(
                            "@{}@{}",
                            "user",
                            &state.config.domain
                        ),
                        display_name: Some("User".to_string()),
                        avatar: None,
                    };
                    let post =
                        crate::api::profile::post_row_to_feed_post(&row, &author_info, None);
                    if seen_ids.insert(post.id.clone()) {
                        posts.push(post);
                    }
                }
            }
        }
    }

    // 3. RSS feed items
    if cat_allowed("rss") {
        if let Some(uid) = user_id {
            if let Ok(items) =
                crate::db::rss::RssFeedItemRow::feed_for_user_with_labels(&state.db, uid, 50, 0)
                    .await
            {
                for item in items {
                    let post_id = format!(
                        "rss:{}",
                        item.link
                            .as_deref()
                            .unwrap_or(&item.title.clone().unwrap_or_default())
                    );
                    if seen_ids.insert(post_id.clone()) {
                        let author_name = item
                            .author
                            .clone()
                            .unwrap_or_else(|| item.subscription_label.clone());
                        let content_text = item
                            .description
                            .clone()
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
                        posts.push(FeedPost {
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
                            display_name: None,
                            action_text: None,
                            group_name: None,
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
                        });
                    }
                }
            }
        }
    }

    // 4. Interest-based AppView searches (parallel)
    if cat_allowed("hashtags") {
        {
            let mut seen_interests: HashSet<String> = HashSet::new();
            let unique_sources: Vec<&(_, _)> = sources
                .iter()
                .filter(|(id, _)| seen_interests.insert(id.clone()))
                .collect();

            let mut all_tags: HashSet<String> = HashSet::new();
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

            tracing::info!(
                "[FEED] Phase 4a: searching AppView for {} unique hashtags",
                all_tags.len()
            );

            let since_ca: Option<String> = query.since.as_ref().and_then(|raw| {
                use base64::Engine;
                let bytes =
                    base64::engine::general_purpose::URL_SAFE_NO_PAD
                        .decode(raw)
                        .ok()?;
                let obj: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
                obj.get("ca")?.as_str().map(|s| s.to_string())
            });

            let cursor_ref = cursor
                .as_ref()
                .map(|c| (c.created_at.as_str(), c.uri.as_str()));

            let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(8));
            let search_futs: Vec<_> = all_tags
                .iter()
                .map(|tag| {
                    let tag = tag.clone();
                    let pool = state.db.clone();
                    let sem = sem.clone();
                    async move {
                        let _permit = sem.acquire().await.unwrap();
                        let posts = appview_search(&pool, &tag, 15, cursor_ref).await;
                        (tag, posts)
                    }
                })
                .collect();

            let results = futures::future::join_all(search_futs).await;
            for (tag, search_posts) in results {
                tracing::debug!(
                    "[FEED] appview_search('{}') returned {} posts",
                    tag,
                    search_posts.len()
                );
                for post in search_posts {
                    // Skip posts already returned in seed phase
                    if let Some(ref since) = since_ca {
                        if post.created_at.as_str() >= since.as_str() {
                            continue;
                        }
                    }
                    if seen_ids.insert(post.id.clone()) {
                        posts.push(post);
                    }
                }
            }

            // Apply strict interest hashtag filter (same as seed phase)
            if !all_tags.is_empty() {
                let interest_tags: Vec<String> = all_tags.iter().cloned().collect();
                posts = filter_by_interests(posts, &interest_tags);
            }
        }
    }

    // Apply uniform filters
    let filters = FeedFilters::from_user(&state.db, &headers, &state.config.jwt_secret).await?;
    posts.retain(|p| filters.should_keep(p));

    // Deduplicate
    posts = deduplicate(posts);

    // Sort
    sort.sort_posts(&mut posts);

    // Filter by author if specified — supports multiple comma-separated authors
    // Same approach as seed phase: query DB + Bluesky fallback, dedup, sort
    if let Some(ref author_filter) = query.author {
        let author_handles: Vec<String> = author_filter
            .split(',')
            .map(|a| a.trim().trim_start_matches('@').to_lowercase())
            .filter(|a| !a.is_empty())
            .collect();
        tracing::info!("[FEED] full phase author filter: {} handles -> {:?}", author_handles.len(), author_handles);

        let mut all_author_posts: Vec<FeedPost> = Vec::new();
        let mut seen_uris: HashSet<String> = HashSet::new();

        // Build cursor condition for keyset pagination
        let cursor_condition = cursor.as_ref().map(|c| {
            format!(
                "AND (created_at, uri) < ('{}'::timestamptz, '{}')",
                c.created_at.replace('\'', "''"),
                c.uri.replace('\'', "''")
            )
        }).unwrap_or_default();

        for raw_handle in &author_handles {
            // Extract handle from URL if it looks like a URL
            let author_clean = if raw_handle.contains("bsky.app/profile/") {
                raw_handle.split("bsky.app/profile/").last().unwrap_or(raw_handle).to_string()
            } else if raw_handle.contains("://") {
                raw_handle.split('/').last().unwrap_or(raw_handle).to_string()
            } else {
                raw_handle.clone()
            };

            // Query appview_posts with cursor-based pagination
            let query_sql = format!(
                r#"SELECT uri, cid, author_did, author_handle, text, created_at, embeds, like_count, repost_count, reply_count
                   FROM appview_posts
                   WHERE (author_handle ILIKE $1 || '%' OR author_did ILIKE $1 || '%')
                     AND author_handle IS NOT NULL AND author_handle != ''
                     AND reply_parent IS NULL
                     AND created_at <= now()
                     {}
                   ORDER BY created_at DESC
                   LIMIT 50"#,
                cursor_condition
            );

            let mut author_posts: Vec<FeedPost> = sqlx::query_as::<
                _,
                (String, String, String, Option<String>, Option<String>, Option<chrono::DateTime<chrono::Utc>>, Option<serde_json::Value>, Option<i32>, Option<i32>, Option<i32>),
            >(&query_sql)
            .bind(&author_clean)
            .fetch_all(&state.db)
            .await
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(uri, cid, did, author_handle, text, created, embeds, likes, reposts, replies)| {
                normalize::normalize_appview_post(
                    uri, cid, did, author_handle, text, created, embeds,
                    likes.unwrap_or(0), reposts.unwrap_or(0), replies.unwrap_or(0),
                )
            })
            .collect();

            tracing::info!("[FEED] full phase author DB returned {} posts for {}", author_posts.len(), author_clean);

            // If no posts found in DB, try Bluesky public API
            if author_posts.is_empty() {
                let bsky_handle = author_clean.trim().trim_start_matches('@');
                let feed_url = format!(
                    "https://public.api.bsky.app/xrpc/app.bsky.feed.getAuthorFeed?actor={}&limit=50",
                    urlencoding::encode(bsky_handle)
                );
                match http.get(&feed_url).timeout(std::time::Duration::from_secs(5)).send().await {
                    Ok(resp) if resp.status().is_success() => {
                        if let Ok(json) = resp.json::<serde_json::Value>().await {
                            if let Some(feed) = json.get("feed").and_then(|f| f.as_array()) {
                                for item in feed {
                                    if let Some(post) = normalize::normalize_bluesky_api_post(item) {
                                        author_posts.push(post);
                                    }
                                }
                            }
                        }
                    }
                    Ok(resp) => {
                        tracing::warn!("[FEED] getAuthorFeed returned {} for {}", resp.status(), bsky_handle);
                    }
                    Err(e) => {
                        tracing::warn!("[FEED] getAuthorFeed error: {}", e);
                    }
                }
                tracing::info!("[FEED] full phase author after Bluesky fallback: {} posts for {}", author_posts.len(), author_clean);
            }

            // Deduplicate by URI across all authors
            for post in author_posts {
                if seen_uris.insert(post.id.clone()) {
                    all_author_posts.push(post);
                }
            }
        }

        // Sort by engagement (popular) or by date (new/chronological)
        if sort == SortMode::Popular {
            all_author_posts.sort_by(|a, b| {
                let score_a = (a.likes_count as i64 * 3)
                    + (a.shares_count as i64 * 2)
                    + (a.replies_count as i64);
                let score_b = (b.likes_count as i64 * 3)
                    + (b.shares_count as i64 * 2)
                    + (b.replies_count as i64);
                score_b.cmp(&score_a)
            });
        } else {
            all_author_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        }
        all_author_posts.truncate(50);

        tracing::info!("[FEED] full phase author filter: {} total unique posts after sort", all_author_posts.len());
        posts = all_author_posts;
    }

    // Truncate
    posts.truncate(200);

    if let Some(uid) = user_id {
        enrich_with_reactions(&state.db, &mut posts, uid).await;
    }

    // Set is_own based on linked accounts
    if let Some(uid) = user_id {
        let accounts =
            crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, uid)
                .await
                .unwrap_or_default();
        for post in &mut posts {
            if post.source == "bytescape" {
                let user = crate::db::users::UserRow::find_by_id(&state.db, uid)
                    .await
                    .unwrap_or(None);
                if let Some(u) = user {
                    let handle = post.author.handle.trim_start_matches('@').to_lowercase();
                    let username = u.username.to_lowercase();
                    if handle == username || handle.starts_with(&format!("{}@", username)) {
                        post.is_own = Some(true);
                    }
                }
            }
            for acct in &accounts {
                let provider = &acct.provider;
                if post.source.starts_with(provider) {
                    let post_handle =
                        post.author.handle.trim_start_matches('@').to_lowercase();
                    let external_handle =
                        acct.external_id.trim_start_matches('@').to_lowercase();
                    if post_handle == external_handle
                        || post_handle.starts_with(&format!("{}@", external_handle))
                    {
                        post.is_own = Some(true);
                    }
                    let ext_user =
                        acct.external_username.trim_start_matches('@').to_lowercase();
                    if post_handle == ext_user
                        || post_handle.starts_with(&format!("{}@", ext_user))
                    {
                        post.is_own = Some(true);
                    }
                }
            }
        }
    }

    // Enrich cross_posts badges for local Bytescape posts
    if user_id.is_some() {
        for post in &mut posts {
            if post.source == "bytescape" {
                if let Ok(post_uuid) = uuid::Uuid::parse_str(&post.id) {
                    if let Ok(cross_post_rows) =
                        db::cross_posts::CrossPostRow::find_by_post(&state.db, post_uuid).await
                    {
                        post.cross_posts = cross_post_rows
                            .iter()
                            .map(|cp| CrossPostBadge {
                                platform: cp.platform.clone(),
                                external_url: cp.external_url.clone(),
                                ok: true,
                            })
                            .collect();
                    }
                }
            }
        }
        // Exclude own posts from feed
        posts.retain(|post| post.is_own != Some(true));
    }

    // Enrich with follow status
    if let Some(uid) = user_id {
        enrich_with_follow_status(&http, &state.db, &mut posts, uid, &state.config.domain).await;
    }

    // Final NSFW filter sweep — catch any posts that slipped through
    posts.retain(|p| {
        let text = p.content.as_str();
        let text_lower = text.to_lowercase();
        // Check text for NSFW hashtags
        if filter::NSFW_TAGS.iter().any(|tag| text_lower.contains(tag)) {
            tracing::debug!("[NSFW] Filtered by final sweep (text)");
            return false;
        }
        // Also run the full is_nsfw check
        if crate::api::feed::filter::FeedFilters::is_nsfw(&Some(p.content.clone()), &None) {
            tracing::debug!("[NSFW] Filtered by final sweep (is_nsfw)");
            return false;
        }
        true
    });

    // Build cursor
    let response_cursor = Cursor::from_oldest(&posts).map(|c| c.encode()).flatten();
    let has_more = response_cursor.is_some() && posts.len() >= 20;

    tracing::info!("[FEED] full phase returning {} posts", posts.len());
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert("Cache-Control", "no-store".parse().unwrap());
    Ok((
        resp_headers,
        Json(FeedResponse {
            cursor: response_cursor,
            has_more,
            items: posts,
            phase: Some("full".to_string()),
        }),
    ))
}

// ---------------------------------------------------------------------------
// Other feed endpoints (preserved from original)
// ---------------------------------------------------------------------------

/// GET /api/feed — Aggregated feed from all linked sources
async fn aggregated_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<FeedResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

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
                if let Ok(posts) =
                    sources::fetch_mastodon_timeline(&http, acct, 100).await
                {
                    all_posts.extend(posts);
                }
            }
            _ => {}
        }
    }

    // Fetch Bluesky saved feeds
    if let Ok(feeds) = crate::db::subscriptions::SubscriptionRow::find_by_user_and_category(
        &state.db,
        user_id,
        "feeds",
    )
    .await
    {
        for feed in &feeds {
            if feed.source_id.starts_with("at://") {
                if let Ok(result) =
                    oauth::bluesky::BlueskyPublicApi::get_feed(&feed.source_id, 20).await
                {
                    if let Some(feed_items) = result["feed"].as_array() {
                        for item in feed_items {
                            if let Some(post) = normalize_bluesky_api_post(item) {
                                all_posts.push(post);
                            }
                        }
                    }
                }
            } else {
                let search_term = &feed.source_id;
                all_posts.extend(appview_search(&state.db, search_term, 20, None).await);
            }
        }
    }

    // Fetch interest-based content
    if let Ok(Some(user)) = crate::db::users::UserRow::find_by_id(&state.db, user_id).await {
        let interest_ids: Vec<String> = user
            .interests
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !interest_ids.is_empty() {
            let sources = interest_sources::get_all_sources_for_interests(&interest_ids);
            for (_interest_id, source) in &sources {
                if let Some(ref search_term) = source.bluesky_search {
                    all_posts.extend(
                        appview_search(&state.db, search_term, 10, None).await,
                    );
                }
                if let Some(ref feed_uri) = source.bluesky_feed {
                    if let Ok(result) =
                        oauth::bluesky::BlueskyPublicApi::get_feed(feed_uri, 10).await
                    {
                        if let Some(feed_items) = result["feed"].as_array() {
                            for item in feed_items {
                                if let Some(post) = normalize_bluesky_api_post(item) {
                                    all_posts.push(post);
                                }
                            }
                        }
                    }
                }
                for hashtag in &source.mastodon_hashtags {
                    let tag = hashtag.trim_start_matches('#');
                    let url = format!(
                        "https://mastodon.social/api/v1/timelines/tag/{}?limit=10",
                        tag
                    );
                    if let Ok(resp) = http
                        .get(&url)
                        .header("Accept", "application/json")
                        .send()
                        .await
                    {
                        if let Ok(statuses) = resp.json::<serde_json::Value>().await {
                            if let Some(arr) = statuses.as_array() {
                                for item in arr {
                                    if let Some(post) = normalize_mastodon_api_post(item) {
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

    // Dedup own cross-posts
    if let Ok(user_cross_posts) =
        db::cross_posts::CrossPostRow::find_by_user(&state.db, user_id).await
    {
        let mut bluesky_ids: HashSet<String> = HashSet::new();
        let mut mastodon_ids: HashSet<String> = HashSet::new();
        for cp in &user_cross_posts {
            if let Some(ref eid) = cp.external_id {
                match cp.platform.as_str() {
                    "bluesky" => {
                        bluesky_ids.insert(eid.clone());
                    }
                    "mastodon" => {
                        mastodon_ids.insert(eid.clone());
                    }
                    _ => {}
                }
            }
        }
        all_posts.retain(|post| match post.source.as_str() {
            "bluesky" => !bluesky_ids.contains(&post.id),
            "mastodon" => !mastodon_ids.contains(&post.id),
            _ => true,
        });
    }

    // RSS feed items
    if let Ok(items) = crate::db::rss::RssFeedItemRow::feed_for_user_with_labels(
        &state.db, user_id, 50, 0,
    )
    .await
    {
        for item in items {
            let post_id = format!(
                "rss:{}",
                item.link
                    .as_deref()
                    .unwrap_or(&item.title.clone().unwrap_or_default())
            );
            let author_name = item
                .author
                .clone()
                .unwrap_or_else(|| item.subscription_label.clone());
            let content_text = item
                .description
                .clone()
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
                display_name: None,
                action_text: None,
                group_name: None,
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
            });
        }
    }

    // Discover content
    if let Ok(discover) = discover_feed_inner(&http, &state.db).await {
        all_posts.extend(discover.0.items);
    }

    // Filter muted accounts
    let muted_dids = get_muted_dids(&state.db, &headers, &state.config.jwt_secret).await;
    if !muted_dids.is_empty() {
        let muted_set: HashSet<String> = muted_dids.iter().cloned().collect();
        all_posts.retain(|post| {
            if let Some(ref ext_id) = post.author_external_id {
                if muted_set.contains(ext_id) {
                    return false;
                }
            }
            let handle_clean = post.author.handle.trim_start_matches('@').to_lowercase();
            !muted_dids
                .iter()
                .any(|m| m.to_lowercase() == handle_clean)
        });
    }

    all_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    all_posts.truncate(50);

    enrich_with_reactions(&state.db, &mut all_posts, user_id).await;

    // Set is_own
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await
        .unwrap_or_default();
    for post in &mut all_posts {
        if post.source == "bytescape" {
            let user = crate::db::users::UserRow::find_by_id(&state.db, user_id)
                .await
                .unwrap_or(None);
            if let Some(u) = user {
                let handle = post.author.handle.trim_start_matches('@').to_lowercase();
                let username = u.username.to_lowercase();
                if handle == username || handle.starts_with(&format!("{}@", username)) {
                    post.is_own = Some(true);
                }
            }
        }
        for acct in &accounts {
            let provider = &acct.provider;
            if post.source.starts_with(provider) {
                let post_handle = post.author.handle.trim_start_matches('@').to_lowercase();
                let external_handle = acct.external_id.trim_start_matches('@').to_lowercase();
                if post_handle == external_handle
                    || post_handle.starts_with(&format!("{}@", external_handle))
                {
                    post.is_own = Some(true);
                }
                let ext_user = acct.external_username.trim_start_matches('@').to_lowercase();
                if post_handle == ext_user
                    || post_handle.starts_with(&format!("{}@", ext_user))
                {
                    post.is_own = Some(true);
                }
            }
        }
    }

    // Enrich cross_posts badges
    for post in &mut all_posts {
        if post.source == "bytescape" {
            if let Ok(post_uuid) = uuid::Uuid::parse_str(&post.id) {
                if let Ok(cross_post_rows) =
                    db::cross_posts::CrossPostRow::find_by_post(&state.db, post_uuid).await
                {
                    post.cross_posts = cross_post_rows
                        .iter()
                        .map(|cp| CrossPostBadge {
                            platform: cp.platform.clone(),
                            external_url: cp.external_url.clone(),
                            ok: true,
                        })
                        .collect();
                }
            }
        }
    }

    // Exclude own posts
    all_posts.retain(|post| post.is_own != Some(true));

    enrich_with_follow_status(&http, &state.db, &mut all_posts, user_id, &state.config.domain).await;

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

    let accounts =
        crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "bluesky")
            .await
            .map_err(AppError::Database)?;

    if accounts.is_empty() {
        return Err(AppError::NotFound(
            "No Bluesky account linked. Connect one in Settings.".into(),
        ));
    }

    let http = reqwest::Client::new();
    let mut posts = fetch_bluesky_timeline(&http, &accounts[0])
        .await
        .map_err(|e| AppError::Internal(format!("Failed to fetch Bluesky timeline: {}", e)))?;

    enrich_with_reactions(&state.db, &mut posts, user_id).await;

    let all_accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await
        .unwrap_or_default();
    for post in &mut posts {
        for acct in &all_accounts {
            if acct.provider == "bluesky" {
                let post_handle = post.author.handle.trim_start_matches('@').to_lowercase();
                let external_handle = acct.external_id.trim_start_matches('@').to_lowercase();
                if post_handle == external_handle
                    || post_handle.starts_with(&format!("{}@", external_handle))
                {
                    post.is_own = Some(true);
                }
                let ext_user = acct.external_username.trim_start_matches('@').to_lowercase();
                if post_handle == ext_user
                    || post_handle.starts_with(&format!("{}@", ext_user))
                {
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

    let accounts =
        crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "mastodon")
            .await
            .map_err(AppError::Database)?;

    if accounts.is_empty() {
        return Err(AppError::NotFound(
            "No Mastodon account linked. Connect one in Settings.".into(),
        ));
    }

    let http = reqwest::Client::new();
    let mut posts = sources::fetch_mastodon_timeline(&http, &accounts[0], 100)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to fetch Mastodon timeline: {}", e)))?;

    enrich_with_reactions(&state.db, &mut posts, user_id).await;

    let all_accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await
        .unwrap_or_default();
    for post in &mut posts {
        for acct in &all_accounts {
            if acct.provider == "mastodon" {
                let post_handle = post.author.handle.trim_start_matches('@').to_lowercase();
                let external_handle = acct.external_id.trim_start_matches('@').to_lowercase();
                if post_handle == external_handle
                    || post_handle.starts_with(&format!("{}@", external_handle))
                {
                    post.is_own = Some(true);
                }
                let ext_user = acct.external_username.trim_start_matches('@').to_lowercase();
                if post_handle == ext_user
                    || post_handle.starts_with(&format!("{}@", ext_user))
                {
                    post.is_own = Some(true);
                }
            }
        }
    }

    enrich_with_follow_status(&http, &state.db, &mut posts, user_id, &state.config.domain).await;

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

    if query.provider.as_deref().is_none_or(|p| p == "bluesky") {
        if let Ok(result) = oauth::bluesky::BlueskyPublicApi::search_posts(&query.tag, 20).await {
            if let Some(feed) = result["posts"].as_array() {
                for item in feed {
                    if let Some(post) = normalize_bluesky_api_post(item) {
                        all_posts.push(post);
                    }
                }
            }
        }
    }

    if query.provider.as_deref().is_none_or(|p| p == "mastodon") {
        let mastodon_url = format!(
            "https://mastodon.social/api/v1/timelines/tag/{}?limit=20",
            query.tag
        );
        if let Ok(resp) = http
            .get(&mastodon_url)
            .header("Accept", "application/json")
            .send()
            .await
        {
            if let Ok(statuses) = resp.json::<serde_json::Value>().await {
                if let Some(arr) = statuses.as_array() {
                    for item in arr {
                        if let Some(post) = normalize_mastodon_api_post(item) {
                            all_posts.push(post);
                        }
                    }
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

/// GET /api/feed/search?q=X — Search across platforms
#[derive(Deserialize)]
struct SearchQuery {
    q: String,
}

async fn search_feed(Query(query): Query<SearchQuery>) -> Result<Json<FeedResponse>, AppError> {
    let mut all_posts: Vec<FeedPost> = Vec::new();

    if let Ok(result) = oauth::bluesky::BlueskyPublicApi::search_posts(&query.q, 20).await {
        if let Some(feed) = result["posts"].as_array() {
            for item in feed {
                if let Some(post) = normalize_bluesky_api_post(item) {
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

/// GET /api/discover — Trending/discover content
async fn discover_feed(State(state): State<AppState>) -> Result<Json<FeedResponse>, AppError> {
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
    let mut seen_ids: HashSet<String> = HashSet::new();

    for (_interest_id, source) in &sources {
        if let Some(search_term) = &source.bluesky_search {
            if let Ok(result) =
                oauth::bluesky::BlueskyPublicApi::search_posts(search_term, 10).await
            {
                if let Some(posts) = result["posts"].as_array() {
                    for item in posts {
                        if let Some(post) = normalize_bluesky_api_post(item) {
                            if seen_ids.insert(post.id.clone()) {
                                all_posts.push(post);
                            }
                        }
                    }
                }
            }
        }

        for hashtag in &source.mastodon_hashtags {
            let tag = hashtag.trim_start_matches('#');
            let url = format!(
                "https://mastodon.social/api/v1/timelines/tag/{}?limit=10",
                tag
            );
            if let Ok(resp) = http
                .get(&url)
                .header("Accept", "application/json")
                .send()
                .await
            {
                if let Ok(statuses) = resp.json::<serde_json::Value>().await {
                    if let Some(arr) = statuses.as_array() {
                        for item in arr {
                            if let Some(post) = normalize_mastodon_api_post(item) {
                                if seen_ids.insert(post.id.clone()) {
                                    all_posts.push(post);
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some(feed_uri) = &source.bluesky_feed {
            if let Ok(result) = oauth::bluesky::BlueskyPublicApi::get_feed(feed_uri, 10).await {
                if let Some(feed_items) = result["feed"].as_array() {
                    for item in feed_items {
                        if let Some(post) = normalize_bluesky_api_post(item) {
                            if seen_ids.insert(post.id.clone()) {
                                all_posts.push(post);
                            }
                        }
                    }
                }
            }
        }
    }

    // Fetch from linked accounts if authenticated
    if let Ok(user_id) = extract_user_id(&headers, &state.config.jwt_secret) {
        if let Ok(accounts) =
            crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id).await
        {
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
                        if let Ok(posts) =
                            sources::fetch_mastodon_timeline(&http, acct, 100).await
                        {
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
    }

    // Fallback: if fewer than 20 posts, fetch recent AppView posts
    if all_posts.len() < 20 {
        let fallback_rows = sqlx::query_as::<
            _,
            (
                String,
                String,
                String,
                Option<String>,
                Option<chrono::DateTime<chrono::Utc>>,
                Option<serde_json::Value>,
                Option<String>,
            ),
        >(
            r#"SELECT uri, cid, author_did, text, created_at, embeds, author_handle
               FROM appview_posts
               WHERE reply_parent IS NULL AND text IS NOT NULL AND text != ''
                 AND author_handle IS NOT NULL AND author_handle != ''
                 AND created_at <= now()
                 AND (labels IS NULL OR labels::text NOT LIKE '%nsfw%')
               ORDER BY created_at DESC NULLS LAST
               LIMIT 30"#,
        )
        .fetch_all(&state.db)
        .await;

        match fallback_rows {
            Ok(rows) => {
                for (uri, cid, did, text, created, _embeds, author_handle) in rows {
                    let display_handle = author_handle
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| "unknown".to_string());

                    let post = FeedPost {
                        id: uri.clone(),
                        source: "bluesky".to_string(),
                        author: AuthorInfo {
                            handle: format!("@{}", display_handle),
                            display_name: None,
                            avatar: None,
                        },
                        content: text.unwrap_or_default(),
                        content_type: "short".to_string(),
                        media: vec![],
                        embeds: vec![],
                        likes_count: 0,
                        shares_count: 0,
                        replies_count: 0,
                        created_at: created.map(|c| c.to_rfc3339()).unwrap_or_default(),
                        url: Some(uri.clone()),
                        thread_id: Some(format!("bluesky:{}", uri)),
                        start_time: None,
                        end_time: None,
                        location: None,
                        display_name: None,
                        action_text: None,
                        group_name: None,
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
                        author_external_id: Some(did),
                    };
                    if seen_ids.insert(post.id.clone()) {
                        all_posts.push(post);
                    }
                }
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

/// GET /api/feed/sources?sources=hashtag:dogs,feed:at://...,follows:did:plc:...
#[derive(Deserialize)]
struct SourcesQuery {
    sources: String,
}

async fn sources_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<SourcesQuery>,
) -> Result<Json<FeedResponse>, AppError> {
    let http = reqwest::Client::new();
    let mut all_posts: Vec<FeedPost> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    let sources_list: Vec<String> = query
        .sources
        .split(',')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect();

    // Handle hashtag sources in parallel
    let hashtag_sources: Vec<String> = sources_list
        .iter()
        .filter(|s| s.starts_with("hashtag:"))
        .cloned()
        .collect();
    let other_sources: Vec<String> = sources_list
        .iter()
        .filter(|s| !s.starts_with("hashtag:"))
        .cloned()
        .collect();

    let mut hashtag_futures = vec![];
    for source in hashtag_sources.iter() {
        let (_, tag) = source.split_once(':').unwrap_or(("hashtag", "unknown"));
        let tag = tag.trim_start_matches('#').to_string();
        let http = http.clone();
        let db = state.db.clone();
        hashtag_futures.push(async move {
            let mut posts = vec![];
            let mastodon_url = format!(
                "https://mastodon.social/api/v1/timelines/tag/{}?limit=20",
                tag
            );
            if let Ok(resp) = http
                .get(&mastodon_url)
                .header("Accept", "application/json")
                .send()
                .await
            {
                if let Ok(statuses) = resp.json::<serde_json::Value>().await {
                    if let Some(arr) = statuses.as_array() {
                        for item in arr {
                            if let Some(post) = normalize_mastodon_api_post(item) {
                                posts.push(post);
                            }
                        }
                    }
                }
            }
            let escaped = tag.replace('\\', "\\\\").replace('\'', "''");
            let hashtag_pattern = format!("(^|\\s)#{}(\\s|$)", escaped);
            let rows = sqlx::query_as::<
                _,
                (
                    String,
                    String,
                    String,
                    Option<String>,
                    Option<chrono::DateTime<chrono::Utc>>,
                    Option<serde_json::Value>,
                    Option<String>,
                ),
            >(
                r#"SELECT uri, cid, author_did, text, created_at, embeds, author_handle
                   FROM appview_posts
                   WHERE text ~* $1 AND reply_parent IS NULL
                     AND author_handle IS NOT NULL AND author_handle != ''
                     AND created_at <= now()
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

            for (uri, cid, did, text, created, embeds, author_handle) in rows {
                let display_handle = author_handle
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "unknown".to_string());
                let (media, embed_info) = match &embeds {
                    Some(emb) => normalize::parse_bluesky_embeds(emb, &did),
                    None => (vec![], vec![]),
                };
                let post = FeedPost {
                    id: uri.clone(),
                    source: "bluesky".to_string(),
                    author: AuthorInfo {
                        handle: format!("@{}", display_handle),
                        display_name: None,
                        avatar: None,
                    },
                    content: text.unwrap_or_default(),
                    content_type: if !media.is_empty() {
                        "image"
                    } else {
                        "short"
                    }
                    .to_string(),
                    media,
                    embeds: embed_info,
                    likes_count: 0,
                    shares_count: 0,
                    replies_count: 0,
                    created_at: created.map(|c| c.to_rfc3339()).unwrap_or_default(),
                    url: Some(uri.clone()),
                    thread_id: Some(format!("bluesky:{}", uri)),
                    start_time: None,
                    end_time: None,
                    location: None,
                    display_name: None,
                    action_text: None,
                    group_name: None,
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
                    author_external_id: Some(did),
                };
                posts.push(post);
            }
            posts
        });
    }

    let mut handles = vec![];
    for fut in hashtag_futures {
        handles.push(tokio::spawn(async move { fut.await }));
    }
    for handle in handles {
        if let Ok(posts) = handle.await {
            for post in posts {
                if seen_ids.insert(post.id.clone()) {
                    all_posts.push(post);
                }
            }
        }
    }

    // Handle other source types
    for source in &other_sources {
        let (source_type, source_id) = match source.split_once(':') {
            Some((t, id)) => (t, id),
            None => continue,
        };

        match source_type {
            "feed" => {
                if let Ok(result) =
                    oauth::bluesky::BlueskyPublicApi::get_feed(source_id, 20).await
                {
                    if let Some(feed_items) = result["feed"].as_array() {
                        for item in feed_items {
                            if let Some(post) = normalize_bluesky_api_post(item) {
                                if seen_ids.insert(post.id.clone()) {
                                    all_posts.push(post);
                                }
                            }
                        }
                    }
                }
            }
            "follows" => {
                if source_id.starts_with("http") {
                    let posts = lemmy_community_feed(source_id, 20).await;
                    for post in posts {
                        if seen_ids.insert(post.id.clone()) {
                            all_posts.push(post);
                        }
                    }
                } else {
                    let posts = appview_author_feed(&state.db, source_id, 20).await;
                    for post in posts {
                        if seen_ids.insert(post.id.clone()) {
                            all_posts.push(post);
                        }
                    }
                }
            }
            "rss" => {}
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

/// GET /api/bluesky/post?uri=at://did:plc:.../app.bsky.feed.post/...
async fn get_bluesky_post(
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, AppError> {
    let uri = params
        .get("uri")
        .ok_or_else(|| AppError::BadRequest("Missing uri parameter".into()))?;
    let url = format!(
        "https://public.api.bsky.app/xrpc/app.bsky.feed.getPosts?uris={}",
        urlencoding::encode(uri)
    );
    let http = reqwest::Client::new();
    let resp = http
        .get(&url)
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("Bluesky API error: {e}")))?;
    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("JSON parse error: {e}")))?;
    Ok(Json(json))
}

// ---------------------------------------------------------------------------
// Discover inner
// ---------------------------------------------------------------------------
async fn discover_feed_inner(
    http: &reqwest::Client,
    pool: &sqlx::PgPool,
) -> Result<Json<FeedResponse>, AppError> {
    let mut all_posts: Vec<FeedPost> = Vec::new();

    let rows = sqlx::query_as::<
        _,
        (
            String,
            String,
            String,
            Option<String>,
            Option<chrono::DateTime<chrono::Utc>>,
            Option<serde_json::Value>,
            Option<String>,
        ),
    >(
        r#"SELECT uri, cid, author_did, text, created_at, embeds, author_handle
           FROM appview_posts
           WHERE text IS NOT NULL AND text != '' AND reply_parent IS NULL
             AND author_handle IS NOT NULL AND author_handle != ''
             AND created_at <= now()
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

    for (uri, cid, did, text, created, embeds, author_handle) in rows {
        let display_handle = author_handle
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| "unknown".to_string());

        let (media, embed_info) = match &embeds {
            Some(emb) => normalize::parse_bluesky_embeds(emb, &did),
            None => (vec![], vec![]),
        };

        all_posts.push(FeedPost {
            id: uri.clone(),
            source: "bluesky".to_string(),
            author: AuthorInfo {
                handle: format!("@{}", display_handle),
                display_name: None,
                avatar: None,
            },
            content: text.unwrap_or_default(),
            content_type: if !media.is_empty() {
                "image"
            } else {
                "short"
            }
            .to_string(),
            media,
            embeds: embed_info,
            likes_count: 0,
            shares_count: 0,
            replies_count: 0,
            created_at: created.map(|c| c.to_rfc3339()).unwrap_or_default(),
            url: Some(uri.clone()),
            thread_id: Some(format!("bluesky:{}", uri)),
            start_time: None,
            end_time: None,
            location: None,
            display_name: None,
            action_text: None,
            group_name: None,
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
            author_external_id: Some(did),
        });
    }

    // Mastodon public timeline
    let mastodon_url = "https://mastodon.social/api/v1/timelines/public?limit=20&local=false";
    let mastodon_result = tokio::time::timeout(
        Duration::from_secs(5),
        http.get(mastodon_url)
            .header("Accept", "application/json")
            .send(),
    )
    .await;
    match mastodon_result {
        Ok(Ok(resp)) => {
            if let Ok(statuses) = resp.json::<serde_json::Value>().await {
                if let Some(arr) = statuses.as_array() {
                    for item in arr {
                        if let Some(post) = normalize_mastodon_api_post(item) {
                            all_posts.push(post);
                        }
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
// Fetch helpers (preserved)
// ---------------------------------------------------------------------------

async fn fetch_bluesky_timeline(
    http: &reqwest::Client,
    acct: &crate::db::accounts::LinkedAccountRow,
) -> Result<Vec<FeedPost>, String> {
    let instance = crate::oauth::bluesky::get_pds_url(&acct.metadata);

    if let Some(dpop_hex) = &acct.dpop_private_key {
        if !dpop_hex.is_empty() {
            let dpop_bytes = hex::decode(dpop_hex).map_err(|e| format!("Invalid DPoP key: {}", e))?;
            let client =
                oauth::bluesky::BlueskyApiClient::new(&acct.access_token, &dpop_bytes, &instance)?;
            match client.get_timeline(100, None).await {
                Ok(result) => {
                    let mut posts = Vec::new();
                    if let Some(feed) = result["feed"].as_array() {
                        for item in feed {
                            if let Some(post) = normalize_bluesky_api_post(item) {
                                posts.push(post);
                            }
                        }
                    }
                    return Ok(posts);
                }
                Err(e) => {
                    tracing::error!(
                        "Bluesky DPoP timeline failed: {}; falling back to Bearer auth",
                        e
                    );
                }
            }
        }
    }

    let url = format!("{}/xrpc/app.bsky.feed.getTimeline?limit=100", instance);

    let resp = http
        .get(&url)
        .header(
            "Authorization",
            format!("Bearer {}", acct.access_token),
        )
        .send()
        .await
        .map_err(|e| format!("Bluesky timeline fetch failed: {}", e))?;

    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| format!("Read failed: {}", e))?;
    if !status.is_success() {
        let status_code = status.as_u16();
        let end = text.len().min(300);
        tracing::error!("Bluesky timeline error ({}): {}", status_code, &text[..end]);
        if status_code == 401 || status_code == 403 {
            return Err(
                "Session expired — please re-link your Bluesky account in Settings.".into(),
            );
        }
        return Err(format!("Bluesky timeline error ({}): {}", status_code, text));
    }

    let result: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("JSON parse failed: {} — body: {}", e, text))?;

    let mut posts = Vec::new();
    if let Some(feed) = result["feed"].as_array() {
        for item in feed {
            if let Some(post) = normalize_bluesky_api_post(item) {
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
    let instance = acct.metadata["instance"]
        .as_str()
        .unwrap_or("lemmy.world");
    let jwt = acct.metadata["jwt"]
        .as_str()
        .unwrap_or(&acct.access_token);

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

fn normalize_lemmy_post(item: &serde_json::Value) -> Option<FeedPost> {
    let post = &item["post"];
    let creator = &item["creator"];
    let community = &item["community"];
    let counts = &item["counts"];

    let post_id = post["id"].as_i64().unwrap_or(0);
    let id = format!("lemmy:{}", post_id);
    let ap_id = post["ap_id"].as_str().unwrap_or("");

    let author_handle = creator["name"].as_str().unwrap_or("unknown");
    let author_display = creator["display_name"]
        .as_str()
        .unwrap_or(author_handle);
    let author_avatar = creator["avatar"].as_str().map(|s| s.to_string());

    let community_name = community["name"].as_str().unwrap_or("unknown");
    let community_actor_id = community["actor_id"].as_str().unwrap_or("");

    let title = post["name"].as_str().unwrap_or("");
    let body = post["body"].as_str().unwrap_or("");
    let content = format!(
        "{}\nPosted by @{} in c/{}\n{}",
        title,
        author_handle,
        community_name,
        strip_html(body)
    )
    .trim()
    .to_string();
    if content.is_empty() {
        return None;
    }

    let created_at = post["published"]
        .as_str()
        .or_else(|| post["updated"].as_str())
        .unwrap_or("");
    let url = post["ap_id"]
        .as_str()
        .or_else(|| post["url"].as_str())
        .map(|s| s.to_string());

    let instance_base = ap_id
        .split("/c/")
        .next()
        .or_else(|| ap_id.split("/post/").next())
        .unwrap_or("");

    let likes = counts["score"]
        .as_u64()
        .or_else(|| counts["upvotes"].as_u64())
        .unwrap_or(0) as u32;
    let replies = counts["comments"].as_u64().unwrap_or(0) as u32;

    use regex::Regex;
    use std::sync::LazyLock;
    static IMG_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"!\[([^\]]*)\]\(([^)]+)\)").unwrap());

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

    let mut embeds = Vec::new();
    if let Some(embed_url) = post["url"].as_str() {
        if !embed_url.is_empty() && embed_url != ap_id {
            embeds.push(EmbedInfo {
                kind: if embed_url.contains("youtube") || embed_url.contains("youtu.be") {
                    "youtube".into()
                } else {
                    "link".into()
                },
                url: embed_url.to_string(),
                title: post["embed_title"].as_str().map(|s| s.to_string()),
                description: post["embed_description"]
                    .as_str()
                    .map(|s| s.to_string()),
                thumbnail: post["thumbnail_url"].as_str().map(|s| s.to_string()),
            });
        }
    }
    if let Some(video_url) = post["embed_video_url"].as_str() {
        if !video_url.is_empty() {
            embeds.push(EmbedInfo {
                kind: "video".into(),
                url: video_url.to_string(),
                title: post["embed_title"].as_str().map(|s| s.to_string()),
                description: post["embed_description"]
                    .as_str()
                    .map(|s| s.to_string()),
                thumbnail: post["thumbnail_url"].as_str().map(|s| s.to_string()),
            });
        }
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
        thread_id: Some(format!(
            "lemmy|{}|{}|{}",
            post_id, community_name, community_actor_id
        )),
        start_time: None,
        end_time: None,
        location: None,
        display_name: None,
        action_text: None,
        group_name: None,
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

// ---------------------------------------------------------------------------
// AppView search
// ---------------------------------------------------------------------------
async fn appview_search(
    pool: &sqlx::PgPool,
    query: &str,
    limit: i64,
    cursor: Option<(&str, &str)>,
) -> Vec<FeedPost> {
    let escaped = query.replace('\\', "\\\\").replace('\'', "''").replace('%', "\\%").replace('_', "\\_");
    let hashtag_pattern = format!("(^|\\s)#{}(\\s|$)", escaped);

    let rows = if let Some((ca, uri)) = cursor {
        sqlx::query_as::<
            _,
            (
                String,
                String,
                String,
                Option<String>,
                Option<chrono::DateTime<chrono::Utc>>,
                Option<serde_json::Value>,
                Option<serde_json::Value>,
                Option<String>,
            ),
        >(
            r#"SELECT uri, cid, author_did, text, created_at, embeds, labels, author_handle
               FROM appview_posts
               WHERE text ~* $1 AND text IS NOT NULL AND text != ''
                 AND reply_parent IS NULL
                 AND author_handle IS NOT NULL AND author_handle != ''
                 AND created_at <= now()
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
        sqlx::query_as::<
            _,
            (
                String,
                String,
                String,
                Option<String>,
                Option<chrono::DateTime<chrono::Utc>>,
                Option<serde_json::Value>,
                Option<serde_json::Value>,
                Option<String>,
            ),
        >(
            r#"SELECT uri, cid, author_did, text, created_at, embeds, labels, author_handle
               FROM appview_posts
               WHERE text ~* $1 AND text IS NOT NULL AND text != ''
                 AND reply_parent IS NULL
                 AND author_handle IS NOT NULL AND author_handle != ''
                 AND created_at <= now()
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

    // NSFW text filtering in Rust
    const NSFW_TAGS: &[&str] = &[
        "#nsfw", "#porn", "#adultcontent", "#sexual", "#nude", "#lewd", "#18plus", "#xxx",
        "#boobs", "#nipples", "#pussy", "#dick", "#anal", "#cum", "#gayporn", "#furrynsfw",
        "#rule34", "#onlyfans",
        "#gay", "#sex", "#erotica", "#mature", "#explicit", "#horny", "#fetish", "#kink",
        "#nsfwcontent", "#adult", "#xxxcontent", "#hardcore", "#nsfwart", "#bdsm",
        "#sexy", "#nsfwpost", "#nsfwpic", "#afterdark", "#pornhub",
        "#naked", "#nudist",
    ];
    let rows: Vec<_> = rows
        .into_iter()
        .filter(|row| {
            let text = &row.3;
            if let Some(t) = text {
                let lower = t.to_lowercase();
                !NSFW_TAGS.iter().any(|tag| lower.contains(tag))
            } else {
                false
            }
        })
        .collect();

    let handle_map: std::collections::HashMap<String, String> = std::collections::HashMap::new();

    rows.into_iter()
        .filter_map(
            |(uri, cid, did, text, created, embeds, _labels, author_handle)| {
                let display_handle = author_handle
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .or_else(|| handle_map.get(&did).map(|s| s.clone()))
                    .unwrap_or_else(|| "unknown".to_string());

                let (media, embed_info) = match &embeds {
                    Some(emb) => normalize::parse_bluesky_embeds(emb, &did),
                    None => (vec![], vec![]),
                };

                Some(FeedPost {
                    id: uri.clone(),
                    source: "bluesky".to_string(),
                    author: AuthorInfo {
                        handle: format!("@{}", display_handle),
                        display_name: None,
                        avatar: None,
                    },
                    content: text.unwrap_or_default(),
                    content_type: if !media.is_empty() {
                        "image"
                    } else {
                        "short"
                    }
                    .to_string(),
                    media,
                    embeds: embed_info,
                    likes_count: 0,
                    shares_count: 0,
                    replies_count: 0,
                    created_at: created.map(|c| c.to_rfc3339()).unwrap_or_default(),
                    url: Some(uri.clone()),
                    thread_id: Some(format!("bluesky:{}", uri)),
                    start_time: None,
                    end_time: None,
                    location: None,
                    display_name: None,
                    action_text: None,
                    group_name: None,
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
                    author_external_id: Some(did),
                })
            },
        )
        .collect()
}

async fn appview_author_feed(pool: &sqlx::PgPool, did: &str, limit: i64) -> Vec<FeedPost> {
    let rows = sqlx::query_as::<
        _,
        (
            String,
            String,
            Option<String>,
            Option<chrono::DateTime<chrono::Utc>>,
            Option<serde_json::Value>,
            Option<String>,
        ),
    >(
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

    rows.into_iter()
        .filter_map(|(uri, cid, text, created, embeds, author_handle)| {
            let display_handle = author_handle
                .as_deref()
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| did.to_string());

            let (media, embed_info) = match &embeds {
                Some(emb) => normalize::parse_bluesky_embeds(emb, did),
                None => (vec![], vec![]),
            };

            Some(FeedPost {
                id: uri.clone(),
                source: "bluesky".to_string(),
                author: AuthorInfo {
                    handle: format!("@{}", display_handle),
                    display_name: None,
                    avatar: None,
                },
                content: text.unwrap_or_default(),
                content_type: if !media.is_empty() {
                    "image"
                } else {
                    "short"
                }
                .to_string(),
                media,
                embeds: embed_info,
                likes_count: 0,
                shares_count: 0,
                replies_count: 0,
                created_at: created.map(|c| c.to_rfc3339()).unwrap_or_default(),
                url: Some(uri.clone()),
                thread_id: Some(format!("bluesky:{}", uri)),
                start_time: None,
                end_time: None,
                location: None,
                display_name: None,
                action_text: None,
                group_name: None,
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
            })
        })
        .collect()
}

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

    let url = format!(
        "{}/api/v3/post/list?community_name={}&sort=New&limit={}",
        base,
        urlencoding::encode(&community_name),
        limit
    );
    let resp = match http.get(&url).send().await {
        Ok(r) => r,
        Err(_) => return vec![],
    };
    let data: serde_json::Value = match resp.json().await {
        Ok(d) => d,
        Err(_) => return vec![],
    };

    let posts = data["posts"].as_array().cloned().unwrap_or_default();
    posts
        .into_iter()
        .filter_map(|p| {
            let post = &p["post"];
            let name = post["name"].as_str().unwrap_or("").to_string();
            let body = post["body"].as_str().unwrap_or("").to_string();
            let content = if body.is_empty() {
                format!("{}\n", name)
            } else {
                format!("{}\n\n{}", name, body)
            };
            if content.trim().is_empty() {
                return None;
            }

            let creator = &p["creator"];
            let handle = creator["name"].as_str().unwrap_or("unknown").to_string();
            let display = creator["display_name"]
                .as_str()
                .or(creator["title"].as_str())
                .unwrap_or(&handle)
                .to_string();
            let avatar = creator["avatar"].as_str().map(|s| s.to_string());

            let url = post["ap_id"].as_str().unwrap_or("").to_string();
            let created = post["published"]
                .as_str()
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                .map(|dt| dt.with_timezone(&chrono::Utc))
                .unwrap_or_else(chrono::Utc::now);

            let mut media = vec![];
            if let Some(img_url) = post["url"].as_str() {
                let lower = img_url.to_lowercase();
                if lower.ends_with(".jpg")
                    || lower.ends_with(".png")
                    || lower.ends_with(".gif")
                    || lower.ends_with(".webp")
                    || lower.ends_with(".jpeg")
                {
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
            let community_title = community["title"]
                .as_str()
                .unwrap_or(&community_name)
                .to_string();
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
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Post comments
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
        .await
        .map_err(AppError::Database)?;

    match query.source.as_str() {
        "bluesky" => {
            let at_uri = query.post_id.trim_start_matches("bluesky:");
            let encoded: String =
                url::form_urlencoded::byte_serialize(at_uri.as_bytes()).collect();
            let url = format!(
                "https://public.api.bsky.app/xrpc/app.bsky.feed.getPostThread?uri={}",
                encoded
            );

            let http = reqwest::Client::new();
            let resp = http
                .get(&url)
                .send()
                .await
                .map_err(|e| AppError::Internal(format!("Failed to fetch Bluesky comments: {}", e)))?;
            let status = resp.status();
            let text = resp.text().await.map_err(|e| {
                AppError::Internal(format!("Failed to read response: {}", e))
            })?;
            if !status.is_success() {
                return Err(AppError::Internal(format!(
                    "Bluesky API error ({}): {}",
                    status.as_u16(),
                    &text[..text.len().min(300)]
                )));
            }
            let result: serde_json::Value = serde_json::from_str(&text)
                .map_err(|e| AppError::Internal(format!("JSON parse failed: {}", e)))?;

            let mut comments = Vec::new();
            if let Some(replies) = result["thread"]["replies"].as_array() {
                for reply in replies {
                    let post = &reply["post"];
                    let uri = post["uri"].as_str().unwrap_or("").to_string();
                    if uri.is_empty() {
                        continue;
                    }
                    comments.push(CommentItem {
                        id: uri,
                        author_handle: post["author"]["handle"]
                            .as_str()
                            .unwrap_or("unknown")
                            .to_string(),
                        author_avatar: post["author"]["avatar"]
                            .as_str()
                            .map(|s| s.to_string()),
                        content: post["record"]["text"]
                            .as_str()
                            .unwrap_or("")
                            .to_string(),
                        created_at: post["record"]["createdAt"]
                            .as_str()
                            .unwrap_or("")
                            .to_string(),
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
            let instance = mastodon_acct.metadata["instance"]
                .as_str()
                .unwrap_or("mastodon.social");
            let status_id = query.post_id.trim_start_matches("mastodon:");
            let url = format!(
                "https://{}/api/v1/statuses/{}/context",
                instance, status_id
            );

            let http = reqwest::Client::new();
            let resp = http
                .get(&url)
                .send()
                .await
                .map_err(|e| {
                    AppError::Internal(format!("Failed to fetch Mastodon comments: {}", e))
                })?;
            let status = resp.status();
            let text = resp.text().await.map_err(|e| {
                AppError::Internal(format!("Failed to read response: {}", e))
            })?;
            if !status.is_success() {
                return Err(AppError::Internal(format!(
                    "Mastodon API error ({}): {}",
                    status.as_u16(),
                    &text[..text.len().min(300)]
                )));
            }
            let result: serde_json::Value = serde_json::from_str(&text)
                .map_err(|e| AppError::Internal(format!("JSON parse failed: {}", e)))?;

            let mut comments = Vec::new();
            if let Some(descendants) = result["descendants"].as_array() {
                for c in descendants {
                    let id = c["id"].as_str().unwrap_or("").to_string();
                    if id.is_empty() {
                        continue;
                    }
                    comments.push(CommentItem {
                        id,
                        author_handle: c["account"]["acct"]
                            .as_str()
                            .unwrap_or("unknown")
                            .to_string(),
                        author_avatar: c["account"]["avatar"]
                            .as_str()
                            .map(|s| s.to_string()),
                        content: strip_html(c["content"].as_str().unwrap_or("")),
                        created_at: c["created_at"]
                            .as_str()
                            .unwrap_or("")
                            .to_string(),
                        parent_id: c["in_reply_to_id"]
                            .as_str()
                            .map(|s| s.to_string()),
                        likes_count: c["favourites_count"].as_u64().unwrap_or(0) as u32,
                    });
                }
            }
            Ok(Json(comments))
        }
        "lemmy" => {
            let lemmy_acct = accounts
                .iter()
                .find(|a| a.provider == "lemmy")
                .ok_or_else(|| AppError::NotFound("No Lemmy account linked".into()))?;

            let instance = lemmy_acct.metadata["instance"]
                .as_str()
                .unwrap_or("lemmy.world");
            let jwt = lemmy_acct.metadata["jwt"]
                .as_str()
                .unwrap_or(&lemmy_acct.access_token);

            let numeric_id: i64 = query
                .post_id
                .trim_start_matches("lemmy:")
                .parse()
                .map_err(|_| AppError::BadRequest("Invalid post ID".into()))?;

            let http = reqwest::Client::new();
            let result = oauth::lemmy::get_post_comments(&http, instance, jwt, numeric_id)
                .await
                .map_err(|e| AppError::Internal(format!("Failed to fetch comments: {}", e)))?;

            let mut comments = Vec::new();
            if let Some(arr) = result["comments"].as_array() {
                for c in arr {
                    let comment = &c["comment"];
                    let creator = &c["creator"];
                    let counts = &c["counts"];
                    let cid = comment["id"]
                        .as_i64()
                        .map(|i| i.to_string())
                        .unwrap_or_default();
                    if cid.is_empty() {
                        continue;
                    }
                    comments.push(CommentItem {
                        id: cid,
                        author_handle: creator["name"]
                            .as_str()
                            .unwrap_or("unknown")
                            .to_string(),
                        author_avatar: creator["avatar"].as_str().map(|s| s.to_string()),
                        content: strip_html(comment["content"].as_str().unwrap_or("")),
                        created_at: comment["published"]
                            .as_str()
                            .unwrap_or("")
                            .to_string(),
                        parent_id: comment["parent_id"].as_i64().map(|i| i.to_string()),
                        likes_count: counts["score"].as_u64().unwrap_or(0) as u32,
                    });
                }
            }

            Ok(Json(comments))
        }
        _ => Ok(Json(vec![])),
    }
}

// ---------------------------------------------------------------------------
// Create reply (POST /api/feed/comments)
// ---------------------------------------------------------------------------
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
        .await
        .map_err(AppError::Database)?;

    match req.source.as_str() {
        "bluesky" => {
            let acct = accounts
                .iter()
                .find(|a| a.provider == "bluesky")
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
            let resp = http
                .post(&url)
                .header(
                    "Authorization",
                    format!("Bearer {}", acct.access_token),
                )
                .header("Content-Type", "application/json")
                .json(&body)
                .send()
                .await
                .map_err(|e| {
                    AppError::Internal(format!("Failed to post Bluesky reply: {}", e))
                })?;

            let status = resp.status();
            let text = resp
                .text()
                .await
                .map_err(|e| AppError::Internal(format!("Read failed: {}", e)))?;
            if !status.is_success() {
                return Err(AppError::Internal(format!(
                    "Bluesky reply failed ({}): {}",
                    status.as_u16(),
                    &text[..text.len().min(300)]
                )));
            }

            Ok(Json(
                serde_json::json!({ "ok": true, "source": "bluesky", "uri": text }),
            ))
        }
        "mastodon" => {
            let acct = accounts
                .iter()
                .find(|a| a.provider == "mastodon")
                .ok_or_else(|| AppError::NotFound("No Mastodon account linked".into()))?;
            let instance = acct.metadata["instance"]
                .as_str()
                .unwrap_or("mastodon.social");
            let client =
                oauth::mastodon::MastodonApiClient::new(&acct.access_token, instance);

            let status_id = req.post_id.trim_start_matches("mastodon:");
            let in_reply_to_id = req.parent_reply_id.as_deref().unwrap_or(status_id);

            let body = serde_json::json!({
                "status": req.content,
                "in_reply_to_id": in_reply_to_id,
                "visibility": "public",
            });

            let result = client
                .post_json("/api/v1/statuses", &body)
                .await
                .map_err(|e| {
                    AppError::Internal(format!("Failed to post Mastodon reply: {}", e))
                })?;

            Ok(Json(
                serde_json::json!({ "ok": true, "source": "mastodon", "id": result["id"] }),
            ))
        }
        _ => Err(AppError::BadRequest(format!(
            "Unsupported source: {}",
            req.source
        ))),
    }
}

// ---------------------------------------------------------------------------
// Post reactions
// ---------------------------------------------------------------------------
const POSITIVE_REACTIONS: &[&str] = &["❤️", "\u{2764}", "♥", "👍", "🔥", "😄", "😂", "😮"];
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
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await
        .map_err(AppError::Database)?;

    let is_negative = NEGATIVE_REACTIONS.contains(&req.reaction.as_str());

    let existing = crate::db::reactions::ReactionRow::find(&state.db, &req.post_id, user_id)
        .await
        .ok()
        .flatten();

    if let Some(ref row) = existing {
        if row.emoji == req.reaction {
            perform_platform_unreact(
                req.source.as_str(),
                &state.db,
                &accounts,
                &req.post_id,
                is_negative,
                req.url.as_deref(),
                user_id,
            )
            .await;
            if let Err(e) =
                crate::db::reactions::ReactionRow::delete(&state.db, &req.post_id, user_id).await
            {
                tracing::info!("[REACTION] Failed to delete reaction: {}", e);
            }
        } else {
            let result = perform_platform_react(
                req.source.as_str(),
                &state.db,
                &accounts,
                &req.post_id,
                is_negative,
                req.url.as_deref(),
                user_id,
                req.cid.as_deref(),
            )
            .await;
            if let Err(e) = crate::db::reactions::ReactionRow::upsert(
                &state.db,
                &req.post_id,
                user_id,
                &req.reaction,
            )
            .await
            {
                tracing::info!("[REACTION] Failed to upsert reaction: {}", e);
            }
            if let Some(rkey) = result {
                let _ = crate::db::reactions::update_metadata(
                    &state.db,
                    user_id,
                    &req.post_id,
                    "bluesky",
                    serde_json::json!({"bluesky_like_rkey": rkey}),
                )
                .await;
            }
        }
    } else {
        let result = perform_platform_react(
            req.source.as_str(),
            &state.db,
            &accounts,
            &req.post_id,
            is_negative,
            req.url.as_deref(),
            user_id,
            req.cid.as_deref(),
        )
        .await;
        if let Err(e) = crate::db::reactions::ReactionRow::upsert(
            &state.db,
            &req.post_id,
            user_id,
            &req.reaction,
        )
        .await
        {
            tracing::info!("[REACTION] Failed to upsert reaction: {}", e);
        }
        if let Some(rkey) = result {
            let _ = crate::db::reactions::update_metadata(
                &state.db,
                user_id,
                &req.post_id,
                "bluesky",
                serde_json::json!({"bluesky_like_rkey": rkey}),
            )
            .await;
        }
    }

    let post_ids = vec![req.post_id.clone()];
    let counts = crate::db::reactions::ReactionRow::counts_for_posts(&state.db, &post_ids)
        .await
        .unwrap_or_default();
    let user_reactions =
        crate::db::reactions::ReactionRow::user_reactions_for_posts(
            &state.db,
            &post_ids,
            user_id,
        )
        .await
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
                    match oauth::bluesky::like_post(
                        &http, &pds, &acct.access_token, did, post_id, cid.unwrap_or(""),
                    )
                    .await
                    {
                        Ok(rkey) => {
                            tracing::info!("[REACTION] Bluesky like OK: {}", post_id);
                            return Some(rkey);
                        }
                        Err(e) => tracing::warn!("Bluesky like FAILED: {} — {}", post_id, e),
                    }
                }
            }
        }
        "mastodon" | "pixelfed" => {
            if let Some(acct) = accounts.iter().find(|a| a.provider == "mastodon") {
                let instance = acct.metadata["instance"]
                    .as_str()
                    .unwrap_or("mastodon.social");
                let client =
                    oauth::mastodon::MastodonApiClient::new(&acct.access_token, instance);
                let status_id = post_id.trim_start_matches("mastodon:");
                let result = if is_negative {
                    client.unfavourite(status_id).await
                } else {
                    client.favourite(status_id).await
                };
                match result {
                    Ok(_) => tracing::info!("Mastodon like OK: {status_id}"),
                    Err(e) => {
                        tracing::warn!("Mastodon like FAILED ({e}), trying to resolve via URL");
                        if let Some(url) = status_url {
                            match client.resolve_status_id(url).await {
                                Ok(local_id) => {
                                    let _ = if is_negative {
                                        client.unfavourite(&local_id).await
                                    } else {
                                        client.favourite(&local_id).await
                                    };
                                }
                                Err(e2) => tracing::warn!("Status resolve failed: {e2}"),
                            }
                        }
                    }
                }
            }
        }
        "lemmy" => {
            if let Some(acct) = accounts.iter().find(|a| a.provider == "lemmy") {
                let instance = acct.metadata["instance"]
                    .as_str()
                    .unwrap_or("lemmy.world");
                let jwt = acct.metadata["jwt"]
                    .as_str()
                    .unwrap_or(&acct.access_token);
                let http = reqwest::Client::new();
                if let Ok(numeric_id) = post_id.trim_start_matches("lemmy:").parse::<i64>() {
                    let score: i32 = if is_negative { -1 } else { 1 };
                    let _ = oauth::lemmy::vote_post(&http, instance, jwt, numeric_id, score).await;
                }
            }
        }
        _ => tracing::warn!("Unknown source: {source}"),
    }
    None
}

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
                if let Ok(Some(reaction)) =
                    crate::db::reactions::ReactionRow::find_by_user_post_platform(
                        db, user_id, post_id, "bluesky",
                    )
                    .await
                {
                    if let Some(rkey) = reaction.metadata["bluesky_like_rkey"].as_str() {
                        let http = reqwest::Client::new();
                        if let Err(e) =
                            oauth::bluesky::delete_like(&http, &pds, &acct.access_token, did, rkey)
                                .await
                        {
                            tracing::warn!("Bluesky unlike FAILED: {} — {}", post_id, e);
                        } else {
                            tracing::info!("[REACTION] Bluesky unlike OK: {}", post_id);
                        }
                    }
                }
            }
        }
        "mastodon" | "pixelfed" => {
            if let Some(acct) = accounts.iter().find(|a| a.provider == "mastodon") {
                let instance = acct.metadata["instance"]
                    .as_str()
                    .unwrap_or("mastodon.social");
                let client =
                    oauth::mastodon::MastodonApiClient::new(&acct.access_token, instance);
                let status_id = post_id.trim_start_matches("mastodon:");
                if let Err(e) = client.unfavourite(status_id).await {
                    tracing::warn!("Mastodon unlike FAILED: {}", e);
                }
            }
        }
        "lemmy" => {
            if let Some(acct) = accounts.iter().find(|a| a.provider == "lemmy") {
                let instance = acct.metadata["instance"]
                    .as_str()
                    .unwrap_or("lemmy.world");
                let jwt = acct.metadata["jwt"]
                    .as_str()
                    .unwrap_or(&acct.access_token);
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
// Follow/unfollow
// ---------------------------------------------------------------------------
#[derive(Deserialize)]
struct FeedFollowReq {
    handle: String,
    source: String,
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
        let accounts =
            crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "mastodon")
                .await
                .map_err(AppError::Database)?;
        let account = accounts
            .first()
            .ok_or_else(|| AppError::NotFound("No Mastodon account linked".into()))?;
        let instance = account
            .metadata
            .get("instance")
            .and_then(|v| v.as_str())
            .unwrap_or("https://mastodon.social");
        let instance = if instance.starts_with("http") {
            instance.to_string()
        } else {
            format!("https://{}", instance)
        };

        let client = oauth::mastodon::MastodonApiClient::new(&account.access_token, &instance);

        let search_result = client
            .search_accounts(handle, 1)
            .await
            .map_err(|e| AppError::Internal(format!("Mastodon search failed: {}", e)))?;
        let target_id = search_result
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|a| a["id"].as_str())
            .ok_or_else(|| {
                AppError::NotFound(format!("Could not find Mastodon user: {}", handle))
            })?;

        let (following, requested) = client
            .follow_account(target_id)
            .await
            .map_err(|e| AppError::Internal(format!("Mastodon follow failed: {}", e)))?;

        let status = if requested {
            "pending"
        } else if following {
            "following"
        } else {
            "none"
        };
        Ok(Json(serde_json::json!({ "status": status })))
    } else if source.starts_with("bluesky") {
        let accounts =
            crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "bluesky")
                .await
                .map_err(AppError::Database)?;
        let account = accounts
            .first()
            .ok_or_else(|| AppError::NotFound("No Bluesky account linked".into()))?;

        let pds_url = crate::oauth::bluesky::get_pds_url(&account.metadata);
        let did = account.metadata["did"].as_str().unwrap_or(&account.external_id);

        let subject_did = oauth::bluesky::resolve_handle(&http, handle)
            .await
            .map_err(|e| AppError::Internal(format!("Bluesky resolve failed: {}", e)))?;

        let rkey = oauth::bluesky::follow_user(
            &http,
            &pds_url,
            &account.access_token,
            did,
            &subject_did,
        )
        .await
        .map_err(|e| AppError::Internal(format!("Bluesky follow failed: {}", e)))?;

        tracing::info!("[FOLLOW] Bluesky follow created: rkey={}", rkey);
        Ok(Json(serde_json::json!({ "status": "following" })))
    } else if source.starts_with("lemmy") {
        let accounts =
            crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "lemmy")
                .await
                .map_err(AppError::Database)?;
        let account = accounts
            .first()
            .ok_or_else(|| AppError::NotFound("No Lemmy account linked".into()))?;
        let instance = account.metadata["instance"]
            .as_str()
            .unwrap_or("lemmy.world");
        let jwt = account.metadata["jwt"]
            .as_str()
            .unwrap_or(&account.access_token);

        let community_id =
            oauth::lemmy::resolve_community_id(&http, instance, jwt, handle)
                .await
                .map_err(|e| {
                    AppError::Internal(format!("Lemmy resolve community failed: {}", e))
                })?;

        oauth::lemmy::follow_community(&http, instance, jwt, community_id, true)
            .await
            .map_err(|e| AppError::Internal(format!("Lemmy follow failed: {}", e)))?;

        Ok(Json(serde_json::json!({ "status": "following" })))
    } else {
        let username = handle.split('@').next().unwrap_or(handle);
        let target: Option<db::users::UserRow> =
            db::users::UserRow::find_by_username(&state.db, username).await?;
        let target = target
            .ok_or_else(|| AppError::NotFound(format!("User {} not found", handle)))?;
        let target_actor_url =
            format!("https://{}/@{}", state.config.domain, target.username);
        db::follows::FollowRow::create(&state.db, user_id, &target_actor_url, "native", None)
            .await?;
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
        let accounts =
            crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "mastodon")
                .await
                .map_err(AppError::Database)?;
        let account = accounts
            .first()
            .ok_or_else(|| AppError::NotFound("No Mastodon account linked".into()))?;
        let instance = account
            .metadata
            .get("instance")
            .and_then(|v| v.as_str())
            .unwrap_or("https://mastodon.social");
        let instance = if instance.starts_with("http") {
            instance.to_string()
        } else {
            format!("https://{}", instance)
        };

        let client = oauth::mastodon::MastodonApiClient::new(&account.access_token, &instance);

        let search_result = client
            .search_accounts(handle, 1)
            .await
            .map_err(|e| AppError::Internal(format!("Mastodon search failed: {}", e)))?;
        let target_id = search_result
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|a| a["id"].as_str())
            .ok_or_else(|| {
                AppError::NotFound(format!("Could not find Mastodon user: {}", handle))
            })?;

        client
            .unfollow_account(target_id)
            .await
            .map_err(|e| AppError::Internal(format!("Mastodon unfollow failed: {}", e)))?;

        Ok(Json(serde_json::json!({ "status": "none" })))
    } else if source.starts_with("bluesky") {
        let accounts =
            crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "bluesky")
                .await
                .map_err(AppError::Database)?;
        let account = accounts
            .first()
            .ok_or_else(|| AppError::NotFound("No Bluesky account linked".into()))?;

        let pds_url = crate::oauth::bluesky::get_pds_url(&account.metadata);
        let did = account.metadata["did"].as_str().unwrap_or(&account.external_id);

        let subject_did = oauth::bluesky::resolve_handle(&http, handle)
            .await
            .map_err(|e| AppError::Internal(format!("Bluesky resolve failed: {}", e)))?;

        let followed_dids =
            oauth::bluesky::get_viewer_follows(&http, &account.access_token, &pds_url)
                .await
                .map_err(|e| {
                    AppError::Internal(format!("Bluesky getFollows failed: {}", e))
                })?;

        if !followed_dids.contains(&subject_did) {
            return Ok(Json(serde_json::json!({ "status": "none" })));
        }

        let list_url = format!(
            "{}/xrpc/com.atproto.repo.listRecords?repo={}&collection=app.bsky.graph.follow&limit=100",
            pds_url,
            urlencoding::encode(did)
        );
        let list_resp = http
            .get(&list_url)
            .header(
                "Authorization",
                format!("Bearer {}", account.access_token),
            )
            .send()
            .await
            .map_err(|e| {
                AppError::Internal(format!("Bluesky listRecords failed: {}", e))
            })?;
        let list_json: serde_json::Value = list_resp.json().await.map_err(|e| {
            AppError::Internal(format!("Bluesky listRecords parse failed: {}", e))
        })?;

        let follow_rkey = list_json["records"]
            .as_array()
            .and_then(|records| {
                records.iter().find_map(|r| {
                    let record_subject = r["value"]["subject"].as_str()?;
                    if record_subject == subject_did {
                        r["uri"]
                            .as_str()
                            .and_then(|uri| uri.rsplit('/').next())
                            .map(|s| s.to_string())
                    } else {
                        None
                    }
                })
            })
            .ok_or_else(|| AppError::NotFound("Follow record not found".into()))?;

        oauth::bluesky::unfollow_user(
            &http,
            &pds_url,
            &account.access_token,
            did,
            &follow_rkey,
        )
        .await
        .map_err(|e| AppError::Internal(format!("Bluesky unfollow failed: {}", e)))?;

        Ok(Json(serde_json::json!({ "status": "none" })))
    } else if source.starts_with("lemmy") {
        let accounts =
            crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "lemmy")
                .await
                .map_err(AppError::Database)?;
        let account = accounts
            .first()
            .ok_or_else(|| AppError::NotFound("No Lemmy account linked".into()))?;
        let instance = account.metadata["instance"]
            .as_str()
            .unwrap_or("lemmy.world");
        let jwt = account.metadata["jwt"]
            .as_str()
            .unwrap_or(&account.access_token);

        let community_id =
            oauth::lemmy::resolve_community_id(&http, instance, jwt, handle)
                .await
                .map_err(|e| {
                    AppError::Internal(format!("Lemmy resolve community failed: {}", e))
                })?;

        oauth::lemmy::follow_community(&http, instance, jwt, community_id, false)
            .await
            .map_err(|e| AppError::Internal(format!("Lemmy unfollow failed: {}", e)))?;

        Ok(Json(serde_json::json!({ "status": "none" })))
    } else {
        let username = handle.split('@').next().unwrap_or(handle);
        let target: Option<db::users::UserRow> =
            db::users::UserRow::find_by_username(&state.db, username).await?;
        let target = target
            .ok_or_else(|| AppError::NotFound(format!("User {} not found", handle)))?;
        let target_actor_url =
            format!("https://{}/@{}", state.config.domain, target.username);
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

    let actor_url = if source.starts_with("mastodon") {
        let instance = handle.split('@').nth(1).unwrap_or("mastodon.social");
        let username = handle.split('@').next().unwrap_or(handle);
        format!("https://{}/@{}", instance, username)
    } else if source.starts_with("bluesky") {
        format!("https://bsky.app/profile/{}", handle)
    } else {
        format!(
            "https://{}/@{}",
            state.config.domain,
            handle.split('@').next().unwrap_or(handle)
        )
    };

    let existing: Option<db::follows::FollowRow> =
        db::follows::FollowRow::find_by_follower_and_actor(&state.db, user_id, &actor_url)
            .await?;
    let following = existing.is_some();

    Ok(Json(serde_json::json!({ "following": following })))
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

    let mut bsky_handles: Vec<String> = Vec::new();
    for (_, actor, _, _, platform) in &rows {
        let plat = platform.as_deref().unwrap_or("");
        if plat == "bluesky" || actor.contains("bsky.app/profile/") {
            if let Some(handle) = actor.split("/profile/").last() {
                bsky_handles.push(handle.to_string());
            }
        }
    }

    let mut avatar_map: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();
    for chunk in bsky_handles.chunks(25) {
        let url = format!(
            "https://public.api.bsky.app/xrpc/app.bsky.actor.getProfiles?{}",
            chunk
                .iter()
                .map(|h| format!("actors={}", h))
                .collect::<Vec<_>>()
                .join("&")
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

    let follows: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|(id, actor, label, status, platform)| {
            let plat = platform.as_deref().unwrap_or("");
            let avatar = if plat == "bluesky" || actor.contains("bsky.app/profile/") {
                actor
                    .split("/profile/")
                    .last()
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
        })
        .collect();

    Ok(Json(serde_json::json!({ "follows": follows })))
}

/// GET /api/feed/search-communities?q=query — search Lemmy communities
async fn search_communities(
    State(_state): State<AppState>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, AppError> {
    let q = params.get("q").map(|s| s.as_str()).unwrap_or("");
    if q.len() < 2 {
        return Ok(Json(serde_json::json!({ "communities": [] })));
    }

    let http = reqwest::Client::new();
    let url = format!(
        "https://lemmy.world/api/v3/search?q={}&&type_=Communities&sort=TopAll&limit=10",
        urlencoding::encode(q)
    );
    let resp = http
        .get(&url)
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("Lemmy search error: {e}")))?;
    let data: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("JSON error: {e}")))?;

    let communities = data["communities"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut grouped: std::collections::HashMap<String, Vec<serde_json::Value>> =
        std::collections::HashMap::new();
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
    let results: Vec<serde_json::Value> = grouped
        .into_iter()
        .map(|(name, entries)| {
            if entries.len() == 1 {
                entries.into_iter().next().unwrap()
            } else {
                let instances: Vec<String> = entries
                    .iter()
                    .filter_map(|e| e["instance"].as_str().map(|s| s.to_string()))
                    .collect();
                serde_json::json!({
                    "label": name,
                    "source_id": entries[0]["source_id"].as_str().unwrap_or(""),
                    "description": format!("Available on: {}", instances.join(", ")),
                })
            }
        })
        .collect();

    Ok(Json(serde_json::json!({ "communities": results })))
}

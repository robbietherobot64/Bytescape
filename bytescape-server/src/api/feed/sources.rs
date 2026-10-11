//! Source fetchers for the combined feed.
//!
//! Each fetcher returns a Vec<FeedPost> for a single source.

use super::normalize;
use super::paginate::Cursor;
use super::sort::SortMode;
use super::FeedPost;

/// Fetch posts from AppView DB by followed accounts.
/// Uses the author_did index for fast lookup.
pub async fn fetch_appview_follows(
    db: &sqlx::PgPool,
    followed_dids: &[String],
    sort: SortMode,
    cursor: &Option<Cursor>,
    limit: i64,
) -> Result<Vec<FeedPost>, crate::error::AppError> {
    if followed_dids.is_empty() {
        return Ok(Vec::new());
    }

    let order_clause = sort.order_by();
    let time_filter = sort.time_filter();

    let sql = format!(
        r#"SELECT uri, cid, author_did, text, created_at, embeds, author_handle,
                   like_count, repost_count, reply_count
            FROM appview_posts
            WHERE author_did = ANY($1::text[])
              AND reply_parent IS NULL
              AND text IS NOT NULL AND text != ''
              AND author_handle IS NOT NULL AND author_handle != ''
              AND created_at <= now()
              {}
              {}
            ORDER BY {}
            LIMIT $2"#,
        time_filter,
        cursor
            .as_ref()
            .map(|c| c.sql_condition())
            .unwrap_or_default(),
        order_clause
    );

    let rows: Vec<(
        String,
        String,
        String,
        Option<String>,
        Option<chrono::DateTime<chrono::Utc>>,
        Option<serde_json::Value>,
        Option<String>,
        Option<i32>,
        Option<i32>,
        Option<i32>,
    )> = sqlx::query_as(&sql)
        .bind(followed_dids)
        .bind(limit)
        .fetch_all(db)
        .await
        .map_err(|e| {
            tracing::error!("[FEED] fetch_appview_follows error: {}", e);
            crate::error::AppError::Database(e)
        })?;

    let posts: Vec<FeedPost> = rows
        .into_iter()
        .filter_map(|(uri, cid, did, text, created, embeds, handle, likes, reposts, replies)| {
            normalize::normalize_appview_post(
                uri,
                cid,
                did,
                handle,
                text,
                created,
                embeds,
                likes.unwrap_or(0),
                reposts.unwrap_or(0),
                replies.unwrap_or(0),
            )
        })
        .collect();

    Ok(posts)
}

/// Fetch recent AppView posts (fallback when follows don't return enough).
/// MUST include `author_handle IS NOT NULL` (no @unknown).
pub async fn fetch_appview_recent(
    db: &sqlx::PgPool,
    sort: SortMode,
    cursor: &Option<Cursor>,
    limit: i64,
) -> Result<Vec<FeedPost>, crate::error::AppError> {
    let order_clause = sort.order_by();
    let time_filter = sort.time_filter();

    let sql = format!(
        r#"SELECT uri, cid, author_did, text, created_at, embeds, author_handle,
                   like_count, repost_count, reply_count
            FROM appview_posts
            WHERE reply_parent IS NULL
              AND text IS NOT NULL AND text != ''
              AND author_handle IS NOT NULL AND author_handle != ''
              AND created_at <= now()
              {}
              {}
            ORDER BY {}
            LIMIT $1"#,
        time_filter,
        cursor
            .as_ref()
            .map(|c| c.sql_condition())
            .unwrap_or_default(),
        order_clause
    );

    let rows: Vec<(
        String,
        String,
        String,
        Option<String>,
        Option<chrono::DateTime<chrono::Utc>>,
        Option<serde_json::Value>,
        Option<String>,
        Option<i32>,
        Option<i32>,
        Option<i32>,
    )> = sqlx::query_as(&sql)
        .bind(limit)
        .fetch_all(db)
        .await
        .map_err(|e| {
            tracing::error!("[FEED] fetch_appview_recent error: {}", e);
            crate::error::AppError::Database(e)
        })?;

    let posts: Vec<FeedPost> = rows
        .into_iter()
        .filter_map(|(uri, cid, did, text, created, embeds, handle, likes, reposts, replies)| {
            normalize::normalize_appview_post(
                uri,
                cid,
                did,
                handle,
                text,
                created,
                embeds,
                likes.unwrap_or(0),
                reposts.unwrap_or(0),
                replies.unwrap_or(0),
            )
        })
        .collect();

    Ok(posts)
}

/// Fetch AppView posts matching any of the user's interest hashtags.
/// Uses ILIKE ANY(array) for a single efficient query.
pub async fn fetch_appview_hashtags(
    db: &sqlx::PgPool,
    interest_tags: &[String],
    limit: i64,
) -> Vec<FeedPost> {
    if interest_tags.is_empty() {
        return Vec::new();
    }

    let patterns: Vec<String> = interest_tags.iter().map(|t| format!("%#{}%", t)).collect();

    let rows = sqlx::query_as::<
        _,
        (String, String, String, Option<String>, Option<String>, Option<chrono::DateTime<chrono::Utc>>, Option<serde_json::Value>, Option<i32>, Option<i32>, Option<i32>),
    >(
        r#"SELECT uri, cid, author_did, author_handle, text, created_at, embeds, like_count, repost_count, reply_count
           FROM appview_posts
           WHERE text ILIKE ANY($1::text[])
             AND reply_parent IS NULL
             AND author_handle IS NOT NULL AND author_handle != ''
             AND created_at <= now()
             AND (labels IS NULL OR labels::text NOT LIKE '%nsfw%'
                  AND labels::text NOT LIKE '%porn%'
                  AND labels::text NOT LIKE '%sexual%'
                  AND labels::text NOT LIKE '%!warn%')
           ORDER BY created_at DESC
           LIMIT $2"#,
    )
    .bind(&patterns)
    .bind(limit)
    .fetch_all(db)
    .await
    .unwrap_or_default();

    let posts: Vec<FeedPost> = rows
        .into_iter()
        .filter_map(|(uri, cid, did, handle, text, created, embeds, likes, reposts, replies)| {
            normalize::normalize_appview_post(
                uri, cid, did, handle, text, created, embeds,
                likes.unwrap_or(0), reposts.unwrap_or(0), replies.unwrap_or(0),
            )
        })
        .collect();

    tracing::info!("[FEED] fetch_appview_hashtags: {} posts from {} tags", posts.len(), interest_tags.len());
    posts
}

/// Fetch Bluesky hot-classic feed (for sort=popular).
/// Public API, no auth required.
pub async fn fetch_bluesky_popular(
    http: &reqwest::Client,
    limit: i64,
) -> Result<Vec<FeedPost>, crate::error::AppError> {
    let hot_url = format!(
        "https://public.api.bsky.app/xrpc/app.bsky.feed.getFeed?feed=at://did:plc:z72i7hdynmk6r22z27h6tvur/app.bsky.feed.generator/hot-classic&limit={}",
        limit
    );

    let resp = http
        .get(&hot_url)
        .timeout(std::time::Duration::from_secs(5))
        .send()
        .await
        .map_err(|e| {
            tracing::warn!("[FEED] Bluesky hot-classic error: {}", e);
            crate::error::AppError::Internal(format!("Bluesky API error: {}", e))
        })?;

    if !resp.status().is_success() {
        tracing::warn!("[FEED] Bluesky hot-classic status {}", resp.status());
        return Ok(Vec::new());
    }

    let json: serde_json::Value = resp.json().await.map_err(|e| {
        crate::error::AppError::Internal(format!("Bluesky JSON parse error: {}", e))
    })?;

    let mut posts = Vec::new();
    if let Some(feed) = json.get("feed").and_then(|f| f.as_array()) {
        tracing::info!(
            "[FEED] Bluesky hot-classic returned {} items",
            feed.len()
        );
        for item in feed {
            if let Some(post) = normalize::normalize_bluesky_api_post(item) {
                posts.push(post);
            }
        }
    }

    Ok(posts)
}

/// Fetch any Bluesky feed generator's content by URI (the user's subscribed
/// feeds). Same public API shape as hot-classic.
pub async fn fetch_bluesky_feed_uri(
    http: &reqwest::Client,
    feed_uri: &str,
    limit: i64,
) -> Result<Vec<FeedPost>, crate::error::AppError> {
    let url = format!(
        "https://public.api.bsky.app/xrpc/app.bsky.feed.getFeed?feed={}&limit={}",
        urlencoding::encode(feed_uri),
        limit
    );
    let resp = http
        .get(&url)
        .timeout(std::time::Duration::from_secs(5))
        .send()
        .await
        .map_err(|e| {
            tracing::warn!("[FEED] Bluesky feed {} error: {}", feed_uri, e);
            crate::error::AppError::Internal(format!("Bluesky API error: {}", e))
        })?;
    if !resp.status().is_success() {
        tracing::warn!("[FEED] Bluesky feed {} status {}", feed_uri, resp.status());
        return Ok(Vec::new());
    }
    let json: serde_json::Value = resp.json().await.map_err(|e| {
        crate::error::AppError::Internal(format!("Bluesky JSON parse error: {}", e))
    })?;
    let mut posts = Vec::new();
    if let Some(feed) = json.get("feed").and_then(|f| f.as_array()) {
        for item in feed {
            if let Some(post) = normalize::normalize_bluesky_api_post(item) {
                posts.push(post);
            }
        }
    }
    Ok(posts)
}

/// Live hashtag search (the user's subscribed hashtags) — works even when the
/// local appview index is empty.
pub async fn fetch_bluesky_search_tags(
    http: &reqwest::Client,
    tag: &str,
    limit: i64,
) -> Result<Vec<FeedPost>, crate::error::AppError> {
    let url = format!(
        "https://public.api.bsky.app/xrpc/app.bsky.feed.searchPosts?q={}&limit={}",
        urlencoding::encode(&format!("#{}", tag.trim_start_matches('#'))),
        limit
    );
    let resp = http
        .get(&url)
        .timeout(std::time::Duration::from_secs(5))
        .send()
        .await
        .map_err(|e| {
            tracing::warn!("[FEED] Bluesky search #{} error: {}", tag, e);
            crate::error::AppError::Internal(format!("Bluesky API error: {}", e))
        })?;
    if !resp.status().is_success() {
        tracing::warn!("[FEED] Bluesky search #{} status {}", tag, resp.status());
        return Ok(Vec::new());
    }
    let json: serde_json::Value = resp.json().await.map_err(|e| {
        crate::error::AppError::Internal(format!("Bluesky JSON parse error: {}", e))
    })?;
    let mut posts = Vec::new();
    if let Some(results) = json.get("posts").and_then(|f| f.as_array()) {
        for item in results {
            if let Some(post) = normalize::normalize_bluesky_api_post(item) {
                posts.push(post);
            }
        }
    }
    Ok(posts)
}
/// Fetch Mastodon hashtag timeline (PUBLIC — no auth needed).
/// Works regardless of whether the user has a linked Mastodon account.
pub async fn fetch_mastodon_hashtags(
    http: &reqwest::Client,
    hashtags: &[String],
    limit: i64,
) -> Vec<FeedPost> {
    if hashtags.is_empty() {
        return Vec::new();
    }

    // Use mastodon.social as the default public instance
    let mut posts = Vec::new();
    for tag in hashtags.iter().take(5) {
        let url = format!(
            "https://mastodon.social/api/v1/timelines/tag/{}?limit={}",
            tag, limit
        );
        let resp = http
            .get(&url)
            .timeout(std::time::Duration::from_secs(5))
            .header("User-Agent", "Bytescape/1.0")
            .send()
            .await;

        match resp {
            Ok(r) if r.status().is_success() => {
                if let Ok(arr) = r.json::<serde_json::Value>().await {
                    if let Some(items) = arr.as_array() {
                        tracing::info!("[FEED] Mastodon hashtag #{} returned {} items", tag, items.len());
                        for item in items {
                            if let Some(post) = normalize::normalize_mastodon_api_post(item) {
                                posts.push(post);
                            }
                        }
                    }
                }
            }
            Ok(r) => {
                tracing::warn!("[FEED] Mastodon hashtag #{} status {}", tag, r.status());
            }
            Err(e) => {
                tracing::warn!("[FEED] Mastodon hashtag #{} error: {}", tag, e);
            }
        }
    }
    posts
}

/// Fetch Mastodon trending statuses (PUBLIC — no auth needed).
pub async fn fetch_mastodon_trending_public(
    http: &reqwest::Client,
    limit: i64,
) -> Vec<FeedPost> {
    let url = format!("https://mastodon.social/api/v1/trends/statuses?limit={}", limit);
    let resp = http
        .get(&url)
        .timeout(std::time::Duration::from_secs(5))
        .header("User-Agent", "Bytescape/1.0")
        .send()
        .await;

    match resp {
        Ok(r) if r.status().is_success() => {
            if let Ok(arr) = r.json::<serde_json::Value>().await {
                if let Some(items) = arr.as_array() {
                    tracing::info!("[FEED] Mastodon trending public returned {} items", items.len());
                    return items
                        .into_iter()
                        .filter_map(|item| normalize::normalize_mastodon_api_post(&item))
                        .collect();
                }
            }
        }
        Ok(r) => {
            tracing::warn!("[FEED] Mastodon trending public status {}", r.status());
        }
        Err(e) => {
            tracing::warn!("[FEED] Mastodon trending public error: {}", e);
        }
    }
    Vec::new()
}

/// Fetch Mastodon home timeline (for chronological/new).
pub async fn fetch_mastodon_timeline(
    _http: &reqwest::Client,
    acct: &crate::db::accounts::LinkedAccountRow,
    limit: i64,
) -> Result<Vec<FeedPost>, crate::error::AppError> {
    let instance = acct.metadata["instance"]
        .as_str()
        .unwrap_or("mastodon.social");
    let client =
        crate::oauth::mastodon::MastodonApiClient::new(&acct.access_token, instance);
    let result = client.get_home_timeline(limit as u32).await.map_err(|e| {
        tracing::warn!("[FEED] Mastodon timeline error: {}", e);
        crate::error::AppError::Internal(format!("Mastodon timeline error: {}", e))
    })?;

    let mut posts = Vec::new();
    if let Some(arr) = result.as_array() {
        for item in arr {
            if let Some(post) = normalize::normalize_mastodon_api_post(item) {
                posts.push(post);
            }
        }
    }

    Ok(posts)
}

/// Fetch Mastodon trending statuses (for sort=popular).
/// Extracts instance URL correctly from account metadata.
pub async fn fetch_mastodon_trending(
    http: &reqwest::Client,
    acct: &crate::db::accounts::LinkedAccountRow,
    limit: i64,
) -> Result<Vec<FeedPost>, crate::error::AppError> {
    // Extract instance from metadata first, then fall back to external_username
    let raw_instance = acct
        .metadata
        .get("instance")
        .and_then(|v| v.as_str())
        .unwrap_or_else(|| {
            acct.external_username
                .rsplit('@')
                .next()
                .unwrap_or("mastodon.social")
        });

    // Strip any protocol prefix — we add it ourselves
    let instance = raw_instance
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/');

    let trending_url = format!(
        "https://{}/api/v1/trends/statuses?limit={}",
        instance, limit
    );

    let resp = http
        .get(&trending_url)
        .timeout(std::time::Duration::from_secs(5))
        .header(
            "Authorization",
            format!("Bearer {}", acct.access_token),
        )
        .send()
        .await
        .map_err(|e| {
            tracing::warn!("[FEED] Mastodon trending from {} error: {}", instance, e);
            crate::error::AppError::Internal(format!("Mastodon trending error: {}", e))
        })?;

    if !resp.status().is_success() {
        tracing::warn!(
            "[FEED] Mastodon trending from {} status {}",
            instance,
            resp.status()
        );
        return Ok(Vec::new());
    }

    let statuses: serde_json::Value = resp.json().await.map_err(|e| {
        crate::error::AppError::Internal(format!("Mastodon JSON parse error: {}", e))
    })?;

    let mut posts = Vec::new();
    if let Some(arr) = statuses.as_array() {
        tracing::info!(
            "[FEED] Mastodon trending from {} returned {} items",
            instance,
            arr.len()
        );
        for status in arr {
            if let Some(post) = normalize::normalize_mastodon_api_post(status) {
                posts.push(post);
            }
        }
    }

    Ok(posts)
}

/// Resolve followed Bluesky handles to DIDs.
/// Returns (followed_dids, did_to_handle_map).
pub async fn resolve_followed_dids(
    db: &sqlx::PgPool,
    followed_handles: &[String],
) -> (Vec<String>, std::collections::HashMap<String, String>) {
    let mut did_to_handle: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();

    if followed_handles.is_empty() {
        return (Vec::new(), did_to_handle);
    }

    // First try the local mapping table
    let local_rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT DISTINCT did, handle FROM appview_did_handle WHERE handle = ANY($1::text[])",
    )
    .bind(followed_handles)
    .fetch_all(db)
    .await
    .unwrap_or_default();

    let local_dids: Vec<String> = local_rows.iter().map(|(d, _)| d.clone()).collect();
    for (d, h) in &local_rows {
        did_to_handle.insert(d.clone(), h.clone());
    }

    // For handles not resolved locally, batch-resolve via Bluesky getProfiles API
    let unresolved: Vec<String> = followed_handles
        .iter()
        .filter(|h| !local_rows.iter().any(|(_, lh)| lh == *h))
        .cloned()
        .collect();

    let mut all_dids = local_dids;
    if !unresolved.is_empty() {
        for chunk in unresolved.chunks(25) {
            let actors_query = chunk
                .iter()
                .map(|h| format!("actors={}", h))
                .collect::<Vec<_>>()
                .join("&");
            let url = format!(
                "https://public.api.bsky.app/xrpc/app.bsky.actor.getProfiles?{}",
                actors_query
            );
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
                                    profile.get("did").and_then(|d| d.as_str()),
                                ) {
                                    let _ = sqlx::query(
                                        "INSERT INTO appview_did_handle (did, handle) VALUES ($1, $2)
                                         ON CONFLICT (did) DO UPDATE SET handle = $2",
                                    )
                                    .bind(did)
                                    .bind(handle)
                                    .execute(db)
                                    .await;
                                    all_dids.push(did.to_string());
                                    did_to_handle.insert(did.to_string(), handle.to_string());
                                }
                            }
                        }
                    }
                }
                Ok(resp) => {
                    tracing::warn!(
                        "[FEED] getProfiles returned {} for {} handles",
                        resp.status(),
                        chunk.len()
                    );
                }
                Err(e) => {
                    tracing::warn!("[FEED] getProfiles failed: {}", e);
                }
            }
        }
    }

    // Backfill: UPDATE appview_posts.author_handle for all posts by these DIDs.
    if !did_to_handle.is_empty() {
        let dids: Vec<String> = did_to_handle.keys().cloned().collect();
        let _ = sqlx::query(
            "UPDATE appview_posts p SET author_handle = h.handle
             FROM appview_did_handle h
             WHERE p.author_did = h.did
               AND p.author_handle IS NULL
               AND h.did = ANY($1::text[])",
        )
        .bind(&dids)
        .execute(db)
        .await;
    }

    (all_dids, did_to_handle)
}

/// Get the user's followed Bluesky handles from the follows table.
pub async fn get_followed_handles(
    db: &sqlx::PgPool,
    user_id: uuid::Uuid,
) -> Vec<String> {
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
           AND follow_type = 'bluesky_import'
           AND followed_actor IS NOT NULL",
    )
    .bind(user_id)
    .fetch_all(db)
    .await
    .unwrap_or_default()
    .into_iter()
    .flatten()
    .collect()
}

/// Fetch Mastodon timeline for a user (all linked Mastodon accounts).
pub async fn fetch_mastodon_timeline_for_user(
    db: &sqlx::PgPool,
    http: &reqwest::Client,
    user_id: uuid::Uuid,
    limit: i64,
) -> Vec<FeedPost> {
    let accounts = match crate::db::accounts::LinkedAccountRow::find_by_user(db, user_id).await {
        Ok(a) => a,
        Err(_) => return Vec::new(),
    };

    let mut posts = Vec::new();
    for acct in accounts.iter().filter(|a| a.provider == "mastodon") {
        match fetch_mastodon_timeline(http, acct, limit).await {
            Ok(p) => posts.extend(p),
            Err(e) => tracing::warn!("[FEED] Mastodon timeline error: {}", e),
        }
    }
    posts
}

/// Fetch Mastodon trending for a user (all linked Mastodon accounts).
pub async fn fetch_mastodon_trending_for_user(
    db: &sqlx::PgPool,
    http: &reqwest::Client,
    user_id: uuid::Uuid,
    limit: i64,
) -> Vec<FeedPost> {
    let accounts = match crate::db::accounts::LinkedAccountRow::find_by_user(db, user_id).await {
        Ok(a) => a,
        Err(_) => return Vec::new(),
    };

    let mut posts = Vec::new();
    for acct in accounts.iter().filter(|a| a.provider == "mastodon") {
        match fetch_mastodon_trending(http, acct, limit).await {
            Ok(p) => posts.extend(p),
            Err(e) => tracing::warn!("[FEED] Mastodon trending error: {}", e),
        }
    }
    posts
}

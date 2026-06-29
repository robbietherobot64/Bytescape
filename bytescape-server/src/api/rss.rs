use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    routing::{delete, get},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::api::feed::{AuthorInfo, FeedPost, FeedResponse};
use crate::{auth, db, error::AppError, AppState};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/rss/subscriptions", get(list_subscriptions).post(create_subscription))
        .route("/api/rss/subscriptions/{id}", delete(delete_subscription))
        .route("/api/rss/feed", get(rss_feed))
}

fn extract_user_id(headers: &HeaderMap, secret: &str) -> Result<Uuid, AppError> {
    let auth = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Missing or invalid Authorization header".into()))?;
    let claims = auth::validate_token(auth, secret)?;
    Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("Invalid user ID in token".into()))
}

#[derive(Serialize)]
struct RssSubscriptionView {
    id: String,
    url: String,
    label: String,
    category: String,
    enabled: bool,
    last_fetched_at: Option<String>,
    fetch_error: Option<String>,
}

#[derive(Deserialize)]
struct CreateRssSubscriptionReq {
    url: String,
}

#[derive(Deserialize)]
struct RssFeedQuery {
    limit: Option<i64>,
    offset: Option<i64>,
}

async fn list_subscriptions(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<RssSubscriptionView>>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let rows = db::subscriptions::SubscriptionRow::find_by_category(&state.db, user_id, "rss")
        .await
        .map_err(AppError::Database)?;

    let subs: Vec<RssSubscriptionView> = rows
        .into_iter()
        .map(|r| RssSubscriptionView {
            id: r.id.to_string(),
            url: r.source_id,
            label: r.label,
            category: r.category,
            enabled: r.enabled,
            last_fetched_at: None,
            fetch_error: None,
        })
        .collect();

    Ok(Json(subs))
}

async fn create_subscription(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateRssSubscriptionReq>,
) -> Result<(StatusCode, Json<RssSubscriptionView>), AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    if req.url.trim().is_empty() {
        return Err(AppError::BadRequest("URL cannot be empty".into()));
    }

    // Check if this is a profile URL (Instagram, Threads, Facebook) — skip RSS validation
    let is_profile_url = req.url.contains("instagram.com")
        || req.url.contains("threads.net")
        || req.url.contains("facebook.com");

    let (label, has_rss) = if is_profile_url {
        // Extract username from URL for label
        let url_path = req.url.trim_end_matches('/');
        let username = url_path
            .rsplit('/')
            .next()
            .unwrap_or("unknown")
            .trim_start_matches('@')
            .trim_start_matches('_')
            .to_string();
        (username, false)
    } else {
        // Fetch and validate the feed
        let resp = reqwest::get(&req.url)
            .await
            .map_err(|e| AppError::BadRequest(format!("Failed to fetch URL: {}", e)))?;

        let body = resp.bytes()
            .await
            .map_err(|e| AppError::BadRequest(format!("Failed to read response: {}", e)))?;

        let channel = rss::Channel::read_from(body.as_ref())
            .map_err(|e| AppError::BadRequest(format!("Not a valid RSS/Atom feed: {}", e)))?;

        let title_str = channel.title();
        let label = if title_str.is_empty() {
            req.url
                .trim_start_matches("https://")
                .trim_start_matches("http://")
                .trim_start_matches("www.")
                .to_string()
        } else {
            title_str.to_string()
        };
        (label, true)
    };

    let row = db::subscriptions::SubscriptionRow::create(
        &state.db,
        user_id,
        "rss",
        &req.url,
        &label,
        "📡",
        "rss",
    )
    .await
    .map_err(AppError::Database)?;

    // Store initial RSS items (only if the URL was a valid RSS feed)
    if has_rss {
        let resp = reqwest::get(&req.url).await.ok();
        if let Some(resp) = resp {
            if let Ok(body) = resp.bytes().await {
                if let Ok(channel) = rss::Channel::read_from(body.as_ref()) {
                    for item in channel.items() {
                        let guid = item.guid().map(|g| g.value()).or_else(|| item.link()).unwrap_or("");
                        if guid.is_empty() {
                            continue;
                        }
                        let pub_date = item.pub_date()
                            .and_then(|d| chrono::DateTime::parse_from_rfc2822(d).ok())
                            .map(|d| d.with_timezone(&chrono::Utc))
                            .unwrap_or_else(chrono::Utc::now);

                        db::rss::RssFeedItemRow::create(
                            &state.db,
                            row.id,
                            user_id,
                            guid,
                            item.title(),
                            item.link(),
                            item.description(),
                            item.author(),
                            pub_date,
                            item.content(),
                        )
                        .await
                        .ok();
                    }
                }
            }
        }
    } else {
        // For profile URLs, create a placeholder feed item so it shows in the feed
        let guid = format!("profile:{}", req.url);
        db::rss::RssFeedItemRow::create(
            &state.db,
            row.id,
            user_id,
            &guid,
            Some(&label),
            Some(&req.url),
            Some(&format!("Profile: {}", label)),
            Some(&label),
            chrono::Utc::now(),
            None,
        )
        .await
        .ok();
    }

    // Update last_fetched_at
    sqlx::query("UPDATE subscriptions SET last_fetched_at = NOW() WHERE id = $1")
        .bind(row.id)
        .execute(&state.db)
        .await
        .ok();

    Ok((
        StatusCode::CREATED,
        Json(RssSubscriptionView {
            id: row.id.to_string(),
            url: req.url,
            label: row.label,
            category: row.category,
            enabled: row.enabled,
            last_fetched_at: Some(chrono::Utc::now().to_rfc3339()),
            fetch_error: None,
        }),
    ))
}

async fn delete_subscription(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let deleted = db::subscriptions::SubscriptionRow::delete(&state.db, id, user_id)
        .await
        .map_err(AppError::Database)?;

    if deleted == 0 {
        return Err(AppError::NotFound("RSS subscription not found".into()));
    }

    // Cascade deletes rss_feed_items via FK, but also ensure cleanup
    db::rss::RssFeedItemRow::delete_by_subscription(&state.db, id)
        .await
        .ok();

    Ok(Json(serde_json::json!({ "deleted": true })))
}

async fn rss_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<RssFeedQuery>,
) -> Result<Json<FeedResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let limit = query.limit.unwrap_or(20).min(100);
    let offset = query.offset.unwrap_or(0);

    let items = db::rss::RssFeedItemRow::feed_for_user(&state.db, user_id, limit, offset)
        .await
        .map_err(AppError::Database)?;

    let posts: Vec<FeedPost> = items
        .into_iter()
        .map(|item| FeedPost {
            id: format!("rss:{}", item.link.as_deref().unwrap_or(&item.title.clone().unwrap_or_default())),
            source: "rss".to_string(),
            author: AuthorInfo {
                handle: item.author.clone().unwrap_or_else(|| "RSS".to_string()),
                display_name: item.author.clone(),
                avatar: None,
            },
            content: item.description.clone().unwrap_or_default(),
            content_type: "link".to_string(),
            media: vec![],
            embeds: vec![],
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
        })
        .collect();

    let returned = posts.len() as i64;
    let has_more = returned >= limit;

    Ok(Json(FeedResponse {
        items: posts,
        cursor: None,
        has_more,
    }))
}

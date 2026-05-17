use serde::{Deserialize, Serialize};

use crate::models::FeedEntry;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LemmyLoginRequest {
    pub username_or_email: String,
    pub password: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LemmyLoginResponse {
    pub jwt: Option<String>,
    pub verify_email_sent: Option<bool>,
    pub registration_created: Option<bool>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LemmyPost {
    pub id: i64,
    pub name: String,
    pub url: Option<String>,
    pub body: Option<String>,
    pub creator_id: i64,
    pub community_id: i64,
    pub published: String, // timestamp
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LemmyCommunity {
    pub id: i64,
    pub name: String,
    pub title: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LemmyPerson {
    pub id: i64,
    pub name: String,
    pub display_name: Option<String>,
    pub avatar: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LemmyPostCounts {
    pub upvotes: i64,
    pub downvotes: i64,
    pub comments: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LemmyPostView {
    pub post: LemmyPost,
    pub creator: LemmyPerson,
    pub community: LemmyCommunity,
    pub counts: LemmyPostCounts,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LemmyGetPostsResponse {
    pub posts: Vec<LemmyPostView>,
}

/// Login to a Lemmy instance and return the JWT
pub async fn login(
    client: &reqwest::Client,
    instance: &str,
    req: LemmyLoginRequest,
) -> Result<String, String> {
    let url = format!("{}/api/v3/user/login", instance.trim_end_matches('/'));
    let resp = client
        .post(&url)
        .json(&req)
        .send()
        .await
        .map_err(|e| format!("Login request failed: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Login failed ({}): {}", status, body));
    }

    let json: LemmyLoginResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid login response: {}", e))?;

    json.jwt.ok_or_else(|| "No JWT returned".to_string())
}

/// Fetch posts from Lemmy (e.g., type_="All" or "Subscribed")
pub async fn fetch_feed(
    client: &reqwest::Client,
    instance: &str,
    jwt: Option<&str>,
    type_: &str, // "All", "Subscribed", "Local"
    limit: Option<i32>,
    page: Option<i32>,
) -> Result<Vec<FeedEntry>, String> {
    let url = format!(
        "{}/api/v3/post/list?type_={}&limit={}&page={}",
        instance.trim_end_matches('/'),
        type_,
        limit.unwrap_or(20),
        page.unwrap_or(1)
    );

    let mut req = client.get(&url);
    if let Some(token) = jwt {
        req = req.bearer_auth(token); // Lemmy accepts Bearer or ?auth=
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Feed fetch request failed: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Feed fetch failed ({}): {}", status, body));
    }

    let json: LemmyGetPostsResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid feed response: {}", e))?;

    let entries = json
        .posts
        .into_iter()
        .map(|view| {
            // Parse timestamp (ISO 8601) to Unix epoch if possible
            let timestamp = match chrono::DateTime::parse_from_rfc3339(&format!("{}Z", view.post.published)) {
                Ok(dt) => dt.timestamp(),
                Err(_) => 0,
            };

            let mut media_urls = vec![];
            let mut media_kinds = vec![];
            if let Some(url) = &view.post.url {
                if url.ends_with(".jpg") || url.ends_with(".png") || url.ends_with(".gif") || url.ends_with(".webp") {
                    media_urls.push(url.clone());
                    media_kinds.push("image".to_string());
                }
            }

            FeedEntry {
                id: format!("lemmy:post:{}", view.post.id),
                timestamp,
                content: view.post.body.unwrap_or_default(),
                title: Some(view.post.name),
                author_did: Some(format!("{}@{}", view.creator.name, instance.replace("https://", "").replace("http://", ""))),
                author_handle: Some(view.creator.name),
                author_avatar: view.creator.avatar,
                source: "lemmy".to_string(),
                cid: None,
                viewer_like: None,
                viewer_repost: None,
                media_urls,
                media_thumbnails: vec![],
                media_kinds,
                media_mimes: vec![],
                link_url: view.post.url,
                link_title: None,
                link_description: None,
                link_thumbnail: None,
                like_count: Some(view.counts.upvotes - view.counts.downvotes), // Score or upvotes
                reply_count: Some(view.counts.comments),
                repost_count: None,
                upvote_count: Some(view.counts.upvotes),
                downvote_count: Some(view.counts.downvotes),
                community_id: Some(view.community.id.to_string()),
                community_name: Some(view.community.name),
                reposted_by: None,
                reposted_by_handle: None,
                reply_parent_handle: None,
                reply_parent_uri: None,
                quoted_post: None,
                item_type: None,
                syndication_status: None,
                audiences: vec![],
                share_history: vec![],
                location: None,
                tagged_people: vec![],
                original_url: None,
            }
        })
        .collect();

    Ok(entries)
}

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
    pub thumbnail_url: Option<String>,
    pub ap_id: Option<String>,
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
            let mut media_thumbnails = vec![];
            let mut link_url = None;
            let mut link_title = None;
            let link_thumbnail = view.post.thumbnail_url.clone();

            if let Some(url) = &view.post.url {
                let url_lower = url.to_lowercase();
                if url_lower.ends_with(".jpg") || url_lower.ends_with(".png") || url_lower.ends_with(".gif") || url_lower.ends_with(".webp") {
                    media_urls.push(url.clone());
                    media_kinds.push("image".to_string());
                    if let Some(thumb) = &view.post.thumbnail_url {
                        media_thumbnails.push(thumb.clone());
                    }
                } else if url_lower.ends_with(".mp4") || url_lower.ends_with(".webm") || url_lower.contains("youtube.com") || url_lower.contains("youtu.be") || url_lower.contains("peertube") {
                    media_urls.push(url.clone());
                    media_kinds.push("video".to_string());
                    if let Some(thumb) = &view.post.thumbnail_url {
                        media_thumbnails.push(thumb.clone());
                    }
                } else {
                    link_url = Some(url.clone());
                    link_title = Some(view.post.name.clone());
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
                media_thumbnails,
                media_kinds,
                media_mimes: vec![],
                link_url,
                link_title,
                link_description: None,
                link_thumbnail,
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
                original_url: view.post.ap_id,
            }
        })
        .collect();

    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_lemmy_response() {
        let json = r#"{
            "posts": [
                {
                    "post": {
                        "id": 123,
                        "name": "Test Post",
                        "url": "https://example.com/image.jpg",
                        "body": "Hello world",
                        "creator_id": 1,
                        "community_id": 2,
                        "published": "2023-01-01T12:00:00.000",
                        "thumbnail_url": "https://example.com/thumb.jpg",
                        "ap_id": "https://lemmy.ml/post/123"
                    },
                    "creator": {
                        "id": 1,
                        "name": "user",
                        "display_name": "User",
                        "avatar": null
                    },
                    "community": {
                        "id": 2,
                        "name": "technology",
                        "title": "Technology"
                    },
                    "counts": {
                        "upvotes": 10,
                        "downvotes": 2,
                        "comments": 5
                    }
                }
            ]
        }"#;

        let res: Result<LemmyGetPostsResponse, _> = serde_json::from_str(json);
        assert!(res.is_ok());
        let posts = res.unwrap().posts;
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].post.id, 123);
        assert_eq!(posts[0].post.name, "Test Post");
        assert_eq!(posts[0].post.ap_id.as_deref(), Some("https://lemmy.ml/post/123"));
        assert_eq!(posts[0].post.thumbnail_url.as_deref(), Some("https://example.com/thumb.jpg"));
    }
}

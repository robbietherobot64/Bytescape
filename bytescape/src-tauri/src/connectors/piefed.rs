use serde::{Deserialize, Serialize};
use crate::models::FeedEntry;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PieFedLoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PieFedLoginResponse {
    pub jwt: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PieFedPost {
    pub id: i64,
    pub title: String,
    pub url: Option<String>,
    pub body: Option<String>,
    pub user_id: i64,
    pub community_id: i64,
    pub published: String, // timestamp
    pub thumbnail_url: Option<String>,
    pub ap_id: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PieFedCommunity {
    pub id: i64,
    pub name: String,
    pub title: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PieFedPerson {
    pub id: i64,
    pub user_name: String,
    pub avatar: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PieFedPostCounts {
    pub upvotes: i64,
    pub downvotes: i64,
    pub comments: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PieFedPostView {
    pub post: PieFedPost,
    pub creator: PieFedPerson,
    pub community: PieFedCommunity,
    pub counts: PieFedPostCounts,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PieFedGetPostsResponse {
    pub posts: Vec<PieFedPostView>,
}

/// Login to a PieFed instance using `/api/alpha/user/login`.
pub async fn login(
    client: &reqwest::Client,
    instance: &str,
    username: &str,
    password: &str,
) -> Result<String, String> {
    let url = format!("{}/api/alpha/user/login", instance.trim_end_matches('/'));
    let req = PieFedLoginRequest {
        username: username.to_string(),
        password: password.to_string(),
    };
    let resp = client
        .post(&url)
        .json(&req)
        .send()
        .await
        .map_err(|e| format!("PieFed login request failed: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("PieFed login failed ({}): {}", status, body));
    }

    let json: PieFedLoginResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid PieFed login response: {}", e))?;

    json.jwt.ok_or_else(|| "No JWT returned by PieFed".to_string())
}

/// Fetch posts from a PieFed instance using `/api/alpha/post/list`.
pub async fn fetch_feed(
    client: &reqwest::Client,
    instance: &str,
    token: Option<&str>,
    type_: &str, // "All", "Subscribed", "Local"
    limit: Option<i32>,
    page: Option<i32>,
) -> Result<Vec<FeedEntry>, String> {
    let url = format!(
        "{}/api/alpha/post/list?type_={}&limit={}&page={}",
        instance.trim_end_matches('/'),
        type_,
        limit.unwrap_or(20),
        page.unwrap_or(1)
    );

    let mut req = client.get(&url);
    if let Some(token) = token {
        req = req.bearer_auth(token);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("PieFed feed fetch request failed: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("PieFed feed fetch failed ({}): {}", status, body));
    }

    let json: PieFedGetPostsResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid PieFed feed response: {}", e))?;

    let entries = json
        .posts
        .into_iter()
        .map(|view| {
            // Parse timestamp (ISO 8601) to Unix epoch if possible
            let timestamp = match chrono::DateTime::parse_from_rfc3339(&view.post.published) {
                Ok(dt) => dt.timestamp(),
                Err(_) => match chrono::DateTime::parse_from_rfc3339(&format!("{}Z", view.post.published)) {
                    Ok(dt) => dt.timestamp(),
                    Err(_) => 0,
                }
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
                    link_title = Some(view.post.title.clone());
                }
            }

            FeedEntry {
                id: format!("piefed:post:{}", view.post.id),
                timestamp,
                content: view.post.body.unwrap_or_default(),
                title: Some(view.post.title),
                author_did: Some(format!("{}@{}", view.creator.user_name, instance.replace("https://", "").replace("http://", ""))),
                author_handle: Some(view.creator.user_name),
                author_avatar: view.creator.avatar,
                source: "piefed".to_string(),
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
                like_count: Some(view.counts.upvotes - view.counts.downvotes),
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
    fn test_parse_piefed_response() {
        let json = r#"{
            "posts": [
                {
                    "post": {
                        "id": 456,
                        "title": "PieFed Test Post",
                        "url": "https://example.com/pic.png",
                        "body": "Hello PieFed",
                        "user_id": 10,
                        "community_id": 20,
                        "published": "2024-05-17T19:00:00.000000Z",
                        "thumbnail_url": "https://example.com/pic_thumb.png",
                        "ap_id": "https://piefed.social/post/456"
                    },
                    "creator": {
                        "id": 10,
                        "user_name": "piefed_user",
                        "avatar": null
                    },
                    "community": {
                        "id": 20,
                        "name": "piefed_meta",
                        "title": "PieFed Meta"
                    },
                    "counts": {
                        "upvotes": 5,
                        "downvotes": 1,
                        "comments": 3
                    }
                }
            ]
        }"#;

        let res: Result<PieFedGetPostsResponse, _> = serde_json::from_str(json);
        assert!(res.is_ok(), "Failed to deserialize: {:?}", res.err());
        let posts = res.unwrap().posts;
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].post.id, 456);
        assert_eq!(posts[0].post.title, "PieFed Test Post");
        assert_eq!(posts[0].creator.user_name, "piefed_user");
        assert_eq!(posts[0].community.name, "piefed_meta");
        assert_eq!(posts[0].counts.upvotes, 5);
    }
}

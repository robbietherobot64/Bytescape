use serde::{Deserialize, Serialize};

use crate::models::FeedEntry;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct MbinAuthResponse {
    pub token: Option<String>,
    pub access_token: Option<String>,
}

pub async fn login(
    client: &reqwest::Client,
    instance: &str,
    username: &str,
    password: &str,
) -> Result<String, String> {
    let url = format!("{}/api/v1/auth/token", instance.trim_end_matches('/'));
    
    let params = [
        ("grant_type", "password"),
        ("username", username),
        ("password", password),
    ];
    let resp = client.post(&url)
        .form(&params)
        .send()
        .await
        .map_err(|e| format!("mbin login request failed: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("mbin login failed ({}): {}", status, body));
    }

    let json: MbinAuthResponse = resp.json().await
        .map_err(|e| format!("Invalid mbin auth response: {}", e))?;

    json.token.or(json.access_token).ok_or_else(|| "No token returned".to_string())
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct MbinEntry {
    pub id: i64,
    pub body: Option<String>,
    pub url: Option<String>,
    pub title: Option<String>,
    pub user: MbinUser,
    pub magazine: Option<MbinMagazine>,
    pub created_at: Option<String>,
    pub upvotes: Option<i64>,
    pub downvotes: Option<i64>,
    pub comments: Option<i64>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct MbinUser {
    pub username: String,
    pub avatar: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct MbinMagazine {
    pub name: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct MbinEntriesResponse {
    pub items: Vec<MbinEntry>,
}

pub async fn fetch_feed(
    client: &reqwest::Client,
    instance: &str,
    token: Option<&str>,
    _type: &str,
    limit: Option<i32>,
    page: Option<i32>,
) -> Result<Vec<FeedEntry>, String> {
    let limit = limit.unwrap_or(20);
    let page = page.unwrap_or(1);
    let url = format!("{}/api/v1/entries?sort=newest&perPage={}&page={}", instance.trim_end_matches('/'), limit, page);

    let mut req = client.get(&url);
    if let Some(t) = token {
        req = req.bearer_auth(t);
    }
    
    let resp = req.send().await.map_err(|e| format!("mbin fetch failed: {}", e))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("mbin feed fetch failed ({}): {}", status, body));
    }

    let body_str = resp.text().await.unwrap_or_default();
    let entries: Vec<MbinEntry> = if body_str.trim_start().starts_with('{') {
        if let Ok(r) = serde_json::from_str::<MbinEntriesResponse>(&body_str) {
            r.items
        } else {
            vec![]
        }
    } else {
        serde_json::from_str(&body_str).unwrap_or_default()
    };

    let result = entries.into_iter().map(|e| {
        let mut media_urls = vec![];
        let mut media_kinds = vec![];
        let mut link_url = None;
        let mut link_title = None;
        if let Some(url) = &e.url {
            let url_lower = url.to_lowercase();
            if url_lower.ends_with(".jpg") || url_lower.ends_with(".png") || url_lower.ends_with(".gif") || url_lower.ends_with(".webp") {
                media_urls.push(url.clone());
                media_kinds.push("image".to_string());
            } else if url_lower.ends_with(".mp4") || url_lower.ends_with(".webm") || url_lower.contains("youtube.com") || url_lower.contains("youtu.be") || url_lower.contains("peertube") {
                media_urls.push(url.clone());
                media_kinds.push("video".to_string());
            } else {
                link_url = Some(url.clone());
                link_title = e.title.clone();
            }
        }
        
        let timestamp = e.created_at.as_deref()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.timestamp())
            .unwrap_or(0);

        FeedEntry {
            id: format!("mbin:entry:{}", e.id),
            timestamp,
            content: e.body.unwrap_or_default(),
            title: e.title,
            author_did: Some(format!("{}@{}", e.user.username, instance.replace("https://", "").replace("http://", ""))),
            author_handle: Some(e.user.username),
            author_avatar: e.user.avatar,
            source: "mbin".to_string(),
            cid: None,
            viewer_like: None,
            viewer_repost: None,
            media_urls,
            media_thumbnails: vec![],
            media_kinds,
            media_mimes: vec![],
            link_url,
            link_title,
            link_description: None,
            link_thumbnail: None,
            like_count: Some(e.upvotes.unwrap_or(0) - e.downvotes.unwrap_or(0)),
            reply_count: e.comments,
            repost_count: None,
            upvote_count: e.upvotes,
            downvote_count: e.downvotes,
            community_id: e.magazine.as_ref().map(|m| m.name.clone()),
            community_name: e.magazine.map(|m| m.name),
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
    }).collect();

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_mbin_response() {
        let json = r#"{
            "items": [
                {
                    "id": 456,
                    "body": "mbin body",
                    "url": "https://example.com/vid.mp4",
                    "title": "mbin title",
                    "user": {
                        "username": "mbinuser",
                        "avatar": null
                    },
                    "magazine": {
                        "name": "mbinmag"
                    },
                    "created_at": "2023-02-01T12:00:00+00:00",
                    "upvotes": 15,
                    "downvotes": 3,
                    "comments": 8
                }
            ]
        }"#;

        let res: Result<MbinEntriesResponse, _> = serde_json::from_str(json);
        assert!(res.is_ok());
        let items = res.unwrap().items;
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, 456);
        assert_eq!(items[0].title.as_deref(), Some("mbin title"));
        assert_eq!(items[0].user.username, "mbinuser");
    }
}

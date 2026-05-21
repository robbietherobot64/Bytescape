use crate::activitypub::actor::ApActor;
use crate::activitypub::types::ApObject;
use crate::models::{BytescapeType, FeedEntry};
use reqwest::Client;
use serde_json::Value;

pub async fn fetch_ap_outbox(
    client: &Client,
    uri: &str,
    community: Option<&ApActor>,
) -> Result<Vec<FeedEntry>, String> {
    let req = client
        .get(uri)
        .header("Accept", "application/activity+json, application/ld+json")
        .send()
        .await
        .map_err(|e| format!("Request failed: {}", e))?;

    if !req.status().is_success() {
        return Err(format!("Failed to fetch AP outbox: HTTP {}", req.status()));
    }

    let val: Value = req
        .json()
        .await
        .map_err(|e| format!("Failed to parse AP outbox: {}", e))?;

    let mut items_to_parse = Vec::new();

    // The outbox could contain orderedItems directly, or it could point to `first`
    if let Some(ordered_items) = val.get("orderedItems").and_then(|v| v.as_array()) {
        items_to_parse = ordered_items.clone();
    } else if let Some(first) = val.get("first") {
        if let Some(first_str) = first.as_str() {
            // It's a URL to the first page
            let page_req = client
                .get(first_str)
                .header("Accept", "application/activity+json, application/ld+json")
                .send()
                .await
                .map_err(|e| format!("Request failed: {}", e))?;

            if page_req.status().is_success() {
                if let Ok(page_val) = page_req.json::<Value>().await {
                    if let Some(ordered_items) =
                        page_val.get("orderedItems").and_then(|v| v.as_array())
                    {
                        items_to_parse = ordered_items.clone();
                    }
                }
            }
        } else if let Some(first_obj) = first.as_object() {
            // It's an embedded page
            if let Some(ordered_items) = first_obj.get("orderedItems").and_then(|v| v.as_array()) {
                items_to_parse = ordered_items.clone();
            }
        }
    }

    let mut feed_entries = Vec::new();

    for item in items_to_parse {
        // Items are usually Activities (Create, Announce)
        let activity_type = item.get("type").and_then(|v| v.as_str()).unwrap_or("");

        // If it's a Create activity, parse the object inside
        if activity_type == "Create" {
            if let Some(object_val) = item.get("object") {
                if let Ok(ap_obj) = serde_json::from_value::<ApObject>(object_val.clone()) {
                    if let Ok(entry) = ap_object_to_feed_entry(client, &ap_obj, community).await {
                        feed_entries.push(entry);
                    }
                }
            }
        } else if activity_type == "Note" || activity_type == "Article" || activity_type == "Page" {
            // Sometimes it's just an object directly
            if let Ok(ap_obj) = serde_json::from_value::<ApObject>(item) {
                if let Ok(entry) = ap_object_to_feed_entry(client, &ap_obj, community).await {
                    feed_entries.push(entry);
                }
            }
        }
    }

    Ok(feed_entries)
}

pub async fn fetch_actor_outbox(
    client: &Client,
    actor_uri: &str,
) -> Result<Vec<FeedEntry>, String> {
    let actor = fetch_ap_actor(client, actor_uri).await?;
    fetch_ap_outbox(client, &actor.outbox, Some(&actor)).await
}

pub async fn fetch_ap_object(client: &Client, uri: &str) -> Result<ApObject, String> {
    let req = client
        .get(uri)
        .header("Accept", "application/activity+json, application/ld+json")
        .send()
        .await
        .map_err(|e| format!("Request failed: {}", e))?;

    if !req.status().is_success() {
        return Err(format!("Failed to fetch AP object: HTTP {}", req.status()));
    }

    let obj: ApObject = req
        .json()
        .await
        .map_err(|e| format!("Failed to parse AP object: {}", e))?;
    Ok(obj)
}

pub async fn fetch_ap_actor(client: &Client, uri: &str) -> Result<ApActor, String> {
    let req = client
        .get(uri)
        .header("Accept", "application/activity+json, application/ld+json")
        .send()
        .await
        .map_err(|e| format!("Request failed: {}", e))?;

    if !req.status().is_success() {
        return Err(format!("Failed to fetch AP actor: HTTP {}", req.status()));
    }

    let actor: ApActor = req
        .json()
        .await
        .map_err(|e| format!("Failed to parse AP actor: {}", e))?;
    Ok(actor)
}

pub async fn ap_object_to_feed_entry(
    client: &Client,
    obj: &ApObject,
    community: Option<&ApActor>,
) -> Result<FeedEntry, String> {
    // Basic timestamp parsing
    let timestamp = obj
        .published
        .as_deref()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.timestamp())
        .unwrap_or(0);

    // Resolve Actor
    let author_did = obj.attributed_to.clone();
    let mut author_handle = None;
    let mut author_avatar = None;

    if let Some(ref actor_uri) = author_did {
        if let Ok(actor) = fetch_ap_actor(client, actor_uri).await {
            author_handle = Some(actor.preferred_username);
            if let Some(icon) = actor.icon {
                author_avatar = Some(icon.url);
            }
        }
    }

    // Media attachments
    let mut media_urls = Vec::new();
    let mut media_kinds = Vec::new();
    let mut media_mimes = Vec::new();

    if let Some(attachments) = &obj.attachment {
        for att in attachments {
            media_urls.push(att.url.clone());
            let mime = att
                .media_type
                .clone()
                .unwrap_or_else(|| "application/octet-stream".to_string());
            media_mimes.push(mime.clone());

            if mime.starts_with("image/") {
                media_kinds.push("image".to_string());
            } else if mime.starts_with("video/") {
                media_kinds.push("video".to_string());
            } else if mime.starts_with("audio/") {
                media_kinds.push("audio".to_string());
            } else {
                media_kinds.push("unknown".to_string());
            }
        }
    }

    // Determine type
    let item_type = match obj.object_type.as_str() {
        "Article" => Some(BytescapeType::Article),
        "Page" => Some(BytescapeType::Link),
        _ => Some(BytescapeType::Status),
    };

    Ok(FeedEntry {
        id: obj.id.clone(),
        timestamp,
        content: obj.content.clone().unwrap_or_default(),
        author_did,
        author_handle,
        author_avatar,
        source: "activitypub".to_string(), // Universal AP source identifier
        cid: None,
        viewer_like: None,
        viewer_repost: None,
        media_urls,
        media_thumbnails: vec![],
        media_kinds,
        media_mimes,
        link_url: obj.url.clone(),
        link_title: None, // Can be extracted if it's an Article
        link_description: None,
        link_thumbnail: None,
        like_count: None,
        reply_count: None,
        repost_count: None,
        upvote_count: None,
        downvote_count: None,
        community_id: community.map(|c| c.id.clone()),
        community_name: community.map(|c| c.preferred_username.clone()),
        reposted_by: None,
        reposted_by_handle: None,
        reply_parent_handle: None,
        reply_parent_uri: obj.in_reply_to.clone(),
        quoted_post: None,
        item_type,
        syndication_status: None,
        audiences: vec![],
        share_history: vec![],
        location: None,
        tagged_people: vec![],
        title: None,
        original_url: Some(obj.id.clone()),
    })
}

//! Unified ActivityPub Reader (B29-5)
//!
//! Fetches outboxes from any fediverse server and converts activities into
//! `BytescapeItem` entries. Supports pagination, cursor tracking, and
//! subscription-backed fetching.
//!
//! ## How It Works
//!
//! 1. Resolve a subscription address (e.g., `@user@mastodon.social`) to an actor URL via WebFinger.
//! 2. Fetch the actor document to get the outbox URL.
//! 3. Fetch the outbox (with pagination) and parse activities.
//! 4. Convert activities into `BytescapeItem` entries with structured `ContentSource` metadata.
//! 5. Update the subscription's `last_cursor` and `last_fetched_at` for incremental fetches.

use reqwest::Client;
use serde_json::Value;

use crate::models::{
    BytescapeItem, BytescapeType, ContentSource, Subscription,
    ApContentKind, SyndicationStatus, Audience,
};

/// Result of fetching a subscription's outbox.
#[derive(Debug, Clone)]
pub struct OutboxFetchResult {
    /// Items fetched from the outbox
    pub items: Vec<BytescapeItem>,
    /// New cursor for next fetch (if pagination is supported)
    pub next_cursor: Option<String>,
    /// Total items in the outbox
    pub total_items: u64,
}

/// Fetch activities from a subscription's outbox.
///
/// Resolves the subscription address to an actor, fetches the outbox,
/// and converts activities into `BytescapeItem` entries.
pub async fn fetch_subscription_outbox(
    client: &Client,
    subscription: &Subscription,
) -> Result<OutboxFetchResult, String> {
    // Resolve the actor URL if not already resolved
    let actor_url = if subscription.resolved_url.is_empty() {
        resolve_actor_from_subscription(client, subscription).await?
    } else {
        subscription.resolved_url.clone()
    };

    // Fetch the actor document to get the outbox URL
    let actor = fetch_actor_document(client, &actor_url).await?;
    let outbox_url = actor.get("outbox")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("Actor document missing outbox URL: {}", actor_url))?;

    // Fetch the outbox
    fetch_outbox_page(client, outbox_url, subscription, &actor_url).await
}

/// Resolve a subscription address to an actor URL via WebFinger.
async fn resolve_actor_from_subscription(
    client: &Client,
    subscription: &Subscription,
) -> Result<String, String> {
    let address = &subscription.address;
    
    // Handle @user@domain format
    if let Some(acct) = address.strip_prefix('@') {
        let parts: Vec<&str> = acct.split('@').collect();
        if parts.len() == 2 {
            let username = parts[0];
            let domain = parts[1];
            
            let webfinger_url = format!("https://{}/.well-known/webfinger?resource=acct:{}@{}",
                domain, username, domain);
            
            let response = client.get(&webfinger_url)
                .header("Accept", "application/jrd+json")
                .send()
                .await
                .map_err(|e| format!("WebFinger request failed: {}", e))?;
            
            if !response.status().is_success() {
                return Err(format!("WebFinger failed: HTTP {}", response.status()));
            }
            
            let wf: Value = response.json()
                .await
                .map_err(|e| format!("Failed to parse WebFinger response: {}", e))?;
            
            // Extract the self link with type application/activity+json
            if let Some(links) = wf.get("links").and_then(|v| v.as_array()) {
                for link in links {
                    let link_type = link.get("type").and_then(|v| v.as_str());
                    if link_type == Some("application/activity+json") || link_type == Some("application/ld+json") {
                        if let Some(href) = link.get("href").and_then(|v| v.as_str()) {
                            return Ok(href.to_string());
                        }
                    }
                }
            }
            
            // Fallback: use the first self link
            if let Some(links) = wf.get("links").and_then(|v| v.as_array()) {
                for link in links {
                    if link.get("rel").and_then(|v| v.as_str()) == Some("self") {
                        if let Some(href) = link.get("href").and_then(|v| v.as_str()) {
                            return Ok(href.to_string());
                        }
                    }
                }
            }
        }
    }
    
    // If it's already a URL, use it directly
    if address.starts_with("http://") || address.starts_with("https://") {
        return Ok(address.clone());
    }
    
    Err(format!("Could not resolve subscription address: {}", address))
}

/// Fetch an actor document from its URL.
async fn fetch_actor_document(
    client: &Client,
    actor_url: &str,
) -> Result<Value, String> {
    let response = client.get(actor_url)
        .header("Accept", "application/activity+json, application/ld+json")
        .send()
        .await
        .map_err(|e| format!("Actor fetch failed: {}", e))?;
    
    if !response.status().is_success() {
        return Err(format!("Actor fetch failed: HTTP {}", response.status()));
    }
    
    let actor: Value = response.json()
        .await
        .map_err(|e| format!("Failed to parse actor document: {}", e))?;
    
    Ok(actor)
}

/// Fetch an outbox page and convert activities to BytescapeItems.
async fn fetch_outbox_page(
    client: &Client,
    outbox_url: &str,
    subscription: &Subscription,
    actor_url: &str,
) -> Result<OutboxFetchResult, String> {
    let response = client.get(outbox_url)
        .header("Accept", "application/activity+json, application/ld+json")
        .send()
        .await
        .map_err(|e| format!("Outbox fetch failed: {}", e))?;
    
    if !response.status().is_success() {
        return Err(format!("Outbox fetch failed: HTTP {}", response.status()));
    }
    
    let outbox: Value = response.json()
        .await
        .map_err(|e| format!("Failed to parse outbox: {}", e))?;
    
    let total_items = outbox.get("totalItems")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    
    // Get orderedItems - could be in the root or in the first page
    let mut items_to_parse = Vec::new();
    
    if let Some(ordered_items) = outbox.get("orderedItems").and_then(|v| v.as_array()) {
        items_to_parse = ordered_items.clone();
    } else if let Some(first) = outbox.get("first") {
        if let Some(first_str) = first.as_str() {
            // Fetch the first page
            if let Ok(page) = fetch_outbox_page_url(client, first_str).await {
                if let Some(ordered_items) = page.get("orderedItems").and_then(|v| v.as_array()) {
                    items_to_parse = ordered_items.clone();
                }
            }
        } else if let Some(first_obj) = first.as_object() {
            if let Some(ordered_items) = first_obj.get("orderedItems").and_then(|v| v.as_array()) {
                items_to_parse = ordered_items.clone();
            }
        }
    }
    
    // Parse activities into BytescapeItems
    let items = parse_activities(
        client,
        &items_to_parse,
        subscription,
        actor_url,
    ).await;
    
    // Extract next cursor if available
    let next_cursor = outbox.get("next")
        .or_else(|| outbox.get("last"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    
    Ok(OutboxFetchResult {
        items,
        next_cursor,
        total_items,
    })
}

/// Fetch an outbox page URL.
async fn fetch_outbox_page_url(
    client: &Client,
    page_url: &str,
) -> Result<Value, String> {
    let response = client.get(page_url)
        .header("Accept", "application/activity+json, application/ld+json")
        .send()
        .await
        .map_err(|e| format!("Outbox page fetch failed: {}", e))?;
    
    if !response.status().is_success() {
        return Err(format!("Outbox page fetch failed: HTTP {}", response.status()));
    }
    
    let page: Value = response.json()
        .await
        .map_err(|e| format!("Failed to parse outbox page: {}", e))?;
    
    Ok(page)
}

/// Parse a list of ActivityPub activities into BytescapeItems.
async fn parse_activities(
    _client: &Client,
    activities: &[Value],
    subscription: &Subscription,
    actor_url: &str,
) -> Vec<BytescapeItem> {
    let mut items = Vec::new();
    
    let domain = extract_domain(actor_url);
    let protocol = &subscription.protocol;
    
    for activity in activities {
        if let Some(item) = parse_activity(activity, subscription, &domain, protocol, actor_url) {
            items.push(item);
        }
    }
    
    items
}

/// Parse a single ActivityPub activity into a BytescapeItem.
fn parse_activity(
    activity: &Value,
    subscription: &Subscription,
    domain: &str,
    protocol: &str,
    actor_url: &str,
) -> Option<BytescapeItem> {
    let activity_type = activity.get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    
    // Extract the object from Create/Update activities
    let object = match activity_type {
        "Create" | "Update" => activity.get("object").cloned(),
        "Announce" => {
            // Repost/boost - the object is the original post
            activity.get("object").cloned()
        }
        _ => {
            // Could be a direct object (Note, Article, etc.)
            if activity.get("content").is_some() {
                Some(activity.clone())
            } else {
                None
            }
        }
    };
    
    let object = match object {
        Some(obj) => obj,
        None => return None,
    };
    
    let object_type = object.get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("Note");
    
    let id = object.get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    
    let content = object.get("content")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    
    let published = activity.get("published")
        .or_else(|| object.get("published"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    
    let timestamp = if !published.is_empty() {
        chrono::DateTime::parse_from_rfc3339(published)
            .ok()
            .map(|dt| dt.timestamp())
            .unwrap_or_else(|| chrono::Utc::now().timestamp())
    } else {
        chrono::Utc::now().timestamp()
    };
    
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    
    // Determine content kind (B31-1: community-aware detection)
    let is_community = subscription.address.starts_with('!');
    let has_in_reply_to = object.get("inReplyTo").is_some();
    
    let ap_kind = match object_type {
        "Note" if is_community && has_in_reply_to => Some(ApContentKind::ForumComment),
        "Note" if is_community => Some(ApContentKind::ForumPost),
        "Note" => Some(ApContentKind::Microblog),
        "Article" => Some(ApContentKind::Microblog),
        "Page" if is_community && has_in_reply_to => Some(ApContentKind::ForumComment),
        "Page" if is_community => Some(ApContentKind::ForumPost),
        "Page" => Some(ApContentKind::Microblog),
        "Image" => Some(ApContentKind::Photo),
        "Video" => Some(ApContentKind::Video),
        "Event" => Some(ApContentKind::Event),
        _ => Some(ApContentKind::Microblog),
    };
    
    // Extract author from activity
    let author_did = activity.get("actor")
        .and_then(|v| v.as_str())
        .or_else(|| object.get("attributedTo").and_then(|v| v.as_str()))
        .unwrap_or(actor_url);
    
    let author_handle = extract_username_from_actor(author_did);
    
    Some(BytescapeItem {
        id: id.to_string(),
        original_timestamp: timestamp,
        content: content.to_string(),
        media_paths: Vec::new(),
        source: protocol.to_string(),
        path: String::new(),
        imported_at: now,
        title: object.get("name")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        original_id: Some(id.to_string()),
        author_did: Some(author_did.to_string()),
        author_handle: Some(author_handle),
        author_avatar: None,
        tagged_people: Vec::new(),
        location: None,
        is_liked: false,
        like_count: object.get("likes")
            .and_then(|v| v.as_u64())
            .map(|n| n as i64),
        reply_count: object.get("replies")
            .and_then(|v| v.as_u64())
            .map(|n| n as i64),
        repost_count: None,
        quote_count: None,
        item_type: BytescapeType::Status,
        url: Some(id.to_string()),
        link_url: None,
        content_html: Some(content.to_string()),
        preview_img: None,
        media_blobs: Vec::new(),
        thumbnail_blobs: Vec::new(),
        media_mimes: Vec::new(),
        syndication_status: SyndicationStatus::LocalOnly,
        syndicated_uri: None,
        audiences: vec![Audience::Activitypub],
        syndicated_uris: std::collections::HashMap::new(),
        syndicated_at: std::collections::HashMap::new(),
        share_history: Vec::new(),
        community_id: None,
        community_name: subscription.ap_kind.clone()
            .filter(|k| matches!(k, ApContentKind::ForumPost | ApContentKind::ForumComment))
            .and_then(|_| extract_community_from_subscription(subscription)),
        upvote_count: None,
        downvote_count: None,
        reposted_by_did: if activity_type == "Announce" {
            activity.get("actor")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        } else {
            None
        },
        reposted_by_handle: None,
        reply_parent_uri: object.get("inReplyTo")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        reply_parent_handle: None,
        collab_doc_id: None,
        content_source: Some(ContentSource {
            protocol: protocol.to_string(),
            domain: domain.to_string(),
            ap_kind,
            community: subscription.ap_kind.clone()
                .filter(|k| matches!(k, ApContentKind::ForumPost | ApContentKind::ForumComment))
                .and_then(|_| extract_community_from_subscription(subscription)),
        }),
    })
}

/// Extract domain from a URL.
fn extract_domain(url: &str) -> &str {
    url.trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or("unknown")
}

/// Extract username from an actor URL or DID.
fn extract_username_from_actor(actor: &str) -> String {
    // Handle @user@domain format
    if let Some(at) = actor.strip_prefix('@') {
        return at.split('@').next().unwrap_or(at).to_string();
    }
    
    // Handle URL format: https://domain/@username
    if let Some(url) = actor.strip_prefix("https://").or_else(|| actor.strip_prefix("http://")) {
        if let Some(at_index) = url.find("/@") {
            let after_at = &url[at_index + 2..];
            return after_at.split('/').next().unwrap_or("").to_string();
        }
    }
    
    // Handle DID format: did:key:z... or did:plc:...
    if actor.starts_with("did:") {
        return actor.to_string();
    }
    
    actor.to_string()
}

/// Extract community name from subscription if it's a forum subscription.
fn extract_community_from_subscription(subscription: &Subscription) -> Option<String> {
    if subscription.address.starts_with('!') {
        // !community@domain format
        let addr = &subscription.address[1..];
        let parts: Vec<&str> = addr.split('@').collect();
        if parts.len() == 2 {
            return Some(format!("{}@{}", parts[0], parts[1]));
        }
    }
    None
}

/// Fetch and process activities from multiple subscriptions concurrently.
pub async fn fetch_multiple_outboxes(
    client: &Client,
    subscriptions: &[Subscription],
) -> Vec<(String, Result<OutboxFetchResult, String>)> {
    let mut handles = Vec::new();
    
    for subscription in subscriptions {
        let sub = subscription.clone();
        let client = client.clone();
        
        let handle = tokio::spawn(async move {
            let result = fetch_subscription_outbox(&client, &sub).await;
            (sub.id.clone(), result)
        });
        
        handles.push(handle);
    }
    
    let mut results = Vec::new();
    for handle in handles {
        if let Ok((id, result)) = handle.await {
            results.push((id, result));
        }
    }
    
    results
}

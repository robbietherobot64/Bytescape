//! Normalization: one function per source type, plus a shared embed parser.
//!
//! All Bluesky embed parsing goes through `parse_bluesky_embeds()`, which is
//! used by both `normalize_appview_post` (DB rows) and `normalize_bluesky_api_post` (API).

use super::{AuthorInfo, EmbedInfo, FeedPost, MediaAttachment};

/// Shared Bluesky embed parser — used by both AppView DB and API normalization.
///
/// Handles image, video, link, and quote embed types.
/// Returns `(media_attachments, embed_infos)`.
pub fn parse_bluesky_embeds(
    embeds: &serde_json::Value,
    author_did: &str,
) -> (Vec<MediaAttachment>, Vec<EmbedInfo>) {
    let mut media = Vec::new();
    let mut embed_info = Vec::new();

    let Some(arr) = embeds.as_array() else {
        return (media, embed_info);
    };

    for e in arr {
        let etype = e.get("type").and_then(|v| v.as_str()).unwrap_or("");
        match etype {
            "image" => {
                let cid = e.get("cid").and_then(|v| v.as_str()).unwrap_or("");
                let alt = e.get("alt").and_then(|v| v.as_str()).unwrap_or("");
                if !cid.is_empty() {
                    media.push(MediaAttachment {
                        url: format!(
                            "https://cdn.bsky.app/img/feed_fullsize/plain/{}/{}@jpeg",
                            author_did, cid
                        ),
                        thumbnail_url: Some(format!(
                            "https://cdn.bsky.app/img/feed_thumbnail/plain/{}/{}@jpeg",
                            author_did, cid
                        )),
                        mime_type: Some("image/jpeg".to_string()),
                        width: None,
                        height: None,
                        alt_text: if alt.is_empty() {
                            None
                        } else {
                            Some(alt.to_string())
                        },
                    });
                }
            }
            "video" => {
                let vid_cid = e.get("cid").and_then(|v| v.as_str()).unwrap_or("");
                if !vid_cid.is_empty() {
                    let thumb_cid = e
                        .get("thumbnail_cid")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let thumb_url = if !thumb_cid.is_empty() {
                        Some(format!(
                            "https://cdn.bsky.app/img/feed_thumbnail/plain/{}/{}@jpeg",
                            author_did, thumb_cid
                        ))
                    } else {
                        None
                    };
                    media.push(MediaAttachment {
                        url: format!(
                            "https://video.bsky.app/watch/{}/{}/playlist.m3u8",
                            author_did, vid_cid
                        ),
                        thumbnail_url: thumb_url,
                        mime_type: Some("video/mp4".to_string()),
                        width: None,
                        height: None,
                        alt_text: None,
                    });
                }
            }
            "link" => {
                let url = e.get("url").and_then(|v| v.as_str()).unwrap_or("");
                let title = e.get("title").and_then(|v| v.as_str());
                let desc = e.get("description").and_then(|v| v.as_str());
                let thumb = e
                    .get("thumbnail")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty());
                if !url.is_empty() {
                    embed_info.push(EmbedInfo {
                        kind: "link".to_string(),
                        url: url.to_string(),
                        title: title.map(|s| s.to_string()),
                        description: desc.map(|s| s.to_string()),
                        thumbnail: thumb.map(|s| s.to_string()),
                    });
                }
            }
            "quote" => {
                let quote_uri = e.get("uri").and_then(|v| v.as_str()).unwrap_or("");
                if !quote_uri.is_empty() {
                    embed_info.push(EmbedInfo {
                        kind: "quote".to_string(),
                        url: quote_uri.to_string(),
                        title: None,
                        description: None,
                        thumbnail: None,
                    });
                }
            }
            _ => {}
        }
    }

    (media, embed_info)
}

/// Normalize a Bluesky post from the AppView DB into a FeedPost.
///
/// Handles embeds, media, handles, engagement counts.
/// **Requires author_handle** — posts with NULL handle are skipped (no @unknown).
/// Collect moderation and self labels from a Bluesky API post item
/// (record self-labels, applied labels, author labels).
pub fn extract_post_labels(post: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(vals) = post.pointer("/record/labels/values").and_then(|v| v.as_array()) {
        out.extend(vals.iter().filter_map(|v| v.as_str()).map(|s| s.to_lowercase()));
    }
    if let Some(labels) = post.get("labels").and_then(|v| v.as_array()) {
        out.extend(labels.iter().filter_map(|l| l.get("val")).filter_map(|v| v.as_str()).map(|s| s.to_lowercase()));
    }
    if let Some(author_labels) = post.pointer("/author/labels").and_then(|v| v.as_array()) {
        out.extend(author_labels.iter().filter_map(|l| l.get("val")).filter_map(|v| v.as_str()).map(|s| s.to_lowercase()));
    }
    out.sort();
    out.dedup();
    out
}

pub fn normalize_appview_post(
    uri: String,
    cid: String,
    author_did: String,
    author_handle: Option<String>,
    text: Option<String>,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
    embeds: Option<serde_json::Value>,
    like_count: i32,
    repost_count: i32,
    reply_count: i32,
) -> Option<FeedPost> {
    // Require author_handle — skip posts with NULL handles
    let handle = author_handle.filter(|s| !s.is_empty())?;

    let content = text.unwrap_or_default();
    let (media, embed_info) = match embeds {
        Some(ref emb) => parse_bluesky_embeds(emb, &author_did),
        None => (Vec::new(), Vec::new()),
    };

    Some(FeedPost {
        id: uri.clone(),
        source: "bluesky".to_string(),
        author: AuthorInfo {
            handle: format!("@{}", handle),
            display_name: None,
            avatar: None,
        },
        content,
        content_type: if !media.is_empty() {
            "image"
        } else {
            "short"
        }
        .to_string(),
        media,
        embeds: embed_info,
        likes_count: like_count.max(0) as u32,
        shares_count: repost_count.max(0) as u32,
        replies_count: reply_count.max(0) as u32,
        created_at: created_at
            .map(|c| c.to_rfc3339())
            .unwrap_or_default(),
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
        author_url: Some(format!("https://bsky.app/profile/{}", author_did)),
        reposted_by: None,
        boosted_by: None,
        quoted_post_uri: None,
        is_reshare: Some(false),
        original_post: None,
        is_own: None,
        is_following: None,
        follow_pending: None,
        cross_posts: vec![],
        matched_sources: vec![],
        labels: vec![],
        nsfw: false,
        author_external_id: Some(author_did),
    })
}

/// Normalize a Bluesky post from the API (hot-classic feed, getFeed).
///
/// Uses the SAME embed/media parsing as `normalize_appview_post`.
pub fn normalize_bluesky_api_post(item: &serde_json::Value) -> Option<FeedPost> {
    let post = item.get("post").unwrap_or(item);

    // Skip reply posts
    if post.pointer("/record/reply").is_some() {
        return None;
    }

    // Extract repost info from reason field
    let reposted_by = item
        .get("reason")
        .and_then(|r| r.get("$type").and_then(|t| t.as_str()))
        .filter(|t| *t == "app.bsky.feed.defs#reasonRepost")
        .and_then(|_| item.pointer("/reason/by/handle"))
        .and_then(|h| h.as_str())
        .map(|h| format!("@{}", h));

    // Extract quote post URI from embed
    let quoted_post_uri = post.get("embed").and_then(|e| {
        let t = e.get("$type").and_then(|v| v.as_str())?;
        if t == "app.bsky.embed.record" || t == "app.bsky.embed.recordWithMedia" {
            e.pointer("/record/uri")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        } else {
            None
        }
    });

    let author = post.get("author")?;
    let record = post.get("record")?;

    let raw_handle = author["handle"].as_str()?;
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
    let author_did = author["did"].as_str().unwrap_or("");

    let content_type = if text.len() > 500 { "long" } else { "short" };

    // Extract embeds using the API format
    let mut media = Vec::new();
    let mut embeds = Vec::new();

    if let Some(embed) = post.get("embed") {
        let embed_type = embed["$type"].as_str().unwrap_or("");

        if embed_type.contains("images") || embed_type.contains("image") {
            if let Some(images) = embed.get("images").and_then(|v| v.as_array()) {
                for img in images {
                    let fullsize = img["fullsize"]
                        .as_str()
                        .or_else(|| img["image"]["ref"]["$link"].as_str())
                        .unwrap_or("");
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
            let external = embed.get("external")?;
            embeds.push(EmbedInfo {
                kind: "link".to_string(),
                url: external["uri"].as_str().unwrap_or("").to_string(),
                title: external["title"].as_str().map(|s| s.to_string()),
                description: external["description"].as_str().map(|s| s.to_string()),
                thumbnail: external["thumb"].as_str().map(|s| s.to_string()),
            });
        } else if embed_type.contains("video") {
            if let Some(playlist) = embed.get("playlist").and_then(|v| v.as_str()) {
                media.push(MediaAttachment {
                    url: playlist.to_string(),
                    thumbnail_url: embed
                        .get("thumbnail")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    mime_type: Some("video/*".to_string()),
                    width: None,
                    height: None,
                    alt_text: None,
                });
            }
        }

        // Handle record embeds (quotes)
        if embed_type.contains("record") {
            if let Some(record_val) = embed.get("record") {
                if let Some(quote_uri) = record_val["uri"].as_str() {
                    if !quote_uri.is_empty() {
                        embeds.push(EmbedInfo {
                            kind: "quote".to_string(),
                            url: quote_uri.to_string(),
                            title: None,
                            description: None,
                            thumbnail: None,
                        });
                    }
                }
            }
        }

        // Handle recordWithMedia
        if embed_type.contains("recordWithMedia") {
            if let Some(media_embed) = embed.get("media") {
                let media_type = media_embed["$type"].as_str().unwrap_or("");
                if media_type.contains("images") {
                    if let Some(images) = media_embed.get("images").and_then(|v| v.as_array()) {
                        for img in images {
                            let fullsize = img["fullsize"]
                                .as_str()
                                .or_else(|| img["image"]["ref"]["$link"].as_str())
                                .unwrap_or("");
                            let thumb = img["thumb"].as_str().unwrap_or("");
                            let alt = img["alt"].as_str().unwrap_or("");
                            if !fullsize.is_empty() {
                                media.push(MediaAttachment {
                                    url: fullsize.to_string(),
                                    thumbnail_url: Some(thumb.to_string())
                                        .filter(|t| !t.is_empty()),
                                    mime_type: Some("image/*".to_string()),
                                    width: None,
                                    height: None,
                                    alt_text: Some(alt.to_string()).filter(|t| !t.is_empty()),
                                });
                            }
                        }
                    }
                } else if media_type.contains("video") {
                    if let Some(playlist) =
                        media_embed.get("playlist").and_then(|v| v.as_str())
                    {
                        media.push(MediaAttachment {
                            url: playlist.to_string(),
                            thumbnail_url: media_embed
                                .get("thumbnail")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string()),
                            mime_type: Some("video/*".to_string()),
                            width: None,
                            height: None,
                            alt_text: None,
                        });
                    }
                }
            }
            if let Some(record_val) = embed.get("record") {
                if let Some(quote_uri) = record_val["uri"].as_str() {
                    if !quote_uri.is_empty() {
                        embeds.push(EmbedInfo {
                            kind: "quote".to_string(),
                            url: quote_uri.to_string(),
                            title: None,
                            description: None,
                            thumbnail: None,
                        });
                    }
                }
            }
        }
    }

    let author_url = format!("https://bsky.app/profile/{}", raw_handle);

    let mut built = FeedPost {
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
        display_name: None,
        action_text: None,
        group_name: None,
        reaction_counts: None,
        user_reaction: None,
        cid: Some(cid.to_string()),
        author_url: Some(author_url),
        reposted_by,
        boosted_by: None,
        quoted_post_uri,
        is_reshare: Some(false),
        original_post: None,
        is_own: None,
        is_following: None,
        follow_pending: None,
        cross_posts: vec![],
        matched_sources: vec![],
        labels: vec![],
        nsfw: false,
        author_external_id: Some(author_did.to_string()),
    };
    built.labels = extract_post_labels(post);
    built.nsfw = crate::api::feed::filter::is_nsfw_content(&built.content, &built.labels);
    Some(built)
}

/// Normalize a Mastodon post from the API (timeline, trending).
pub fn normalize_mastodon_api_post(raw: &serde_json::Value) -> Option<FeedPost> {
    // Skip reply statuses
    let in_reply_to = raw["in_reply_to_id"].as_str();
    if in_reply_to.is_some_and(|s| !s.is_empty()) {
        return None;
    }

    // Handle boost/reblog: if status has a reblog field, use the reblog's content
    let (boosted_by, status) =
        if let Some(reblog) = raw.get("reblog").filter(|v| !v.is_null()) {
            let booster = raw["account"]["acct"]
                .as_str()
                .map(|s| format!("@{}", s));
            (booster, reblog)
        } else {
            (None, raw)
        };

    // NSFW: Mastodon's sensitive flag feeds the nsfw mark (blur-by-default).
    let sensitive = status["sensitive"].as_bool().unwrap_or(false);
    let id = status["id"]
        .as_str()
        .or_else(|| status["uri"].as_str())?;
    let content_html = status["content"].as_str().unwrap_or("");
    let content = strip_html(content_html);
    let created_at = status["created_at"].as_str().unwrap_or("");

    let account = status.get("account")?;
    let raw_handle = account["acct"].as_str().unwrap_or("unknown");
    let handle = format_handle(raw_handle, "mastodon");
    let display_name = account["display_name"]
        .as_str()
        .filter(|s| !s.is_empty());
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
                    mime_type: Some(
                        if mtype == "gifv" {
                            "image/gif"
                        } else {
                            "image/*"
                        }
                        .to_string(),
                    ),
                    width: m["meta"]["original"]["width"].as_u64().map(|w| w as u32),
                    height: m["meta"]["original"]["height"].as_u64().map(|h| h as u32),
                    alt_text: Some(alt.to_string()).filter(|t| !t.is_empty()),
                });
            } else if mtype == "video" || mtype == "audio" {
                media.push(MediaAttachment {
                    url: url.to_string(),
                    thumbnail_url: Some(preview.to_string()).filter(|t| !t.is_empty()),
                    mime_type: Some(
                        if mtype == "video" {
                            "video/mp4"
                        } else {
                            "audio/*"
                        }
                        .to_string(),
                    ),
                    width: m["meta"]["original"]["width"].as_u64().map(|w| w as u32),
                    height: m["meta"]["original"]["height"].as_u64().map(|h| h as u32),
                    alt_text: Some(alt.to_string()).filter(|t| !t.is_empty()),
                });
            }
        }
    }

    // Check for card (link preview)
    if let Some(card) = status.get("card") {
        if card["url"].as_str().is_some_and(|u| !u.is_empty()) {
            embeds.push(EmbedInfo {
                kind: "link".to_string(),
                url: card["url"].as_str().unwrap_or("").to_string(),
                title: card["title"].as_str().map(|s| s.to_string()),
                description: card["description"].as_str().map(|s| s.to_string()),
                thumbnail: card["image"].as_str().map(|s| s.to_string()),
            });
        }
    }

    // Quote post (Mastodon 4.x+ / some instances)
    let quoted_post_uri = status
        .get("quote_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| {
            status
                .get("quote")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
        });

    let effective_url = if boosted_by.is_some() {
        raw["url"]
            .as_str()
            .or_else(|| status["url"].as_str())
    } else {
        url
    };

    let author_url = account["url"].as_str().map(|s| s.to_string());

    let mut built = FeedPost {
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
        author_url,
        reposted_by: None,
        boosted_by,
        quoted_post_uri,
        is_reshare: Some(false),
        original_post: None,
        is_own: None,
        is_following: None,
        follow_pending: None,
        cross_posts: vec![],
        matched_sources: vec![],
        labels: vec![],
        nsfw: false,
        author_external_id: account["id"].as_str().map(|s| s.to_string()),
    };
    if sensitive {
        built.labels.push("nsfw".to_string());
    }
    built.nsfw = crate::api::feed::filter::is_nsfw_content(&built.content, &built.labels);
    Some(built)
}

/// Format a raw handle with platform-specific prefix.
pub fn format_handle(raw_handle: &str, source: &str) -> String {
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

/// Strip HTML tags and decode common entities.
pub fn strip_html(html: &str) -> String {
    let with_newlines = html
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("</p><p>", "\n\n")
        .replace("</p>", "\n")
        .replace("<p>", "")
        .replace("</div><div>", "\n")
        .replace("</div>", "\n")
        .replace("<div>", "");

    let mut result = String::new();
    let mut in_tag = false;
    for c in with_newlines.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => result.push(c),
            _ => {}
        }
    }
    result
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("\n\n\n", "\n\n")
        .trim()
        .to_string()
}

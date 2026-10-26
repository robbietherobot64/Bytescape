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

/// Content-type bucket for the feed type filter (the FE emoji selector).
/// Posts classify by embed shape; any other record type classifies by NSID
/// keywords so custom lexicons (events, marketplace, streams, lists) surface
/// in the feed before we build dedicated modules. `uri` is at://did/collection/rkey.
pub fn classify_content(
    uri: &str,
    content: &str,
    media: &[MediaAttachment],
    embeds: &[EmbedInfo],
) -> &'static str {
    // Segment 3 of the at:// URI is the collection NSID.
    let collection = uri.split('/').nth(3).unwrap_or("app.bsky.feed.post");
    if collection != "app.bsky.feed.post" {
        let c = collection.to_ascii_lowercase();
        return if c.contains("calendar") || c.contains("event") || c.contains("rsvp") {
            "event"
        } else if c.contains("market") || c.contains("listing") || c.contains("classified")
            || c.contains("forsale") || c.contains("sale") || c.contains("offer")
            || c.contains("shop") || c.contains("trade") || c.contains("store") {
            "market"
        } else if c.contains("stream") || c.contains("live") || c.contains("broadcast") {
            "live"
        } else if c.contains("article") || c.contains("blog") || c.contains("longform")
            || c.contains("essay") || c.contains("newsletter") || c.contains("document") {
            "blog"
        } else if c.contains("audio") || c.contains("podcast") || c.contains("song")
            || c.contains("track") || c.contains("music") || c.contains("album")
            || c.contains("scrobble") || c.contains("sound") || c.contains("play") {
            "audio"
        } else if c.contains("poll") || c.contains("vote") {
            "poll"
        } else if c.contains("generator") || c.contains("list") || c.contains("starterpack") {
            "list"
        } else if c.contains("feed.post") || c.contains("microblog") || c.contains("note")
            || c.contains("content") {
            "text"
        } else {
            "other"
        };
    }
    // app.bsky.feed.post: embed shape wins over text length.
    if media.iter().any(|m| m.mime_type.as_deref().map_or(false, |mt| mt.starts_with("video/")))
        || embeds.iter().any(|e| e.kind == "video" || e.kind == "youtube") {
        "video"
    } else if embeds.iter().any(|e| e.kind == "soundcloud" || e.kind == "bandcamp" || e.kind == "audio") {
        "audio"
    } else if !media.is_empty() {
        "image"
    } else if embeds.iter().any(|e| e.kind == "link") {
        "link"
    } else if content.len() > 500 {
        "long"
    } else {
        "short"
    }
}

/// Native Bytescape event -> feed post. Events live in their own module
/// (events/rsvps tables) but are first-class feed content (the bucket).
pub fn event_row_to_feed_post(row: crate::db::events::EventRow) -> FeedPost {
    let when = row.start_time.format("%a %b %d, %H:%M UTC").to_string();
    let place = row.location.as_ref().and_then(|l| {
        l.get("name")
            .or_else(|| l.get("address"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    });
    let mut content = format!("{}\n\n\u{1F4C5} {}", row.name, when);
    if let Some(ref w) = place {
        content.push_str(&format!(" \u{00B7} \u{1F4CD} {}", w));
    }
    if let Some(ref c) = row.content {
        if !c.is_empty() {
            content.push_str("\n\n");
            content.push_str(c);
        }
    }
    let media = row
        .picture_url
        .iter()
        .map(|url| MediaAttachment {
            url: url.clone(),
            thumbnail_url: Some(url.clone()),
            mime_type: Some("image/*".to_string()),
            width: None,
            height: None,
            alt_text: Some(row.name.clone()),
        })
        .collect();
    FeedPost {
        id: format!("bytescape:event:{}", row.id),
        source: "bytescape".to_string(),
        author: AuthorInfo {
            handle: row.attributed_to.clone(),
            display_name: None,
            avatar: None,
        },
        content,
        content_type: "event".to_string(),
        media,
        embeds: vec![],
        likes_count: 0,
        shares_count: 0,
        replies_count: 0,
        created_at: row.created_at.to_rfc3339(),
        url: row.source_url.clone(),
        thread_id: None,
        start_time: Some(row.start_time.to_rfc3339()),
        end_time: row.end_time.map(|t| t.to_rfc3339()),
        location: place,
        display_name: Some(row.name.clone()),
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
        matched_sources: vec![],
        labels: vec![],
        nsfw: false,
        author_external_id: None,
    }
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
    // Posts require a handle (skip junk). Generic records (events, listings,
    // custom lexicons) surface with the DID as handle — their authors have no
    // handle in the index and must not be dropped.
    let handle = author_handle.filter(|s| !s.is_empty()).or_else(|| {
        if uri.split('/').nth(3) != Some("app.bsky.feed.post") {
            Some(author_did.clone())
        } else {
            None
        }
    })?;

    let content = text.unwrap_or_default();
    let (media, embed_info) = match embeds {
        Some(ref emb) => parse_bluesky_embeds(emb, &author_did),
        None => (Vec::new(), Vec::new()),
    };

    let ct = classify_content(&uri, &content, &media, &embed_info).to_string();
    Some(FeedPost {
        id: uri.clone(),
        source: "bluesky".to_string(),
        author: AuthorInfo {
            handle: format_handle(&handle),
            display_name: None,
            avatar: None,
        },
        content,
        content_type: ct,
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
        .map(format_handle);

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
    let handle = format_handle(raw_handle);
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
        content_type: classify_content(uri.unwrap_or(cid), &text, &media, &embeds).to_string(),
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
    // Fold image/external alt text into the NSFW check — spam packs explicit
    // descriptions there while keeping labels and tags clean.
    let mut check_text = built.content.clone();
    for ptr in ["/embed/images", "/record/embed/images"] {
        if let Some(arr) = post.pointer(ptr).and_then(|v| v.as_array()) {
            for img in arr {
                if let Some(alt) = img.get("alt").and_then(|v| v.as_str()) {
                    check_text.push(' ');
                    check_text.push_str(alt);
                }
            }
        }
    }
    if let Some(ext) = post
        .pointer("/embed/external")
        .or_else(|| post.pointer("/record/embed/external"))
    {
        for k in ["title", "description"] {
            if let Some(s) = ext.get(k).and_then(|v| v.as_str()) {
                check_text.push(' ');
                check_text.push_str(s);
            }
        }
    }
    built.nsfw = crate::api::feed::filter::is_nsfw_content(&check_text, &built.labels);
    Some(built)
}

/// Display handle: plain `@name` with no PDS suffix. Unresolvable sentinels
/// (`handle.invalid`) map to "unknown" — FeedFilters drops those posts per the
/// long-standing "no @unknown" policy.
pub fn format_handle(raw_handle: &str) -> String {
    let bare = raw_handle.trim_start_matches('@').split('@').next().unwrap_or("");
    if bare.is_empty() || bare == "handle.invalid" {
        "@unknown".to_string()
    } else {
        format!("@{}", bare)
    }
}

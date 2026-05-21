//! Feed aggregation — merges multiple content sources into one unified timeline.
//!
//! This module implements the "All" tab in Bytescape's feed view. It provides
//! the Tauri command `get_timeline_unified` which merges posts from three
//! distinct sources into a single, chronologically-sorted, deduplicated feed.
//!
//! ## How It Works
//!
//! 1. **Parallel fetch** — Three async futures run concurrently via `tokio::join!`:
//!    the live Bluesky following-timeline, any subscribed custom/algorithm feeds,
//!    and the local vault (redb) for imported/archived items.
//! 2. **Normalization** — Each source returns its own type (`BlueskyImportedPost`,
//!    `BytescapeItem`); `From` impls convert everything into `FeedEntry`, the
//!    universal frontend container.
//! 3. **Vault dedup** — Before merging, live posts that already exist in the vault
//!    are removed so the vault's richer metadata (audiences, share_history) wins.
//! 4. **Post-merge filter** — An optional `source_filter` prunes the combined list
//!    to a single platform (e.g., only Facebook imports).
//! 5. **Sort + global dedup** — The merged feed is sorted newest-first, then
//!    deduplicated using composite keys that distinguish reposts from originals.
//!
//! ## Tech Debt
//!
//! - Vault dedup logic is duplicated in the `has_custom` and `!has_custom` branches;
//!   should be extracted into a helper function.
//! - Source detection heuristic in `From<BlueskyImportedPost>` (checking URI for
//!   "/statuses/" or "acct:" prefix) is fragile — should use an explicit source field.
//! - Pagination is inconsistent: Bluesky uses cursor-based, vault uses offset-based,
//!   custom feeds have no pagination at all in this path.
//!
//! ## Related Files
//!
//! - `commands/import.rs` — `get_timeline()` and `get_unified_feed()` network calls
//! - `models/mod.rs` — `FeedEntry`, `BytescapeItem`, `Audience`, classification logic
//! - `connectors/bluesky.rs` — `BlueskyImportedPost` intermediate type
//! - `db/vault.rs` — `list_my_items_paged()` vault query used by the vault future

use tauri::State;
use serde::{Deserialize, Serialize};
use base64::Engine;
use crate::AppState;
use crate::models::{FeedEntry, FeedPage, BytescapeItem, Audience, audiences_from_legacy, classify_feed_entry};
use crate::connectors::bluesky::BlueskyImportedPost;

// ═══════════════════════════════════════════════════════════════════════════════
// Linked Feed Sources — Platform connection status for source toggle pills
// ═══════════════════════════════════════════════════════════════════════════════

/// A connected platform that can contribute to the Following tab feed.
#[derive(Debug, Serialize, Clone)]
pub struct LinkedFeedSource {
    /// Platform identifier ("bluesky", "mastodon")
    pub id: String,
    /// Human-readable label ("Bluesky", "Mastodon")
    pub label: String,
    /// User handle on this platform ("@user.bsky.social" or "@user@mastodon.social")
    pub handle: String,
    /// Whether the platform has a valid, active session
    pub connected: bool,
}

/// Returns all platform connections available for feed source filtering.
///
/// The frontend uses this to render source toggle pills on the Following tab.
/// Each entry indicates whether the platform is connected and the user's handle.
///
/// # IPC
/// Frontend: `invoke('get_linked_feed_sources')`
#[tauri::command]
pub async fn get_linked_feed_sources(
    state: State<'_, AppState>,
) -> Result<Vec<LinkedFeedSource>, String> {
    let mut sources = Vec::new();

    // Bluesky
    match state.keychain.load_session() {
        Ok(Some((did, _jwt))) => {
            // Try to get the handle from the DID
            let handle = if did.starts_with("did:plc:") {
                // Use DID as fallback; the frontend can resolve the handle
                did.clone()
            } else {
                did.clone()
            };
            sources.push(LinkedFeedSource {
                id: "bluesky".into(),
                label: "Bluesky".into(),
                handle: format!("@{}", handle),
                connected: true,
            });
        }
        _ => {
            sources.push(LinkedFeedSource {
                id: "bluesky".into(),
                label: "Bluesky".into(),
                handle: String::new(),
                connected: false,
            });
        }
    }

    // Mastodon
    match crate::connectors::archived::mastodon::get_session_from_keychain(&state.keychain) {
        Ok(session) => {
            sources.push(LinkedFeedSource {
                id: "mastodon".into(),
                label: "Mastodon".into(),
                handle: format!("@{}", session.acct),
                connected: true,
            });
        }
        Err(_) => {
            sources.push(LinkedFeedSource {
                id: "mastodon".into(),
                label: "Mastodon".into(),
                handle: String::new(),
                connected: false,
            });
        }
    }

    // Forums (Lemmy, mbin, PieFed) — one toggle per linked account
    if let Ok(accounts) = state.keychain.list_linked_accounts() {
        let forum_labels: std::collections::HashMap<&str, &str> = [
            ("lemmy", "Lemmy"),
            ("mbin", "mbin"),
            ("piefed", "PieFed"),
        ].into_iter().collect();

        for acc in accounts {
            if let Some(label) = forum_labels.get(acc.protocol.as_str()) {
                sources.push(LinkedFeedSource {
                    id: acc.protocol.clone(),
                    label: label.to_string(),
                    handle: format!("@{}", acc.display_handle),
                    connected: acc.active,
                });
            }
        }
    }

    Ok(sources)
}

// ═══════════════════════════════════════════════════════════════════════════════
// Type Conversions — Source-specific types → universal FeedEntry
// ═══════════════════════════════════════════════════════════════════════════════

// === BlueskyImportedPost → FeedEntry ===
//
// Converts the Bluesky-specific intermediate type into the universal FeedEntry
// container consumed by the frontend.
//
// For reposts:
//   - `author_*` fields refer to the ORIGINAL post's author (whose content is shown).
//   - `reposted_by` / `reposted_by_handle` identify who reposted it.
//   - `timestamp` is already set to the repost time by `parse_feed_item`.
//
// For quote posts:
//   - `quoted_post` contains the recursively-converted inner post.

impl From<BlueskyImportedPost> for FeedEntry {
    fn from(post: BlueskyImportedPost) -> Self {
        // Build parallel media arrays.
        let media_urls = if let Some(ref v) = post.video_url {
            vec![v.clone()]
        } else {
            post.image_urls.clone()
        };

        let media_kinds = if post.video_url.is_some() {
            vec!["video".to_string()]
        } else {
            post.image_urls.iter().map(|_| "image".to_string()).collect()
        };

        let media_thumbnails = if let Some(ref t) = post.video_thumbnail {
            vec![t.clone()]
        } else {
            vec![]
        };

        // Detect source from URI — Mastodon adapter encodes "https://{instance}/statuses/{id}"
        let source = if post.uri.starts_with("lemmy:") {
            "lemmy".to_string()
        } else if post.uri.starts_with("mbin:") {
            "mbin".to_string()
        } else if post.uri.starts_with("piefed:") {
            "piefed".to_string()
        } else if (post.uri.contains("/statuses/") && post.uri.starts_with("https://"))
            || post.author_did.starts_with("acct:")
        {
            "mastodon".to_string()
        } else {
            "bluesky".to_string()
        };
        let audience = if source == "mastodon" {
            vec![Audience::Local, Audience::Activitypub]
        } else {
            vec![Audience::Local, Audience::Bluesky]
        };

        let mut entry = FeedEntry {
            id: post.uri.clone(),
            cid: Some(post.cid.clone()),
            viewer_like: post.viewer_like,
            viewer_repost: post.viewer_repost,
            timestamp: post.created_at,
            content: post.text,
            author_did: Some(post.author_did),
            author_handle: Some(post.author_handle),
            author_avatar: post.author_avatar,
            source: source.clone(),
            media_urls,
            media_thumbnails,
            media_kinds,
            media_mimes: vec![],
            link_url: post.external_url,
            link_title: post.external_title,
            link_description: post.external_description,
            link_thumbnail: post.external_thumb,
            like_count: post.like_count,
            reply_count: post.reply_count,
            repost_count: post.repost_count,
            reposted_by: post.reposted_by,
            community_id: None,
            community_name: None,
            upvote_count: None,
            downvote_count: None,
            reposted_by_handle: post.reposted_by_handle,
            reply_parent_handle: post.reply_parent_handle,
            reply_parent_uri: post.reply_parent_uri,
            quoted_post: post.quoted_post.map(|q| Box::new(FeedEntry::from(*q))),
            item_type: None,
            syndication_status: None,
            audiences: audience,
            share_history: vec![
                crate::models::SyndicationEvent {
                    platform: source,
                    uri: post.uri.clone(),
                    timestamp: post.created_at as u64,
                    active: true,
                }
            ],
            location: None,
            tagged_people: vec![],
            title: None,
            original_url: Some(post.uri),
        };
        // Classify based on content (links, media, text length) instead of hardcoding Status
        entry.item_type = Some(classify_feed_entry(&entry));
        entry
    }
}

// === BytescapeItem → FeedEntry ===
//
// Converts a local vault item into the universal FeedEntry container.
// Media blobs are resolved to `blob:{hash}` URIs for the frontend asset protocol.
// Media kinds are inferred from MIME types, with a fallback for HLS videos that
// lack a stored MIME (see the Video-type guard below).

impl From<BytescapeItem> for FeedEntry {
    fn from(item: BytescapeItem) -> Self {
        let media_urls: Vec<String> = if !item.media_blobs.is_empty() {
            item.media_blobs.into_iter().map(|b| {
                if b.starts_with("blob:") || b.starts_with("http") || b.contains('/') { b } else { format!("blob:{}", b) }
            }).collect()
        } else {
            item.media_paths.clone()
        };

        let media_thumbnails: Vec<String> = if !item.thumbnail_blobs.is_empty() {
            item.thumbnail_blobs.into_iter().map(|b| {
                if b.starts_with("blob:") || b.starts_with("http") || b.contains('/') { b } else { format!("blob:{}", b) }
            }).collect()
        } else if let Some(ref img) = item.preview_img {
            // Vault items rarely have thumbnail_blobs. Fall back to preview_img
            // (the item's preview image from the original platform, if any).
            if !img.is_empty() { vec![img.clone()] } else { vec![] }
        } else {
            vec![]
        };

        let mut media_kinds = Vec::new();
        for mime in &item.media_mimes {
            if mime.starts_with("video/") { media_kinds.push("video".to_string()); }
            else if mime.starts_with("audio/") { media_kinds.push("audio".to_string()); }
            else if mime == "application/pdf" { media_kinds.push("pdf".to_string()); }
            else if mime.starts_with("image/") { media_kinds.push("image".to_string()); }
            else { media_kinds.push("unknown".to_string()); }
        }
        while media_kinds.len() < media_urls.len() {
            media_kinds.push("unknown".to_string());
        }
        // Override "unknown" entries for Video items — vault videos often have
        // empty media_mimes (MIME wasn't stored during import), causing the
        // while-loop above to fill media_kinds with "unknown". The frontend
        // treats "unknown" as "image", making videos invisible. Fix: if the
        // item_type is Video, promote all "unknown" slots to "video".
        if item.item_type == crate::models::BytescapeType::Video {
            for kind in &mut media_kinds {
                if kind == "unknown" {
                    *kind = "video".to_string();
                }
            }
            // If media_kinds is still empty (no media_urls either), inject one
            if media_kinds.is_empty() {
                media_kinds.push("video".to_string());
            }
        }

        FeedEntry {
            id: item.id.clone(),
            cid: None,
            viewer_like: None,
            viewer_repost: None,
            timestamp: item.original_timestamp,
            content: item.content,
            author_did: item.author_did,
            author_handle: item.author_handle,
            author_avatar: item.author_avatar,
            source: item.source,
            media_urls,
            media_thumbnails,
            media_kinds,
            media_mimes: item.media_mimes,
            link_url: item.link_url,
            link_title: item.title.clone(),
            link_description: None,
            link_thumbnail: item.preview_img,
            like_count: item.like_count,
            reply_count: item.reply_count,
            repost_count: item.repost_count,
            reposted_by: item.reposted_by_did,
            community_id: item.community_id,
            community_name: item.community_name,
            upvote_count: item.upvote_count,
            downvote_count: item.downvote_count,
            reposted_by_handle: item.reposted_by_handle,
            reply_parent_handle: item.reply_parent_handle.clone(),
            reply_parent_uri: item.reply_parent_uri.clone(),
            quoted_post: None,
            item_type: Some(item.item_type),
            syndication_status: Some(item.syndication_status.clone()),
            audiences: if item.audiences.is_empty() {
                audiences_from_legacy(&item.syndication_status, &item.syndicated_uri)
            } else {
                item.audiences.clone()
            },
            share_history: if item.share_history.is_empty() {
                crate::models::share_history_from_legacy(&item.syndicated_uris, &item.syndicated_at, &item.syndicated_uri, &item.syndication_status)
            } else {
                item.share_history.clone()
            },
            location: item.location,
            tagged_people: item.tagged_people,
            title: item.title,
            original_url: item.url,
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Response Types
// ═══════════════════════════════════════════════════════════════════════════════

// Response type: FeedPage (defined in crate::models)
// Replaces the old UnifiedFeedResponse with a standardized shape
// shared across all feed commands: { items, cursor, has_more }.

// ═══════════════════════════════════════════════════════════════════════════════
// Main Aggregation Command
// ═══════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct UnifiedCursorV1 {
    timeline_cursor: Option<String>,
    vault_offset: usize,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct UnifiedCursorEnvelope {
    v: u8,
    timeline_cursor: Option<String>,
    vault_offset: usize,
}

#[derive(Debug, Clone, Copy)]
enum UnifiedMediaFilter {
    All,
    Images,
    Video,
    Short,
    Long,
    Articles,
}

impl UnifiedMediaFilter {
    fn parse(input: Option<String>) -> Self {
        match input
            .as_deref()
            .unwrap_or("all")
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "images" | "image" => Self::Images,
            "video" | "videos" => Self::Video,
            "short" | "shorts" => Self::Short,
            "long" => Self::Long,
            "articles" | "article" => Self::Articles,
            _ => Self::All,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Images => "images",
            Self::Video => "video",
            Self::Short => "short",
            Self::Long => "long",
            Self::Articles => "articles",
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct UnifiedFeedDiagnostics {
    pub decoded_timeline_cursor_present: bool,
    pub decoded_vault_offset: usize,
    pub source_contributions: UnifiedSourceContributions,
    pub dedupe_drop_count: usize,
    pub post_filter_retained_count: usize,
    pub media_filter: String,
    pub output_count: usize,
    pub output_has_more: bool,
    pub output_cursor: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct UnifiedSourceContributions {
    pub timeline_count: usize,
    pub custom_count: usize,
    pub vault_count: usize,
}

struct UnifiedFeedOutcome {
    page: FeedPage,
    diagnostics: UnifiedFeedDiagnostics,
}

fn decode_unified_cursor(cursor: Option<String>, legacy_vault_offset: Option<usize>) -> UnifiedCursorV1 {
    let Some(raw) = cursor else {
        return UnifiedCursorV1 {
            timeline_cursor: None,
            vault_offset: legacy_vault_offset.unwrap_or(0),
        };
    };

    let parsed = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(raw.as_bytes())
        .ok()
        .and_then(|bytes| serde_json::from_slice::<UnifiedCursorEnvelope>(&bytes).ok())
        .filter(|env| env.v == 1)
        .map(|env| UnifiedCursorV1 {
            timeline_cursor: env.timeline_cursor,
            vault_offset: env.vault_offset,
        });

    parsed.unwrap_or(UnifiedCursorV1 {
        timeline_cursor: Some(raw),
        vault_offset: legacy_vault_offset.unwrap_or(0),
    })
}

fn encode_unified_cursor(cursor: &UnifiedCursorV1) -> Option<String> {
    let payload = UnifiedCursorEnvelope {
        v: 1,
        timeline_cursor: cursor.timeline_cursor.clone(),
        vault_offset: cursor.vault_offset,
    };
    let bytes = serde_json::to_vec(&payload).ok()?;
    Some(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}

fn dedupe_against_vault(feed: &mut Vec<FeedEntry>, vault_entries: &[FeedEntry]) {
    let vault_uris: std::collections::HashSet<String> = vault_entries.iter()
        .flat_map(|v| {
            let mut uris = Vec::new();
            for event in &v.share_history {
                if event.active {
                    uris.push(event.uri.clone());
                }
            }
            if let Some(ref url) = v.original_url {
                if !url.is_empty() {
                    uris.push(url.clone());
                }
            }
            uris
        })
        .collect();

    feed.retain(|entry| {
        if entry.reposted_by.is_some() {
            return true;
        }
        let uri = entry.original_url.as_ref().unwrap_or(&entry.id);
        !vault_uris.contains(uri) && !vault_uris.contains(&entry.id)
    });
}

fn has_video_media(entry: &FeedEntry) -> bool {
    if entry.media_kinds.iter().any(|k| {
        let k = k.to_ascii_lowercase();
        k == "video" || k == "short" || k == "long"
    }) {
        return true;
    }
    if entry.media_mimes.iter().any(|m| m.to_ascii_lowercase().starts_with("video/")) {
        return true;
    }
    if let Some(kind) = entry.item_type {
        if kind == crate::models::BytescapeType::Video {
            return true;
        }
    }
    entry.media_urls.iter().any(|u| {
        let l = u.to_ascii_lowercase();
        l.contains(".mp4") || l.contains(".mov") || l.contains(".webm") || l.contains(".m3u8")
    })
}

fn has_image_media(entry: &FeedEntry) -> bool {
    if entry.media_kinds.iter().any(|k| k.eq_ignore_ascii_case("image")) {
        return true;
    }
    if entry.media_mimes.iter().any(|m| m.to_ascii_lowercase().starts_with("image/")) {
        return true;
    }
    entry.media_urls.iter().any(|u| {
        let l = u.to_ascii_lowercase();
        l.contains(".jpg") || l.contains(".jpeg") || l.contains(".png") || l.contains(".gif") || l.contains(".webp")
    })
}

fn is_article_like(entry: &FeedEntry) -> bool {
    if let Some(kind) = entry.item_type {
        return kind == crate::models::BytescapeType::Article;
    }
    entry.link_url.as_ref().map(|u| !u.is_empty()).unwrap_or(false)
}

fn matches_media_filter(entry: &FeedEntry, filter: UnifiedMediaFilter) -> bool {
    match filter {
        UnifiedMediaFilter::All => true,
        UnifiedMediaFilter::Images => has_image_media(entry),
        UnifiedMediaFilter::Video => has_video_media(entry),
        UnifiedMediaFilter::Short => has_video_media(entry),
        UnifiedMediaFilter::Long => has_video_media(entry),
        UnifiedMediaFilter::Articles => is_article_like(entry),
    }
}

fn deterministic_tie_breaker(entry: &FeedEntry) -> (&str, &str) {
    let secondary = entry.original_url.as_deref().unwrap_or("");
    (secondary, entry.id.as_str())
}

async fn build_timeline_unified_page(
    state: State<'_, AppState>,
    tags: Vec<String>,
    feed_uris: Vec<String>,
    limit: Option<u8>,
    cursor: Option<String>,
    vault_offset: Option<usize>,
    source_filter: Option<String>,
    media_filter: Option<String>,
) -> Result<UnifiedFeedOutcome, String> {
    #[cfg(debug_assertions)]
    let t_start = std::time::Instant::now();

    let mut feed: Vec<FeedEntry> = Vec::new();
    let page_limit = limit.unwrap_or(50).max(1) as usize;
    let decoded_cursor = decode_unified_cursor(cursor, vault_offset);

    // Normalize source filter (keep "all" equivalent to None)
    let source_filter = source_filter
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty() && s != "all");
    let media_filter = UnifiedMediaFilter::parse(media_filter);

    // Feed cache TTL — 30 seconds balances freshness vs speed.
    let cache_ttl = std::time::Duration::from_secs(30);

    let owner_dids = state.keychain.all_owner_dids().unwrap_or_default();

    // Prepare vault future (runs in parallel with network futures, with timeout)
    let db_manager_clone = state.db_manager.clone();
    let owner_dids_clone = owner_dids.clone();
    let vault_source_filter = source_filter.clone();
    let vault_offset_val = decoded_cursor.vault_offset;
    let vault_fut = async move {
        if owner_dids_clone.is_empty() {
            return (Vec::new(), 0usize, false);
        }
        let db_guard = match tokio::time::timeout(
            std::time::Duration::from_secs(5),
            db_manager_clone.read(),
        ).await {
            Ok(guard) => guard,
            Err(_) => return (Vec::new(), 0usize, false),
        };
        let Some(db) = db_guard.as_ref() else {
            return (Vec::new(), 0usize, false);
        };
        match db
            .list_my_items_paged(
                &owner_dids_clone,
                vault_source_filter.as_deref(),
                page_limit,
                vault_offset_val,
            )
            .await
        {
            Ok((items, total)) => {
                let fetched = items.len();
                let has_more = vault_offset_val + fetched < total;
                (
                    items.into_iter().map(FeedEntry::from).collect::<Vec<_>>(),
                    fetched,
                    has_more,
                )
            }
            Err(_) => (Vec::new(), 0usize, false),
        }
    };

    // Timeline + optional custom feeds
    let has_custom = !tags.is_empty() || !feed_uris.is_empty();
    let skip_network = source_filter
        .as_deref()
        .map(|sf| {
            sf != "bluesky"
                && sf != "mastodon"
                && sf != "piefed"
                && sf != "lemmy"
                && sf != "mbin"
                && sf != "forums"
        })
        .unwrap_or(false);

    let cache_key_timeline = format!(
        "timeline:{}:{}",
        source_filter.as_deref().unwrap_or("all"),
        decoded_cursor.timeline_cursor.as_deref().unwrap_or("first")
    );

    let cached_timeline = if decoded_cursor.timeline_cursor.is_none() && !skip_network {
        state.feed_cache.get(&cache_key_timeline, cache_ttl).await
    } else {
        None
    };

    let timeline_cursor_for_fetch = decoded_cursor.timeline_cursor.clone();
    let timeline_fut = async {
        if skip_network {
            return Ok((Vec::new(), None));
        }
        if let Some(cached) = cached_timeline {
            if let Ok(posts) = serde_json::from_value::<Vec<BlueskyImportedPost>>(
                cached.get("posts").cloned().unwrap_or_default(),
            ) {
                let nc = cached
                    .get("cursor")
                    .and_then(|c| c.as_str())
                    .map(|s| s.to_string());
                return Ok((posts, nc));
            }
        }

        let result = crate::commands::import::get_timeline(
            state.clone(),
            limit,
            timeline_cursor_for_fetch.clone(),
        )
        .await;

        if timeline_cursor_for_fetch.is_none() {
            if let Ok((ref posts, ref nc)) = result {
                let cache_val = serde_json::json!({ "posts": posts, "cursor": nc });
                state.feed_cache.set(&cache_key_timeline, cache_val).await;
            }
        }
        result
    };

    let mut source_contrib = UnifiedSourceContributions::default();
    let mut next_timeline_cursor: Option<String> = None;
    let (vault_page_fetched, vault_has_more) = if has_custom && !skip_network {
        let custom_source_filter = source_filter.clone();
        // Wrap custom feed fetch with 20s timeout so it can't block the entire pipeline
        let custom_fut = tokio::time::timeout(
            std::time::Duration::from_secs(8),
            crate::commands::import::get_unified_feed(
                state.clone(),
                tags,
                feed_uris,
                page_limit as u16,
                None,
                custom_source_filter,
            ),
        );

        let (timeline_result, custom_result, vault_result) = tokio::join!(timeline_fut, custom_fut, vault_fut);

        if let Ok((posts, nc)) = timeline_result {
            source_contrib.timeline_count = posts.len();
            next_timeline_cursor = nc;
            feed.extend(posts.into_iter().map(FeedEntry::from));
        }

        // custom_result is Result<Result<...>, Elapsed>
        if let Ok(Ok((posts, _))) = custom_result {
            source_contrib.custom_count = posts.len();
            feed.extend(posts.into_iter().map(FeedEntry::from));
        }

        let (vault_entries, fetched, has_more) = vault_result;
        source_contrib.vault_count = vault_entries.len();
        dedupe_against_vault(&mut feed, &vault_entries);
        feed.extend(vault_entries);
        (fetched, has_more)
    } else {
        let (timeline_result, vault_result) = tokio::join!(timeline_fut, vault_fut);

        if let Ok((posts, nc)) = timeline_result {
            source_contrib.timeline_count = posts.len();
            next_timeline_cursor = nc;
            feed.extend(posts.into_iter().map(FeedEntry::from));
        }

        let (vault_entries, fetched, has_more) = vault_result;
        source_contrib.vault_count = vault_entries.len();
        dedupe_against_vault(&mut feed, &vault_entries);
        feed.extend(vault_entries);
        (fetched, has_more)
    };

    if let Some(ref sf) = source_filter {
        if sf.eq_ignore_ascii_case("forums") {
            feed.retain(|entry| {
                entry.source.eq_ignore_ascii_case("lemmy")
                    || entry.source.eq_ignore_ascii_case("mbin")
                    || entry.source.eq_ignore_ascii_case("piefed")
            });
        } else {
            feed.retain(|entry| entry.source.eq_ignore_ascii_case(sf));
        }
    }

    // Deterministic ordering (timestamp desc + stable tie-breaker)
    feed.sort_by(|a, b| {
        b.timestamp
            .cmp(&a.timestamp)
            .then_with(|| {
                let a_key = deterministic_tie_breaker(a);
                let b_key = deterministic_tie_breaker(b);
                a_key.cmp(&b_key)
            })
    });

    let before_dedupe = feed.len();
    let mut seen = std::collections::HashSet::new();
    feed.retain(|entry| {
        let uri = if !entry.id.is_empty() {
            &entry.id
        } else {
            match entry.original_url.as_deref() {
                Some(u) if !u.is_empty() => u,
                _ => return true,
            }
        };

        let key = match &entry.reposted_by {
            Some(reposter) => format!("repost:{}:{}", reposter, uri),
            None => uri.to_string(),
        };

        if seen.contains(&key) {
            false
        } else {
            seen.insert(key);
            true
        }
    });
    let dedupe_drop_count = before_dedupe.saturating_sub(feed.len());

    // Media filter (post-normalization + dedupe)
    feed.retain(|entry| matches_media_filter(entry, media_filter));
    let post_filter_retained_count = feed.len();

    // Deterministic response window
    if feed.len() > page_limit {
        feed.truncate(page_limit);
    }

    let next_vault_offset = if vault_page_fetched > 0 {
        decoded_cursor.vault_offset + vault_page_fetched
    } else {
        decoded_cursor.vault_offset
    };

    let has_more = next_timeline_cursor.is_some() || vault_has_more;
    let encoded_cursor = if has_more {
        encode_unified_cursor(&UnifiedCursorV1 {
            timeline_cursor: next_timeline_cursor.clone(),
            vault_offset: next_vault_offset,
        })
    } else {
        None
    };

    println!(
        "━━━ FEED_UNIFIED: Pipeline complete in {:?} — {} items (timeline:{}, custom:{}, vault:{}) ━━━",
        t_start.elapsed(),
        feed.len(),
        source_contrib.timeline_count,
        source_contrib.custom_count,
        source_contrib.vault_count,
    );

    let page = FeedPage {
        items: feed,
        cursor: encoded_cursor.clone(),
        has_more,
    };

    let diagnostics = UnifiedFeedDiagnostics {
        decoded_timeline_cursor_present: decoded_cursor.timeline_cursor.is_some(),
        decoded_vault_offset: decoded_cursor.vault_offset,
        source_contributions: source_contrib,
        dedupe_drop_count,
        post_filter_retained_count,
        media_filter: media_filter.as_str().to_string(),
        output_count: page.items.len(),
        output_has_more: page.has_more,
        output_cursor: encoded_cursor,
    };

    Ok(UnifiedFeedOutcome { page, diagnostics })
}

// Merges three sources into one chronological feed:
//   1. Live Bluesky timeline (following feed)
//   2. Custom/subscribed feeds
//   3. Local vault items
//
// Deduplication uses composite keys so that:
//   - A repost of post X by user Y → key "repost:Y:X" (distinct event)
//   - The original post X           → key "X"
//   - Two copies of the same post   → collapsed (same key)

/// Fetches and merges posts from all configured sources into one unified feed.
///
/// This is the primary Tauri IPC command backing the "All" tab in the feed view.
/// It runs three async fetches in parallel (live Bluesky timeline, custom/subscribed
/// feeds, and the local vault), then deduplicates, filters, and sorts the results.
///
/// # Parameters
///
/// - `tags` — Tag filters for custom feed selection (empty = no custom feeds)
/// - `feed_uris` — AT Protocol feed generator URIs to include
/// - `limit` — Max items per network source (default varies by source)
/// - `cursor` — Bluesky pagination cursor from a previous response
/// - `vault_offset` — Offset-based pagination for local vault items
/// - `source_filter` — Optional platform filter (e.g., "bluesky", "facebook")
///
/// # Returns
///
/// A `UnifiedFeedResponse` with the merged items and an optional next cursor.
///
/// # Side Effects
///
/// - Reads from the feed cache (30s TTL) to avoid redundant network calls
/// - Populates the feed cache on cache miss
/// - Reads from the local redb vault via `DbManager`
///
/// # IPC
///
/// Exposed as Tauri command `get_timeline_unified` — called from `useUnifiedFeed` hook.
#[tauri::command]
pub async fn get_timeline_unified(
    state: State<'_, AppState>,
    tags: Vec<String>,
    feed_uris: Vec<String>,
    limit: Option<u8>,
    cursor: Option<String>,
    vault_offset: Option<usize>,
    source_filter: Option<String>,
    media_filter: Option<String>,
) -> Result<FeedPage, String> {
    // Top-level safety timeout: if any sub-source hangs past 25s, return empty feed
    let outcome = tokio::time::timeout(
        std::time::Duration::from_secs(25),
        build_timeline_unified_page(
            state,
            tags,
            feed_uris,
            limit,
            cursor,
            vault_offset,
            source_filter,
            media_filter,
        ),
    ).await;

    match outcome {
        Ok(Ok(page_outcome)) => Ok(page_outcome.page),
        Ok(Err(e)) => {
            println!("━━━ FEED_UNIFIED: Pipeline error — {} ━━━", e);
            Err(e)
        }
        Err(_) => {
            println!("━━━ FEED_UNIFIED: Pipeline timed out after 25s ━━━");
            Err("Feed timed out. Tap Retry to try again.".to_string())
        }
    }
}

/// Explicit diagnostics sampler for unified feed cursor/source behavior.
///
/// Runs the same merge pipeline as `get_timeline_unified` and returns lightweight
/// stats useful for debugging cursor churn and source contribution jitter.
#[tauri::command]
pub async fn get_timeline_unified_diagnostics(
    state: State<'_, AppState>,
    tags: Vec<String>,
    feed_uris: Vec<String>,
    limit: Option<u8>,
    cursor: Option<String>,
    vault_offset: Option<usize>,
    source_filter: Option<String>,
    media_filter: Option<String>,
) -> Result<UnifiedFeedDiagnostics, String> {
    let outcome = build_timeline_unified_page(
        state,
        tags,
        feed_uris,
        limit,
        cursor,
        vault_offset,
        source_filter,
        media_filter,
    )
    .await?;
    Ok(outcome.diagnostics)
}

// ═══════════════════════════════════════════════════════════════════════════════
// Subscription-Backed Feed (B29-10)
// ═══════════════════════════════════════════════════════════════════════════════

/// Fetch a unified feed from subscriptions instead of per-platform connectors.
///
/// This replaces the legacy approach of fetching from each connected platform
/// separately. Instead, it uses the subscription list to fetch outboxes from
/// any fediverse server and merges them into a single timeline.
///
/// # IPC
/// Frontend: `invoke('get_subscription_feed')`
#[tauri::command]
pub async fn get_subscription_feed(
    state: State<'_, AppState>,
    limit: Option<usize>,
    offset: Option<usize>,
    source_filter: Option<String>,
) -> Result<FeedPage, String> {
    let limit = limit.unwrap_or(50);
    let offset = offset.unwrap_or(0);
    
    // Get active subscriptions
    let db_guard = state.db_manager.read().await;
    let subscriptions = if let Some(db) = db_guard.as_ref() {
        db.list_subscriptions().await?
    } else {
        return Err("Database not initialized".to_string());
    };
    drop(db_guard);
    
    // Filter active subscriptions
    let active_subs: Vec<_> = subscriptions.iter()
        .filter(|s| s.active)
        .cloned()
        .collect();
    
    if active_subs.is_empty() {
        return Ok(FeedPage {
            items: Vec::new(),
            cursor: None,
            has_more: false,
        });
    }
    
    // Apply source filter if specified
    let filtered_subs = if let Some(filter) = &source_filter {
        active_subs.into_iter()
            .filter(|s| s.protocol == *filter || s.address.contains(filter))
            .collect()
    } else {
        active_subs
    };
    
    // Fetch outboxes from all subscriptions concurrently
    let fetch_results = crate::activitypub::reader::fetch_multiple_outboxes(
        &state.http_client,
        &filtered_subs,
    ).await;
    
    // Merge all items
    let mut all_entries = Vec::new();
    for (_sub_id, result) in fetch_results {
        if let Ok(fetch_result) = result {
            for item in fetch_result.items {
                all_entries.push(FeedEntry::from(item));
            }
        }
    }
    
    // Also include vault items
    let db_guard = state.db_manager.read().await;
    if let Some(db) = db_guard.as_ref() {
        let (vault_items, _) = db.list_my_items_paged(&[], None, limit * 2, offset).await.unwrap_or_default();
        for item in vault_items {
            all_entries.push(FeedEntry::from(item));
        }
    }
    drop(db_guard);
    
    // Sort by timestamp (newest first)
    all_entries.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    
    // Deduplicate
    let mut seen = std::collections::HashSet::new();
    let mut deduped = Vec::new();
    for entry in all_entries {
        let key = format!("{}:{}", entry.id, entry.source);
        if seen.insert(key) {
            deduped.push(entry);
        }
    }
    
    // Apply pagination
    let total_count = deduped.len();
    let entries: Vec<_> = deduped.into_iter()
        .skip(offset)
        .take(limit)
        .collect();
    
    // Build next cursor
    let has_more = offset + limit < total_count;
    let cursor = if has_more {
        Some((offset + limit).to_string())
    } else {
        None
    };
    
    Ok(FeedPage {
        items: entries,
        cursor,
        has_more,
    })
}

/// List all subscriptions with their fetch status.
///
/// # IPC
/// Frontend: `invoke('list_subscriptions')`
#[tauri::command]
pub async fn list_subscriptions_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<crate::models::Subscription>, String> {
    let db_guard = state.db_manager.read().await;
    if let Some(db) = db_guard.as_ref() {
        db.list_subscriptions().await
    } else {
        Err("Database not initialized".to_string())
    }
}

/// Add a new subscription to follow a person or community.
///
/// # IPC
/// Frontend: `invoke('add_subscription')`
#[tauri::command]
pub async fn add_subscription(
    state: State<'_, AppState>,
    address: String,
    protocol: String,
    label: Option<String>,
) -> Result<crate::models::Subscription, String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    
    let subscription = crate::models::Subscription {
        id: uuid::Uuid::new_v4().to_string(),
        address: address.clone(),
        resolved_url: String::new(),
        protocol,
        label,
        ap_kind: None,
        subscribed_at: now,
        last_fetched_at: 0,
        last_cursor: None,
        active: true,
    };
    
    let db_guard = state.db_manager.read().await;
    if let Some(db) = db_guard.as_ref() {
        db.save_subscription(&subscription).await?;
        Ok(subscription)
    } else {
        Err("Database not initialized".to_string())
    }
}

/// Remove a subscription.
///
/// # IPC
/// Frontend: `invoke('remove_subscription')`
#[tauri::command]
pub async fn remove_subscription(
    state: State<'_, AppState>,
    subscription_id: String,
) -> Result<(), String> {
    let db_guard = state.db_manager.read().await;
    if let Some(db) = db_guard.as_ref() {
        db.remove_subscription(&subscription_id).await
    } else {
        Err("Database not initialized".to_string())
    }
}

/// Community subscription info returned by list_community_subscriptions.
#[derive(Debug, Serialize, Clone)]
pub struct CommunitySubscriptionInfo {
    pub id: String,
    pub name: String,
    pub instance_domain: String,
    pub post_count: u64,
    pub last_fetched_at: u64,
}

/// List all community subscriptions (!community@domain).
///
/// Queries the SUBSCRIPTIONS_TABLE for subscriptions whose `address`
/// starts with `!`, and returns structured metadata per community.
///
/// # IPC
/// Frontend: `invoke('list_community_subscriptions')`
#[tauri::command]
pub async fn list_community_subscriptions(
    state: State<'_, AppState>,
) -> Result<Vec<CommunitySubscriptionInfo>, String> {
    let db_guard = state.db_manager.read().await;
    let db = db_guard.as_ref().ok_or("Database not initialized")?;

    let all = db.list_subscriptions().await?;
    let mut communities = Vec::new();
    for sub in all {
        if !sub.address.starts_with('!') {
            continue;
        }
        // Parse !name@instance
        let inner = sub.address.trim_start_matches('!');
        let parts: Vec<&str> = inner.split('@').collect();
        let name = parts.first().unwrap_or(&"").to_string();
        let instance_domain = parts.get(1).unwrap_or(&"unknown").to_string();
        communities.push(CommunitySubscriptionInfo {
            id: sub.id,
            name,
            instance_domain,
            post_count: 0,
            last_fetched_at: sub.last_fetched_at,
        });
    }
    Ok(communities)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_entry(id: &str, ts: i64, source: &str, media_kind: Option<&str>, item_type: Option<crate::models::BytescapeType>) -> FeedEntry {
        FeedEntry {
            id: id.to_string(),
            timestamp: ts,
            content: String::new(),
            author_did: None,
            author_handle: None,
            author_avatar: None,
            source: source.to_string(),
            cid: None,
            viewer_like: None,
            viewer_repost: None,
            media_urls: vec![],
            media_thumbnails: vec![],
            media_kinds: media_kind.map(|k| vec![k.to_string()]).unwrap_or_default(),
            media_mimes: vec![],
            link_url: None,
            link_title: None,
            link_description: None,
            link_thumbnail: None,
            like_count: None,
            reply_count: None,
            repost_count: None,
            reposted_by: None,
            community_id: None,
            community_name: None,
            upvote_count: None,
            downvote_count: None,
            reposted_by_handle: None,
            reply_parent_handle: None,
            reply_parent_uri: None,
            quoted_post: None,
            item_type,
            syndication_status: None,
            audiences: vec![],
            share_history: vec![],
            location: None,
            tagged_people: vec![],
            title: None,
            original_url: None,
        }
    }

    #[test]
    fn unified_cursor_roundtrip_and_legacy_fallback() {
        let encoded = encode_unified_cursor(&UnifiedCursorV1 {
            timeline_cursor: Some("abc".to_string()),
            vault_offset: 42,
        })
        .expect("encode");

        let decoded = decode_unified_cursor(Some(encoded), Some(0));
        assert_eq!(decoded.timeline_cursor.as_deref(), Some("abc"));
        assert_eq!(decoded.vault_offset, 42);

        // Legacy path: plain timeline cursor should still work.
        let legacy = decode_unified_cursor(Some("legacy-cursor".to_string()), Some(7));
        assert_eq!(legacy.timeline_cursor.as_deref(), Some("legacy-cursor"));
        assert_eq!(legacy.vault_offset, 7);
    }

    #[test]
    fn deterministic_sort_tie_breaker_is_stable() {
        let mut entries = vec![
            make_entry("b", 1000, "bluesky", None, None),
            make_entry("a", 1000, "bluesky", None, None),
            make_entry("c", 1001, "bluesky", None, None),
        ];

        entries.sort_by(|a, b| {
            b.timestamp
                .cmp(&a.timestamp)
                .then_with(|| {
                    let a_key = deterministic_tie_breaker(a);
                    let b_key = deterministic_tie_breaker(b);
                    a_key.cmp(&b_key)
                })
        });

        let ids: Vec<String> = entries.into_iter().map(|e| e.id).collect();
        assert_eq!(ids, vec!["c".to_string(), "a".to_string(), "b".to_string()]);
    }

    #[test]
    fn media_filter_video_includes_video_item_type_fallback() {
        let video_kind = make_entry("vk", 1, "vault", Some("video"), None);
        let video_type = make_entry("vt", 1, "vault", None, Some(crate::models::BytescapeType::Video));
        let image = make_entry("img", 1, "vault", Some("image"), None);

        assert!(matches_media_filter(&video_kind, UnifiedMediaFilter::Video));
        assert!(matches_media_filter(&video_type, UnifiedMediaFilter::Video));
        assert!(!matches_media_filter(&image, UnifiedMediaFilter::Video));
    }

    #[test]
    fn cursor_progression_trace_five_pages() {
        let mut c = UnifiedCursorV1 {
            timeline_cursor: Some("t0".to_string()),
            vault_offset: 0,
        };

        for i in 0..5 {
            c.vault_offset += 50;
            c.timeline_cursor = Some(format!("t{}", i + 1));
            let encoded = encode_unified_cursor(&c).expect("encode cursor");
            let decoded = decode_unified_cursor(Some(encoded), None);
            println!(
                "page={} timeline_cursor_present={} vault_offset={}",
                i + 1,
                decoded.timeline_cursor.is_some(),
                decoded.vault_offset
            );
        }
    }
}
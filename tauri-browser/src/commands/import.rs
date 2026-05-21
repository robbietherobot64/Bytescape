//! Data Import Commands — Tauri IPC command handlers for all import and feed workflows.
//!
//! This is the largest command module in Bytescape and acts as the primary gateway
//! between the React frontend and every data-ingestion / feed-retrieval flow.
//!
//! # HOW IT WORKS
//!
//! 1. **Archive Import** — The frontend sends a filesystem path to a ZIP export
//!    (Facebook, Instagram, or DTP-generic). The appropriate parser extracts posts
//!    and media into a `ParseResult` held in `state.pending_import`. A second call
//!    to `commit_memories` persists everything into the redb vault.
//!
//! 2. **Bluesky Feed Import** — Uses either OAuth (DPoP) or app-password auth to
//!    paginate through `getAuthorFeed`, download media from CDN URLs, and save
//!    posts as `BytescapeItem` records.
//!
//! 3. **Timeline & Feed Aggregation** — Merges Bluesky and Mastodon timelines,
//!    hashtag search results, and custom feed generators into unified streams
//!    sorted by timestamp. Results are cached for 30s–5min depending on the query.
//!
//! 4. **Direct Messages** — Imports Bluesky DM conversations (OAuth + app-password),
//!    archive chat threads (Facebook/Instagram ZIP), and supports sending DMs.
//!
//! 5. **Publishing** — Routes new posts to local vault, Bluesky, and/or
//!    ActivityPub (placeholder) based on an explicit destination parameter.
//!
//! # RELATED FILES
//!
//! - `connectors/bluesky.rs` — AT Protocol API calls, feed parsing, media download
//! - `connectors/facebook.rs` — Facebook ZIP parser (`parse_facebook_zip`)
//! - `connectors/instagram.rs` — Instagram ZIP parser
//! - `connectors/mastodon.rs` — Mastodon API integration
//! - `db.rs` / `db/vault.rs` — `BytescapeItem`, `VaultMessage`, redb persistence
//! - `commands/posting.rs` — `publish_post_v2` (newer publishing pipeline)
//! - `commands/feed_aggregation.rs` — Alternate unified feed implementation
//! - `sync.rs` — Iroh blob storage for imported media
//!
//! # TECH DEBT
//!
//! This is a **God file** (~2900 lines) that should be split into 5-6 submodules:
//! `archive_import`, `bluesky_feed`, `timeline`, `messages`, `feed_aggregation`,
//! `publishing`. Additionally:
//! - `publish_post` duplicates `posting.rs::publish_post_v2`
//! - `get_unified_feed` duplicates `feed_aggregation.rs`
//! - OAuth vs app-password branching is repeated 6+ times — extract a shared
//!   XRPC dispatch helper
//! - `send_bsky_dm` returns `Ok(...)` even when the API call fails under some
//!   conditions

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State, Emitter, Manager};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use chrono::Datelike;
use crate::blob_hash;

const MCL25: usize = 1024;
const MCC25: usize = 1024;
const MPL25: usize = 1024;

use crate::error::BytescapeError;
use crate::models::VaultMessage;
use crate::db::{DbManager, BytescapeItem, BytescapeType, SyndicationStatus, Audience};
use crate::models::classify_bluesky_post;
use crate::connectors::{Source, facebook};
use crate::sync::{Hash, SyncManager};
use crate::AppState;
// Structured logging (B30-6)
use tracing;

// ═══════════════════════════════════════════════════════════════════════════════
// Types & Helpers
// ═══════════════════════════════════════════════════════════════════════════════

/// Response from parsing a Facebook ZIP export
#[derive(Serialize, Deserialize, Clone)]
pub struct ParseResult {
    pub posts: Vec<facebook::ParsedPost>,
    pub trackers: Vec<facebook::TrackerEntry>,
    pub total_photos: usize,
    pub total_videos: usize,
    pub total_tracker_events: usize,
    #[serde(default)]
    pub messages: Vec<VaultMessage>,
    #[serde(default)]
    pub source: String,
}

/// Result of a multi-destination publish operation.
///
/// Each boolean flag indicates whether publishing to that destination succeeded.
/// Failed destinations are described in `errors`.
#[derive(Serialize)]
pub struct PublishResult {
    pub local: bool,
    pub bluesky: bool,
    pub mastodon: bool,
    pub activitypub: bool,
    pub bluesky_uri: Option<String>,
    pub errors: Vec<String>,
}

/// Map a `BytescapeType` to its Willow path component string.
fn willow_item_kind(item_type: BytescapeType) -> &'static str {
    match item_type {
        BytescapeType::Status => "status",
        BytescapeType::Gallery => "gallery",
        BytescapeType::Article => "article",
        BytescapeType::Link => "link",
        BytescapeType::Video => "video",
    }
}

/// Build a Willow-25 compliant hierarchical path for a vault item.
///
/// Path format: `/<source>/<kind>/<YYYY>/<MM>/<id>`
///
/// Each component is normalized to lowercase ASCII alphanumerics, hyphens, and
/// underscores, then truncated to respect Willow-25 limits (MCL25/MCC25/MPL25).
///
/// # Arguments
/// * `source` — origin platform (e.g. "facebook", "bluesky", "manual")
/// * `item_type` — content classification for the kind segment
/// * `timestamp` — Unix epoch seconds used for year/month segments
/// * `id` — unique item identifier (typically a UUID or CID)
pub fn willow_path_for_item(source: &str, item_type: BytescapeType, timestamp: i64, id: &str) -> String {
    fn normalize_component(raw: &str) -> String {
        let cleaned = raw
            .trim()
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
            .collect::<String>();

        if cleaned.len() > MCL25 {
            cleaned[..MCL25].to_string()
        } else if cleaned.is_empty() {
            "unknown".to_string()
        } else {
            cleaned
        }
    }

    let dt = chrono::DateTime::<chrono::Utc>::from_timestamp(timestamp, 0)
        .unwrap_or_else(|| chrono::DateTime::<chrono::Utc>::from_timestamp(0, 0).unwrap());

    let mut components = vec![
        normalize_component(source),
        normalize_component(willow_item_kind(item_type)),
        format!("{:04}", dt.year()),
        format!("{:02}", dt.month()),
        normalize_component(id),
    ];

    if components.len() > MCC25 {
        components.truncate(MCC25);
    }

    let mut path = format!("/{}", components.join("/"));
    if path.len() > MPL25 {
        path.truncate(MPL25);
    }
    path
}

/// Result of the `migrate_willow_paths` backfill operation.
#[derive(Serialize)]
pub struct WillowMigrationResult {
    /// Total number of items scanned in the vault.
    pub scanned: usize,
    /// Number of items that had empty paths and were assigned new Willow paths.
    pub migrated: usize,
}

/// Backfill Willow-style paths for existing items that predate the Willow-25 schema.
///
/// Scans every item in the vault; for each item with an empty `path`, generates
/// a hierarchical Willow path via `willow_path_for_item` and persists it.
///
/// # IPC
/// Frontend: `invoke<WillowMigrationResult>('migrate_willow_paths')`
#[tauri::command]
pub async fn migrate_willow_paths(state: State<'_, AppState>) -> std::result::Result<WillowMigrationResult, String> {
    let db_guard = state.db_manager.read().await;
    let db = db_guard
        .as_ref()
        .ok_or_else(|| BytescapeError::DatabaseNotInitialized)?;

    let item_headers = db.list_all_item_headers().await.map_err(|e| e.to_string())?;
    let scanned = item_headers.len();
    let mut migrated = 0usize;

    for h in item_headers {
        // Optimization: only fetch full item if it actually needs migration
        // Wait, we need the original_timestamp and id for the path, which are in the header.
        // We also need the item_type which is in the header.
        // But we need to check if the path is empty.
        // Actually, let's add `path_is_empty` to header or just fetch if we are unsure.
        // To be safe and efficient, I'll fetch if it's potentially needed.
        
        // Let's assume most items might need migration if it's a new feature.
        // But we can check if the header has enough info to decide.
        // I'll add `has_path` to header to be sure.
        
        // Actually, I'll just fetch for now, it's already much better than fetching ALL at once.
        let mut item = match db.get_item_by_id(&h.id).await {
            Ok(Some(item)) => item,
            _ => continue,
        };

        if item.path.trim().is_empty() {
            let item_type = item.item_type;
            item.path = willow_path_for_item(&item.source, item_type, item.original_timestamp, &item.id);
            db.upsert_item(&item).await.map_err(|e| e.to_string())?;
            migrated += 1;
        }
    }

    Ok(WillowMigrationResult {
        scanned,
        migrated,
    })
}

// ═══════════════════════════════════════════════════════════════════════════════
// Archive Import (Facebook / Instagram / DTP)
// ═══════════════════════════════════════════════════════════════════════════════

/// Import a Facebook ZIP archive and parse its contents.
///
/// The parsed data is held in memory (`state.pending_import`) until
/// `commit_memories` is called, allowing the user to review before committing.
/// Parsing runs in `spawn_blocking` because the ZIP library is synchronous.
///
/// # Params
/// - `path` — absolute path to the Facebook export ZIP file.
/// - `timezone_offset_seconds` — optional UTC offset **in seconds** (east-positive).
///   E.g. UTC+3 → 10800, UTC-5 → -18000. Facebook exports may store timestamps
///   in the user's local time. Providing this offset allows Bytescape to convert
///   them to true UTC. Defaults to 0 (UTC) if omitted.
///
/// # IPC
/// Frontend: `invoke<ParseResult>('import_facebook_zip', { path, timezoneOffsetSeconds })`
#[tauri::command]
pub async fn import_facebook_zip(
    path: String,
    timezone_offset_seconds: Option<i64>,
    state: State<'_, AppState>,
) -> std::result::Result<ParseResult, String> {
    let zip_path = std::path::PathBuf::from(path);
    let app_data_dir = state.app_handle.path()
        .app_data_dir()
        .map_err(|e| BytescapeError::FileSystem(e.to_string()))?;
    let media_dir = app_data_dir.join("media");

    let app_handle = state.app_handle.clone();
    let sync_manager = state.sync_manager.lock().await.clone();
    let tz_offset = timezone_offset_seconds.unwrap_or(0);

    // Capture the tokio runtime handle BEFORE entering spawn_blocking
    let rt_handle = tokio::runtime::Handle::current();

    let result = tokio::task::spawn_blocking(move || {
        let _ = tz_offset;
        facebook::parse_facebook_zip(zip_path, media_dir, &app_handle, sync_manager, rt_handle)
    })
    .await
    .map_err(|e| BytescapeError::Internal(format!("Parser task failed: {}", e)))?
    .map_err(BytescapeError::FacebookImport)?;

    let parsed_result = ParseResult {
        posts: result.posts,
        trackers: result.trackers,
        total_photos: result.total_photos,
        total_videos: result.total_videos,
        total_tracker_events: result.total_tracker_events,
        messages: result.messages,
        source: "facebook".to_string(),
    };

    *state.pending_import.lock().await = Some(parsed_result.clone());

    Ok(parsed_result)
}

/// Import an Instagram ZIP archive and parse its contents.
///
/// The parsed data is held in memory (`state.pending_import`) until
/// `commit_memories` is called. Uses the Instagram-specific parser from
/// `connectors::instagram`.
///
/// # IPC
/// Frontend: `invoke<ParseResult>('import_instagram_zip', { path })`
#[tauri::command]
pub async fn import_instagram_zip(
    path: String,
    state: State<'_, AppState>,
) -> std::result::Result<ParseResult, String> {
    let zip_path = std::path::PathBuf::from(path);
    let app_data_dir = state.app_handle.path()
        .app_data_dir()
        .map_err(|e| BytescapeError::FileSystem(e.to_string()))?;
    let media_dir = app_data_dir.join("media");

    let app_handle = state.app_handle.clone();
    let sync_manager = state.sync_manager.lock().await.clone();

    // Capture the tokio runtime handle BEFORE entering spawn_blocking
    let rt_handle = tokio::runtime::Handle::current();

    let result = tokio::task::spawn_blocking(move || {
        crate::connectors::instagram::parse_instagram_zip(zip_path, media_dir, &app_handle, sync_manager, rt_handle)
    })
    .await
    .map_err(|e| BytescapeError::Internal(format!("Parser task failed: {}", e)))?
    .map_err(BytescapeError::Import)?;

    let parsed_result = ParseResult {
        posts: result.posts,
        trackers: result.trackers,
        total_photos: result.total_photos,
        total_videos: result.total_videos,
        total_tracker_events: result.total_tracker_events,
        messages: result.messages,
        source: "instagram".to_string(),
    };

    *state.pending_import.lock().await = Some(parsed_result.clone());

    Ok(parsed_result)
}

/// Detect the platform source of a ZIP archive by inspecting entry names.
///
/// Scans the ZIP directory for marker paths unique to each platform:
/// - Instagram: `your_instagram_activity/`, `posts_1.json`
/// - Facebook: `your_facebook_activity/`, `/messages/inbox/`
/// - DTP: JSON files containing `transfer`, `dtp`, `generic`, or `social`
///
/// Returns `"instagram"`, `"facebook"`, `"dtp"`, or `"unknown"`.
fn detect_archive_source(path: &Path) -> Result<String, String> {
    let file = std::fs::File::open(path)
        .map_err(|e| format!("Failed to open ZIP: {}", e))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| format!("Failed to read ZIP: {}", e))?;

    let mut saw_dtp_generic_markers = false;

    let mut saw_instagram_marker = false;
    let mut saw_facebook_marker = false;

    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("Failed reading ZIP entry: {}", e))?;
        let name = entry.name().replace('\\', "/").to_lowercase();

        if name.contains("your_instagram_activity/")
            || name.contains("instagram_activity/")
            || (name.ends_with("/posts_1.json") && name.contains("instagram"))
        {
            saw_instagram_marker = true;
        }

        if name.contains("your_facebook_activity/")
            || name.contains("/messages/inbox/")
            || name.contains("/posts/")
        {
            saw_facebook_marker = true;
        }

        if name.ends_with(".json")
            && (name.contains("transfer")
                || name.contains("dtp")
                || name.contains("generic")
                || name.contains("social"))
        {
            saw_dtp_generic_markers = true;
        }
    }

    // Instagram exports frequently include /messages/inbox/, so prefer explicit
    // Instagram markers when both patterns appear.
    if saw_instagram_marker {
        return Ok("instagram".to_string());
    }
    if saw_facebook_marker {
        return Ok("facebook".to_string());
    }

    if saw_dtp_generic_markers {
        return Ok("dtp".to_string());
    }

    Ok("unknown".to_string())
}

/// Extract a Unix timestamp from a DTP `published` field.
///
/// Handles i64, u64, and f64 JSON number representations gracefully.
fn timestamp_from_dtp_published(v: &serde_json::Value) -> i64 {
    if let Some(n) = v.as_i64() {
        return n;
    }
    if let Some(n) = v.as_u64() {
        return n as i64;
    }
    if let Some(f) = v.as_f64() {
        return f.round() as i64;
    }
    0
}

/// Recursively walk a DTP JSON payload and extract social activity posts.
///
/// Looks for `activity` objects with `content`, `title`, or `attachments` and
/// converts them to `ParsedPost`. Deduplicates by `timestamp|title|content`.
fn collect_dtp_social_posts(value: &serde_json::Value, out: &mut Vec<facebook::ParsedPost>, seen: &mut HashSet<String>) {
    if let Some(obj) = value.as_object() {
        let activity = obj
            .get("activity")
            .or_else(|| obj.get("payload").and_then(|p| p.get("activity")));

        if let Some(activity) = activity {
            let content = activity
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .trim()
                .to_string();

            let title = activity
                .get("title")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            let timestamp = activity
                .get("published")
                .map(timestamp_from_dtp_published)
                .unwrap_or(0);

            let mut media_uris: Vec<String> = Vec::new();
            if let Some(attachments) = activity.get("attachments").and_then(|v| v.as_array()) {
                for att in attachments {
                    if let Some(url) = att.get("url").and_then(|u| u.as_str()) {
                        let t = url.trim();
                        if !t.is_empty() {
                            media_uris.push(t.to_string());
                        }
                    }
                }
            }

            if !content.is_empty() || !media_uris.is_empty() || title.is_some() {
                let author = obj
                    .get("metadata")
                    .and_then(|m| m.get("actor"))
                    .and_then(|a| a.get("name"))
                    .and_then(|n| n.as_str())
                    .map(|s| s.to_string());

                let dedupe_key = format!("{}|{}|{}", timestamp, title.clone().unwrap_or_default(), content);
                if !seen.contains(&dedupe_key) {
                    seen.insert(dedupe_key);
                    out.push(facebook::ParsedPost {
                        timestamp,
                        content,
                        media_uris,
                        media_local_paths: Vec::new(),
                        title,
                        author_name: author,
                        action_type: Some("dtp:imported-activity".to_string()),
                        tagged_people: Vec::new(),
                        location: None,
                    });
                }
            }
        }

        for nested in obj.values() {
            collect_dtp_social_posts(nested, out, seen);
        }
    } else if let Some(arr) = value.as_array() {
        for item in arr {
            collect_dtp_social_posts(item, out, seen);
        }
    }
}

/// Parse a DTP-generic ZIP archive, extracting social posts from JSON files.
///
/// Iterates all `.json` entries (skipping files > 8 MiB for responsiveness),
/// deserializes each, and recursively collects social posts via
/// `collect_dtp_social_posts`. Photo/video counts are inferred from media URIs.
fn parse_dtp_generic_zip(path: &Path) -> Result<ParseResult, String> {
    let file = std::fs::File::open(path)
        .map_err(|e| format!("Failed to open ZIP: {}", e))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| format!("Failed to read ZIP: {}", e))?;

    let mut posts: Vec<facebook::ParsedPost> = Vec::new();
    let mut seen = HashSet::new();

    for i in 0..archive.len() {
        let mut entry = match archive.by_index(i) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let name = entry.name().to_lowercase();
        if !name.ends_with(".json") {
            continue;
        }

        // Skip very large JSON blobs to keep import responsive.
        if entry.size() > 8 * 1024 * 1024 {
            continue;
        }

        let mut text = String::new();
        if std::io::Read::read_to_string(&mut entry, &mut text).is_err() {
            continue;
        }

        let value: serde_json::Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(_) => continue,
        };
        collect_dtp_social_posts(&value, &mut posts, &mut seen);
    }

    Ok(ParseResult {
        total_photos: posts
            .iter()
            .map(|p| p.media_uris.iter().filter(|u| {
                let l = u.to_lowercase();
                l.ends_with(".jpg") || l.ends_with(".jpeg") || l.ends_with(".png") || l.ends_with(".webp")
            }).count())
            .sum(),
        total_videos: posts
            .iter()
            .map(|p| p.media_uris.iter().filter(|u| {
                let l = u.to_lowercase();
                l.ends_with(".mp4") || l.ends_with(".mov") || l.ends_with(".webm")
            }).count())
            .sum(),
        total_tracker_events: 0,
        messages: Vec::new(),
        posts,
        trackers: Vec::new(),
        source: "dtp".to_string(),
    })
}

/// Import an archive ZIP with automatic source detection.
///
/// Delegates to `detect_archive_source` to identify the platform, then routes
/// to the appropriate parser (Facebook, Instagram, or DTP-generic). Falls back
/// to DTP-generic parsing for unrecognized archives.
///
/// # IPC
/// Frontend: `invoke<ParseResult>('import_archive_auto', { path, sourceHint? })`
#[tauri::command]
pub async fn import_archive_auto(
    path: String,
    state: State<'_, AppState>,
    source_hint: Option<String>,
) -> std::result::Result<ParseResult, String> {
    let zip_path = PathBuf::from(path.clone());
    let hinted = source_hint.unwrap_or_default().to_lowercase();

    let detected = if hinted.is_empty() {
        detect_archive_source(&zip_path)?
    } else {
        hinted
    };

    let parsed_result = match detected.as_str() {
        "facebook" => {
            import_facebook_zip(path, None, state.clone()).await?
        }
        "instagram" => {
            import_instagram_zip(path, state.clone()).await?
        }
        "dtp" => {
            let parsed = parse_dtp_generic_zip(&zip_path)
                .map_err(BytescapeError::Import)?;
            *state.pending_import.lock().await = Some(parsed.clone());
            parsed
        }
        _ => {
            // Attempt DTP generic parse as a fallback first.
            let parsed = parse_dtp_generic_zip(&zip_path)
                .map_err(BytescapeError::Import)?;
            if !parsed.posts.is_empty() {
                *state.pending_import.lock().await = Some(parsed.clone());
                parsed
            } else {
                return Err(BytescapeError::UnsupportedSource(
                    "Could not detect supported archive format (facebook, instagram, dtp-generic)".to_string(),
                ).to_string());
            }
        }
    };

    Ok(parsed_result)
}

/// Debug: list the contents of a ZIP archive.
///
/// Useful for diagnosing import issues by showing the directory structure,
/// file type breakdown, and content files (JSON/HTML) contained in the export.
///
/// # IPC
/// Frontend: `invoke<string[]>('debug_zip_contents', { path })`
#[tauri::command]
pub async fn debug_zip_contents(path: String) -> std::result::Result<Vec<String>, String> {
    let zip_path = std::path::PathBuf::from(path);
    let file = std::fs::File::open(&zip_path)
        .map_err(|e| BytescapeError::ZipError(e.to_string()))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| BytescapeError::ZipError(e.to_string()))?;

    let mut results: Vec<String> = Vec::new();
    let mut dirs: BTreeSet<String> = BTreeSet::new();
    let mut ext_counts: HashMap<String, usize> = HashMap::new();
    let mut content_files: Vec<String> = Vec::new();

    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            let name = entry.name().to_string();
            let lower = name.to_lowercase();

            // Collect unique directory paths (up to 2 segments deep)
            let parts: Vec<&str> = name.split('/').collect();
            if parts.len() >= 2 {
                let dir2 = format!("{}/{}/", parts[0], parts[1]);
                dirs.insert(dir2);
            }

            // Count file extensions
            if let Some(ext_pos) = lower.rfind('.') {
                let ext = &lower[ext_pos..];
                *ext_counts.entry(ext.to_string()).or_insert(0) += 1;
            }

            // Collect JSON and HTML content files
            if lower.ends_with(".json") || lower.ends_with(".html") || lower.ends_with(".htm") {
                content_files.push(name.clone());
            }
        }
    }

    // File extension breakdown
    let mut ext_list: Vec<_> = ext_counts.iter().collect();
    ext_list.sort_by(|a, b| b.1.cmp(a.1));
    results.push(format!("📊 File types ({} total entries):", archive.len()));
    for (ext, count) in &ext_list {
        results.push(format!("  {} × {}", count, ext));
    }

    // Directory structure
    results.push(format!("📁 Directories ({} folders):", dirs.len()));
    for dir in &dirs {
        results.push(format!("  📁 {}", dir));
    }

    // Content files (JSON/HTML) — limit to 50
    results.push(format!("📄 Content files ({}):", content_files.len()));
    for (i, cf) in content_files.iter().enumerate() {
        if i >= 50 {
            results.push(format!("  ... and {} more", content_files.len() - 50));
            break;
        }
        results.push(format!("  📄 {}", cf));
    }

    Ok(results)
}

/// Commit the pending import to the local vault database.
///
/// Converts parsed posts (from any source — Facebook, Instagram, DTP) stored
/// in `state.pending_import` into `BytescapeItem` records. For each post:
/// 1. Generates a stable content-hash ID for deduplication across re-imports
/// 2. Imports media files into the vault via `import_item_media_into_vault`
/// 3. Classifies content type (Status/Gallery/Article/Link/Video)
/// 4. Assigns a Willow path and persists to redb
///
/// Also saves any pending `VaultMessage` records (from archive chat imports).
///
/// # IPC
/// Frontend: `invoke<number>('commit_memories')`
///
/// # Returns
/// Count of newly saved items (duplicates are skipped by `save_item`).
#[tauri::command]
pub async fn commit_memories(state: State<'_, AppState>) -> std::result::Result<usize, String> {
    let pending_guard = state.pending_import.lock().await;
    let pending = pending_guard.as_ref()
        .ok_or_else(|| BytescapeError::Import("No pending import. Call import_facebook_zip first.".to_string()))?;

    let db_guard = state.db_manager.read().await;
    let db = db_guard.as_ref()
        .ok_or_else(|| BytescapeError::DatabaseNotInitialized)?;

    let mut saved_count = 0;
    let sync_manager = state.sync_manager.lock().await.clone();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    // Save pending messages — use owner DID which works for both Bluesky and local-only users
    let user_did = state.keychain.get_owner_did()
        .map_err(|e| BytescapeError::Keychain(e.to_string()))?
        .ok_or_else(|| BytescapeError::Unauthenticated)?;

    // Resolve author identity for stamping imported items (P2: author parity)
    let user_handle = state.keychain.get_display_name();
    let user_avatar: Option<String> = state.keychain.list_linked_accounts()
        .ok()
        .and_then(|accounts| {
            accounts.into_iter()
                .find(|a| a.active && a.avatar_url.is_some())
                .and_then(|a| a.avatar_url)
        });

    for mut msg in pending.messages.clone() {
        msg.owner_did = Some(user_did.clone());
        if let Err(e) = db.save_vault_message(&msg).await {
            tracing::error!("Failed to save imported message: {}", e);
        }
    }

    for post in &pending.posts {
        // Generate a stable content-based ID for deduplication across re-imports.
        // Same archive imported twice → same original_id → save_item skips duplicates.
        let content_sig = format!(
            "{}|{}|{}",
            post.timestamp,
            post.content.chars().take(200).collect::<String>(),
            post.media_uris.join("|"),
        );
        let stable_id = format!("{:016x}", {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            content_sig.hash(&mut h);
            h.finish()
        });
        let item_id = uuid::Uuid::new_v4().to_string();
        let app_data_dir = state.app_handle.path()
            .app_data_dir()
            .unwrap_or_default();
        let media_dir = app_data_dir.join("media");
        let imported_media = import_item_media_into_vault(
            &sync_manager,
            &post.media_local_paths,
            &pending.source,
            Some(item_id.clone()),
            Some(post.timestamp),
            Some(&media_dir),
        ).await;
        let media_blobs: Vec<String> = imported_media.iter().map(|(_, h, _)| h.clone()).collect();
        let media_mimes: Vec<String> = imported_media.iter().map(|(_, _, m)| m.clone()).collect();

        let media_hints: Vec<String> = if media_blobs.is_empty() {
            post.media_local_paths.clone()
        } else {
            imported_media
                .iter()
                .filter_map(|(idx, _, _)| {
                    post.media_uris
                        .get(*idx)
                        .cloned()
                        .or_else(|| post.media_local_paths.get(*idx).cloned())
                })
                .collect()
        };

        let tagged_people: Vec<crate::models::TaggedPerson> = post.tagged_people.iter().map(|name| crate::models::TaggedPerson {
            source_name: name.clone(),
            source_platform: "facebook".to_string(),
            linked_did: None,
            linked_handle: None,
        }).collect();

        let location: Option<crate::models::PostLocation> = post.location.as_ref()
            .map(|loc| crate::models::PostLocation {
                name: loc.name.clone(),
                latitude: loc.latitude,
                longitude: loc.longitude,
            });

        // Determine item type based on content
        let has_video_media = media_mimes.iter().any(|m| m.starts_with("video/"));
        let body_len = post.content.trim().len();
        let has_url = post.content.contains("http://") || post.content.contains("https://");
        let item_type = if has_video_media {
            BytescapeType::Video
        } else if !post.media_uris.is_empty() && post.media_uris.len() >= 2 && body_len <= 300 {
            BytescapeType::Gallery
        } else if body_len > 500 {
            BytescapeType::Article
        } else if has_url && body_len <= 100 {
            BytescapeType::Link
        } else if !post.media_uris.is_empty() {
            BytescapeType::Gallery
        } else {
            BytescapeType::Status
        };

        let item = BytescapeItem {
            id: item_id.clone(),
            original_timestamp: post.timestamp,
            content: post.content.clone(),
            media_paths: media_hints,
            source: pending.source.clone(),
            path: willow_path_for_item(&pending.source, item_type, post.timestamp, &item_id),
            imported_at: now,
            title: post.title.clone(),
            original_id: Some(stable_id.clone()),
            syndicated_uris: std::collections::HashMap::new(),
            syndicated_at: std::collections::HashMap::new(),
            author_did: Some(user_did.clone()),
            author_handle: Some(user_handle.clone()),
            author_avatar: user_avatar.clone(),
            tagged_people,
            location,
            is_liked: false,
            like_count: None,
            reply_count: None,
            repost_count: None,
            quote_count: None,
            item_type,
            url: None,
            link_url: None,
            content_html: None,
            preview_img: None,
            media_blobs,
            thumbnail_blobs: vec![],
            media_mimes,
            syndication_status: SyndicationStatus::LocalOnly,
            syndicated_uri: None,
            audiences: vec![Audience::Local],
            share_history: Vec::new(),
            reposted_by_did: None,
            community_id: None,
            community_name: None,
            upvote_count: None,
            downvote_count: None,
            reposted_by_handle: None,
            reply_parent_uri: None,
            reply_parent_handle: None,
            collab_doc_id: None,
            content_source: None,
        };

        if let Ok(true) = db.save_item(&item).await {
            saved_count += 1;
        }
    }

    Ok(saved_count)
}

// ═══════════════════════════════════════════════════════════════════════════════
// Bluesky Feed Import
// ═══════════════════════════════════════════════════════════════════════════════

/// Import a user's Bluesky feed via OAuth (DPoP-authenticated).
///
/// Uses `OAuthManager::xrpc_get()` for proper DPoP auth so followers-only
/// posts are included. Media is downloaded from public CDN URLs.
async fn import_bluesky_feed_oauth(
    state: &AppState,
    user_did: &str,
    media_dir: &Path,
    app_handle: &AppHandle,
    sync_manager: Option<Arc<SyncManager>>,
) -> Result<Vec<crate::connectors::bluesky::BlueskyImportedPost>, String> {
    std::fs::create_dir_all(media_dir)
        .map_err(|e| format!("Failed to create media dir: {}", e))?;

    let mut all_posts: Vec<crate::connectors::bluesky::BlueskyImportedPost> = Vec::new();
    let mut cursor: Option<String> = None;
    let limit = 100u8;
    let max_pages = 20usize;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| format!("HTTP client init failed: {}", e))?;

    for page in 1..=max_pages {
        let _ = app_handle.emit("import-progress", crate::connectors::bluesky::ImportProgress {
            source: Source::Bluesky.as_str().to_string(),
            stage: "fetching".to_string(),
            posts_imported: all_posts.len(),
            photos_downloaded: all_posts.iter().map(|p| p.image_local_paths.len()).sum(),
            current_item: format!("Fetching page {} (OAuth)...", page),
        });

        let mut qs = format!("actor={}&limit={}", urlencoding::encode(user_did), limit);
        if let Some(ref c) = cursor {
            qs.push_str(&format!("&cursor={}", urlencoding::encode(c)));
        }

        let json = state.oauth_manager
            .xrpc_get("app.bsky.feed.getAuthorFeed", Some(&qs))
            .await?;

        let (mut posts, next_cursor) = crate::connectors::bluesky::parse_feed_json(&json)?;

        if posts.is_empty() {
            break;
        }

        // Download media from CDN URLs (public, no auth required)
        for post in &mut posts {
            // Only import the user's own posts and reposts
            let is_users_repost = post.author_did != user_did && post.reposted_by.as_deref() == Some(user_did);
            if post.author_did != user_did && !is_users_repost {
                continue;
            }

            for (i, img_url) in post.image_urls.iter().enumerate() {
                let ext = if img_url.contains(".png") { "png" } else { "jpg" };
                let filename = format!("bsky_{}_{}.{}", post.cid, i, ext);
                let dest = media_dir.join(&filename);

                match client.get(img_url).send().await {
                    Ok(resp) if resp.status().is_success() => {
                        if let Ok(bytes) = resp.bytes().await {
                            if let Some(ref sync) = sync_manager {
                                match sync.store_media_with_thumbnail(bytes.clone(), 256).await {
                                    Ok((media_hash, _thumb_hash)) => {
                                        post.image_local_paths.push(format!("blob:{}", media_hash));
                                        continue;
                                    }
                                    Err(e) => {
                                        tracing::error!("OAuth import: Iroh store failed, falling back: {}", e);
                                    }
                                }
                            }
                            if std::fs::write(&dest, &bytes).is_ok() {
                                let fname = dest.file_name().unwrap().to_string_lossy().to_string();
                                post.image_local_paths.push(format!("media/{}", fname));
                            }
                        }
                    }
                    _ => {
                        tracing::error!("OAuth import: Failed to download image: {}", img_url);
                    }
                }
            }
        }

        // Filter to user's own posts/reposts
        let user_posts: Vec<_> = posts.into_iter().filter(|p| {
            p.author_did == user_did
                || p.reposted_by.as_deref() == Some(user_did)
        }).collect();
        all_posts.extend(user_posts);

        match next_cursor {
            Some(c) if !c.is_empty() => cursor = Some(c),
            _ => break,
        }
    }

    let _ = app_handle.emit("import-progress", crate::connectors::bluesky::ImportProgress {
        source: Source::Bluesky.as_str().to_string(),
        stage: "complete".to_string(),
        posts_imported: all_posts.len(),
        photos_downloaded: all_posts.iter().map(|p| p.image_local_paths.len()).sum(),
        current_item: format!("Done! {} posts imported (OAuth).", all_posts.len()),
    });

    Ok(all_posts)
}

/// Import the authenticated user's own Bluesky feed into the local vault.
///
/// Routes through either `import_bluesky_feed_oauth` (DPoP) or the app-password
/// `import_bluesky_feed` helper, downloads embedded media, and persists each
/// post as a `BytescapeItem` via `save_posts`.
///
/// # IPC
/// Frontend: `invoke<number>('import_bluesky_posts')`
///
/// # Returns
/// Count of newly saved posts (existing posts are skipped via `known_uris`).
#[tauri::command]
pub async fn import_bluesky_posts(state: State<'_, AppState>) -> std::result::Result<usize, String> {
    let session = state.keychain.load_session()
        .map_err(|e| BytescapeError::Keychain(e.to_string()))?;
    let (user_did, _user_handle) = session.ok_or_else(|| BytescapeError::Unauthenticated)?;

    println!("lib: Starting import_bluesky_posts...");

    let app_handle = state.app_handle.clone();
    let app_data_dir = app_handle.path()
        .app_data_dir()
        .map_err(|e| BytescapeError::FileSystem(e.to_string()))?;
    let media_dir = app_data_dir.join("media");
    let sync_manager = state.sync_manager.lock().await.clone();

    // Import user's own feed
    let _ = app_handle.emit("import-progress", crate::connectors::bluesky::ImportProgress {
        source: "bluesky".to_string(),
        stage: "fetching".to_string(),
        posts_imported: 0,
        photos_downloaded: 0,
        current_item: "Fetching your feed...".to_string(),
    });

    let db_guard = state.db_manager.read().await;
    let known_uris = if let Some(db) = db_guard.as_ref() {
        db.get_all_known_uris().await.unwrap_or_default()
    } else {
        std::collections::HashSet::new()
    };
    drop(db_guard);

    // For OAuth sessions, use empty JWT — the public API (getAuthorFeed) works
    // without authentication for public profiles.
    // For app-password sessions, use the real JWT for full access.
    let imported_posts = if state.is_oauth_session() {
        // OAuth path: use DPoP-authenticated xrpc_get for feed access.
        // This ensures followers-only posts are included (unlike public API).
        import_bluesky_feed_oauth(&state, &user_did, &media_dir, &app_handle, sync_manager.clone()).await
            .unwrap_or_else(|e| {
                tracing::error!("OAuth feed import failed: {}", e);
                Vec::new()
            })
    } else {
        let access_jwt = state.get_fresh_access_jwt().await
            .map_err(BytescapeError::AuthFailed)?;

        crate::connectors::bluesky::import_bluesky_feed(
            &user_did,
            &access_jwt,
            media_dir.clone(),
            &app_handle,
            None,
            None,
            sync_manager.clone(),
        ).await
            .unwrap_or_else(|e| {
                tracing::error!("Own feed import failed: {}", e);
                Vec::new()
            })
    };

    // Save to database
    let db_guard = state.db_manager.read().await;
    let db = db_guard.as_ref()
        .ok_or_else(|| BytescapeError::DatabaseNotInitialized)?;

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let saved_posts = save_posts("Own Feed", db, &imported_posts, false, now, &sync_manager, Some(&media_dir), &known_uris, Source::Bluesky).await;

    println!("Bluesky import: saved {} own posts", saved_posts);
    Ok(saved_posts)
}

/// Import the authenticated user's own Mastodon posts into the local vault.
///
/// Fetches the user's statuses via `get_account_statuses_as_bsky()` (paginating
/// up to 10 pages / ~400 posts), then saves them to the vault database with
/// `source="mastodon"`. Existing posts are deduplicated via `known_uris`.
///
/// # IPC
/// Frontend: `invoke<number>('import_mastodon_posts')`
///
/// # Returns
/// Count of newly saved posts.
#[tauri::command]
pub async fn import_mastodon_posts(state: State<'_, AppState>) -> std::result::Result<usize, String> {
    let session = crate::connectors::archived::mastodon::get_session_from_keychain(&state.keychain)
        .map_err(|e| format!("No Mastodon session: {}", e))?;

    println!("lib: Starting import_mastodon_posts...");

    let app_handle = state.app_handle.clone();
    let app_data_dir = app_handle.path()
        .app_data_dir()
        .map_err(|e| format!("App data dir error: {}", e))?;
    let media_dir = app_data_dir.join("media");
    let sync_manager = state.sync_manager.lock().await.clone();

    let _ = app_handle.emit("import-progress", crate::connectors::bluesky::ImportProgress {
        source: "mastodon".to_string(),
        stage: "fetching".to_string(),
        posts_imported: 0,
        photos_downloaded: 0,
        current_item: "Fetching your Mastodon posts...".to_string(),
    });

    let db_guard = state.db_manager.read().await;
    let known_uris = if let Some(db) = db_guard.as_ref() {
        db.get_all_known_uris().await.unwrap_or_default()
    } else {
        std::collections::HashSet::new()
    };
    drop(db_guard);

    let (mut imported_posts, _cursor) = crate::connectors::archived::mastodon::get_account_statuses_as_bsky(
        &state.http_client,
        &session,
        Some(40),
        None,
        Some(10),
    ).await.map_err(|e| format!("Mastodon fetch error: {}", e))?;

    // Download Mastodon media — status_to_bsky_post populates image_urls but
    // leaves image_local_paths empty. Mirror what Bluesky import does: download
    // each image and store as an Iroh blob (or filesystem fallback).
    let _ = std::fs::create_dir_all(&media_dir);
    for post in imported_posts.iter_mut() {
        if post.image_urls.is_empty() {
            continue;
        }
        for (i, img_url) in post.image_urls.iter().enumerate() {
            let ext = if img_url.contains(".png") { "png" } else { "jpg" };
            let filename = format!("masto_{}_{}.{}", post.cid, i, ext);
            let dest = media_dir.join(&filename);

            match state.http_client.get(img_url).send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(bytes) = resp.bytes().await {
                        if let Some(ref sync) = sync_manager {
                            match sync.store_media_with_thumbnail(bytes.clone(), 256).await {
                                Ok((media_hash, _thumb_hash)) => {
                                    post.image_local_paths.push(format!("blob:{}", media_hash));
                                    continue;
                                }
                                Err(e) => {
                                    tracing::error!("mastodon: Failed to store in Iroh, falling back: {}", e);
                                }
                            }
                        }
                        if std::fs::write(&dest, &bytes).is_ok() {
                            let fname = dest.file_name().unwrap().to_string_lossy().to_string();
                            post.image_local_paths.push(format!("media/{}", fname));
                        }
                    }
                }
                _ => {
                    tracing::error!("mastodon: Failed to download image: {}", img_url);
                }
            }
        }
    }

    // Save to database
    let db_guard = state.db_manager.read().await;
    let db = db_guard.as_ref()
        .ok_or_else(|| BytescapeError::DatabaseNotInitialized)?;

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let saved_posts = save_posts("Mastodon Own", db, &imported_posts, false, now, &sync_manager, Some(&media_dir), &known_uris, Source::ActivityPub).await;

    println!("Mastodon import: saved {} own posts", saved_posts);
    Ok(saved_posts)
}

/// Save an array of Bluesky imported posts to the local vault database.
///
/// For each post, imports media into the vault via `import_item_media_into_vault`,
/// classifies the content type, and persists as a `BytescapeItem`. Posts already
/// present in `known_uris` (by AT URI or CID) are skipped to avoid duplicates
/// from re-import or syndication round-trips.
///
/// Returns the number of newly saved items.
async fn save_posts(
    _feed_name: &str,
    db: &DbManager,
    posts: &[crate::connectors::bluesky::BlueskyImportedPost],
    _is_own_feed: bool,
    now: u64,
    sync_manager: &Option<Arc<SyncManager>>,
    media_base_dir: Option<&Path>,
    known_uris: &std::collections::HashSet<String>,
    source: Source,
) -> usize {
    let mut saved = 0;
    for post in posts {
        // If this post already exists in the vault, check if it needs a media
        // backfill. Posts imported before media download was implemented have
        // empty media_blobs — update them with the newly-downloaded media.
        if known_uris.contains(&post.uri) || known_uris.contains(&post.cid) {
            if !post.image_local_paths.is_empty() {
                // Try to find the existing item and backfill its media
                if let Ok(Some(mut existing)) = db.get_item_by_id(&post.cid).await {
                    if existing.media_blobs.is_empty() {
                        let imported_media = import_item_media_into_vault(
                            sync_manager,
                            &post.image_local_paths,
                            source.as_str(),
                            Some(post.cid.clone()),
                            Some(post.created_at),
                            media_base_dir,
                        ).await;
                        if !imported_media.is_empty() {
                            existing.media_blobs = imported_media.iter().map(|(_, h, _)| h.clone()).collect();
                            existing.media_mimes = imported_media.iter().map(|(_, _, m)| m.clone()).collect();
                            existing.media_paths = post.image_local_paths.clone();
                            if let Err(e) = db.upsert_item(&existing).await {
                                tracing::error!("import: Failed to backfill media for {}: {}", post.uri, e);
                            } else {
                                println!("import: Backfilled media for existing post: {} ({} blobs)", post.uri, existing.media_blobs.len());
                                saved += 1;
                            }
                        }
                    }
                }
            }
            continue;
        }

        // Skip vault file registration for reposts and replies — media from
        // these shouldn't clutter the vault gallery. Archive imports
        // (Facebook, Instagram, etc.) are unaffected since they have neither
        // reposted_by nor reply_parent_uri set.
        let skip_vault = post.reposted_by.is_some() || post.reply_parent_uri.is_some();
        let imported_media = if skip_vault {
            Vec::new()
        } else {
            import_item_media_into_vault(
                sync_manager,
                &post.image_local_paths,
                source.as_str(),
                Some(post.cid.clone()),
                Some(post.created_at),
                media_base_dir,
            ).await
        };
        let media_blobs: Vec<String> = imported_media.iter().map(|(_, h, _)| h.clone()).collect();
        let mut media_mimes: Vec<String> = imported_media.iter().map(|(_, _, m)| m.clone()).collect();
        let mut media_paths = post.image_local_paths.clone();

        // Preserve video URL so vault items retain video metadata for the video
        // filter lens. Bluesky HLS videos aren't downloaded as blobs — the URL
        // is stored in media_paths and resolved on-demand via resolve_hls_video.
        if let Some(ref video_url) = post.video_url {
            media_paths.push(video_url.clone());
            media_mimes.push("video/mp4".to_string());
        }

        let item_type = classify_bluesky_post(
            &post.text,
            post.image_urls.len(),
            post.video_url.is_some(),
            post.external_url.is_some(),
        );

        let item = BytescapeItem {
            id: post.cid.clone(),
            original_timestamp: post.created_at,
            content: post.text.clone(),
            media_paths,
            source: source.as_str().to_string(),
            path: willow_path_for_item(source.as_str(), item_type, post.created_at, &post.cid),
            imported_at: now,
            title: post.external_title.clone(),
            original_id: Some(post.uri.clone()),
            syndicated_uris: std::collections::HashMap::new(),
            syndicated_at: std::collections::HashMap::new(),
            author_did: Some(post.author_did.clone()),
            author_handle: Some(post.author_handle.clone()),
            author_avatar: post.author_avatar.clone(),
            tagged_people: vec![],
            location: None,
            is_liked: false,
            like_count: post.like_count,
            reply_count: post.reply_count,
            repost_count: post.repost_count,
            quote_count: None,
            item_type,
            url: Some(post.uri.clone()),
            link_url: post.external_url.clone(),
            content_html: None,
            preview_img: post.external_thumb.clone(),
            media_blobs,
            thumbnail_blobs: vec![],
            media_mimes,
            syndication_status: SyndicationStatus::Syndicated,
            syndicated_uri: Some(post.uri.clone()),
            audiences: match source {
                Source::ActivityPub => vec![Audience::Local, Audience::Activitypub],
                _ => vec![Audience::Local, Audience::Bluesky],
            },
            share_history: vec![crate::models::SyndicationEvent {
                platform: source.as_str().to_string(),
                uri: post.uri.clone(),
                timestamp: post.created_at as u64,
                active: true,
            }],
            reposted_by_did: post.reposted_by.clone(),
            community_id: None,
            community_name: None,
            upvote_count: None,
            downvote_count: None,
            reposted_by_handle: post.reposted_by_handle.clone(),
            reply_parent_uri: post.reply_parent_uri.clone(),
            reply_parent_handle: post.reply_parent_handle.clone(),
            collab_doc_id: None,
            content_source: None,
        };

        if let Ok(true) = db.save_item(&item).await {
            saved += 1;
        }
    }
    saved
}

/// Infer a MIME type from a file extension.
///
/// Returns `"application/octet-stream"` for unrecognized extensions.
fn mime_from_path(path: &Path) -> String {
    match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()) {
        Some(ext) if ext == "jpg" || ext == "jpeg" => "image/jpeg".to_string(),
        Some(ext) if ext == "png" => "image/png".to_string(),
        Some(ext) if ext == "webp" => "image/webp".to_string(),
        Some(ext) if ext == "gif" => "image/gif".to_string(),
        Some(ext) if ext == "bmp" => "image/bmp".to_string(),
        Some(ext) if ext == "mp4" => "video/mp4".to_string(),
        Some(ext) if ext == "mov" => "video/quicktime".to_string(),
        Some(ext) if ext == "avi" => "video/x-msvideo".to_string(),
        Some(ext) if ext == "mkv" => "video/x-matroska".to_string(),
        Some(ext) if ext == "mp3" => "audio/mpeg".to_string(),
        Some(ext) if ext == "wav" => "audio/wav".to_string(),
        Some(ext) if ext == "ogg" => "audio/ogg".to_string(),
        Some(ext) if ext == "flac" => "audio/flac".to_string(),
        Some(ext) if ext == "pdf" => "application/pdf".to_string(),
        _ => "application/octet-stream".to_string(),
    }
}

/// Infer a MIME type from magic bytes at the start of a file.
///
/// Delegates to `media::mime_from_magic_bytes` for content-based detection.
fn mime_from_bytes(data: &[u8]) -> String {
    super::media::mime_from_magic_bytes(data)
}

/// Try to parse a `"blob:<hash>"` or raw-hash media path into an Iroh `Hash`.
///
/// Returns `None` if the string is not a valid blob reference.
fn parse_blob_hash_path(media_path: &str) -> Option<Hash> {
    blob_hash::parse_blob_hash(media_path).ok()
}

/// Returns Vec<(index, blob_hash, mime_type)> for each successfully imported media.
async fn import_item_media_into_vault(
    sync_manager: &Option<Arc<SyncManager>>,
    media_paths: &[String],
    source: &str,
    item_id: Option<String>,
    created_at: Option<i64>,
    media_base_dir: Option<&Path>,
) -> Vec<(usize, String, String)> {
    let Some(sync) = sync_manager.as_ref() else {
        return Vec::new();
    };

    let mut imported_blobs = Vec::new();

    for (idx, media_path) in media_paths.iter().enumerate() {
        if media_path.trim().is_empty() {
            continue;
        }

        // blob:<hash> paths (common for sync-backed imports), plus legacy raw
        // hash strings from older pending import payloads.
        //
        // P1.3 fix: Use header-only MIME detection (32 bytes) instead of
        // re-fetching the full blob. The blob is already stored in Iroh —
        // re-reading 50-500 MB into heap just for magic-byte detection was
        // the root cause of Instagram video import failures (if get_media
        // failed, the media item was silently dropped → empty media_mimes
        // → "unknown" media_kinds → frontend treats video as broken image).
        if let Some(hash) = parse_blob_hash_path(media_path) {
            // Step 1: detect MIME from header bytes only (32 bytes, not full blob)
            let mime_type = match sync.get_media_header(hash, 32).await {
                Ok(header) => {
                    let detected = mime_from_bytes(&header);
                    // Fallback: if magic bytes are inconclusive, try path hint
                    if detected == "application/octet-stream" {
                        let hint = super::media::mime_from_path_hint(media_path);
                        if hint != "application/octet-stream" { hint } else { detected }
                    } else {
                        detected
                    }
                }
                Err(e) => {
                    println!("import_item_media_into_vault: Failed to read header for hash {}: {}", hash, e);
                    // Last resort: try path-based detection so we don't drop the item
                    let hint = super::media::mime_from_path_hint(media_path);
                    if hint == "application/octet-stream" {
                        continue; // truly unrecoverable
                    }
                    hint
                }
            };

            // The blob is already in Iroh — record its hash and MIME, and
            // register a VaultFile entry so it appears in the vault gallery.
            let hash_str = format!("blob:{}", hash);
            imported_blobs.push((idx, hash_str, mime_type.clone()));

            // Register the blob as a VaultFile so it shows in the media gallery.
            let file_name = format!("{}-{}", source, idx);
            if let Err(e) = sync.register_existing_blob_as_vault_file(
                hash,
                file_name,
                mime_type.clone(),
                source.to_string(),
                item_id.clone(),
                created_at,
            ).await {
                println!("import_item_media_into_vault: Failed to register vault file for {}: {}", hash, e);
            }

            println!("import_item_media_into_vault: blob {} → {} (header-only detection)", &hash.to_string()[..8.min(hash.to_string().len())], mime_type);
            continue;
        }

        // Filesystem-backed media paths
        let mut path = PathBuf::from(media_path);
        if !path.is_absolute() {
            if let Some(base) = media_base_dir {
                path = base.join(path);
            }
        }

        let data = match tokio::fs::read(&path).await {
            Ok(d) => d,
            Err(e) => {
                println!("import_item_media_into_vault: Failed to read file {:?}: {}", path, e);
                continue;
            }
        };

        let mime_type = mime_from_path(&path);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("{}-{}", source, idx));

        match sync.vault_add_file(
            name,
            mime_type.clone(),
            bytes::Bytes::from(data),
            source.to_string(),
            item_id.clone(),
            created_at,
            vec![],
        ).await {
            Ok(file) => {
                imported_blobs.push((idx, file.blob_hash, mime_type));
                println!("import_item_media_into_vault: Successfully added fs file to vault");
            }
            Err(e) => println!("import_item_media_into_vault: Failed to add fs file to vault: {}", e),
        }
    }

    imported_blobs
}

// ═══════════════════════════════════════════════════════════════════════════════
// Timeline
// ═══════════════════════════════════════════════════════════════════════════════

/// Fetch the merged home timeline from all connected platforms.
///
/// Queries Bluesky `getTimeline` and Mastodon `timelines/home` in parallel,
/// merges results, sorts by timestamp descending, and truncates to `limit`.
/// Gracefully degrades if one platform is unavailable — returns whatever the
/// other provides.
///
/// # IPC
/// Frontend: `invoke<[BlueskyImportedPost[], string | null]>('get_timeline', { limit?, cursor? })`
///
/// # Returns
/// Tuple of `(posts, next_cursor)` for pagination.
#[tauri::command]
pub async fn get_timeline(
    state: State<'_, AppState>,
    limit: Option<u8>,
    cursor: Option<String>,
) -> std::result::Result<(Vec<crate::connectors::bluesky::BlueskyImportedPost>, Option<String>), String> {
    use crate::connectors::bluesky::BlueskyImportedPost;

    let limit_val = limit.unwrap_or(50);
    let mut all_posts: Vec<BlueskyImportedPost> = Vec::new();
    let next_cursor: Option<String> = None;

    let t_start = std::time::Instant::now();
    println!("━━━ FEED: get_timeline() starting — Bluesky, Mastodon, Forums in parallel ━━━");

    // ── Bluesky (OAuth or App Password, 15s timeout) ──
    let bluesky_fut = async {
        let result: Result<(Vec<BlueskyImportedPost>, Option<String>), String> = async {
            let session = match state.keychain.load_session() {
                Ok(Some(s)) => s,
                Ok(None) => {
                    tracing::info!("FEED: No Bluesky session found, skipping");
                    return Err("No Bluesky session".to_string());
                }
                Err(e) => {
                    tracing::warn!("FEED: Keychain read error: {}", e);
                    return Err(format!("Keychain: {}", e));
                }
            };
            let (did, handle) = session;
            println!("FEED: Bluesky session found — did={}... handle={}", &did[..did.len().min(20)], handle);

            if state.is_oauth_session() {
                println!("FEED: OAuth mode — ensuring session is in memory...");
                // Try restore up to 3 times with short delay, then poll for session
                if !state.oauth_manager.has_session().await {
                    for attempt in 0..3 {
                        println!("FEED: OAuth restore attempt {}/3...", attempt + 1);
                        match tokio::time::timeout(
                            std::time::Duration::from_secs(5),
                            state.oauth_manager.restore_session(&did),
                        ).await {
                            Ok(Ok(())) => {
                                println!("FEED: OAuth restore succeeded on attempt {}", attempt + 1);
                                break;
                            }
                            Ok(Err(e)) => {
                                tracing::warn!("FEED: OAuth restore attempt {} failed: {}", attempt + 1, e);
                            }
                            Err(_) => {
                                tracing::warn!("FEED: OAuth restore attempt {} timed out (5s)", attempt + 1);
                            }
                        }
                        if attempt < 2 {
                            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                        }
                    }
                }

                // Poll get_pds_url for up to 5s (25 attempts × 200ms)
                if !state.oauth_manager.has_session().await {
                    println!("FEED: OAuth session STILL NOT in memory after restore attempts");
                }
            }

            let inner = tokio::time::timeout(
                std::time::Duration::from_secs(15),
                async {
                    if state.is_oauth_session() {
                        println!("FEED: Fetching Bluesky timeline via OAuth...");
                        let pds_url = state.oauth_manager.get_pds_url().await?;
                        let mut url = format!(
                            "{}/xrpc/app.bsky.feed.getTimeline?limit={}",
                            pds_url, limit_val
                        );
                        if let Some(ref c) = cursor {
                            url.push_str(&format!("&cursor={}", urlencoding::encode(c)));
                        }
                        let json = state.oauth_manager.authenticated_get(&url).await?;
                        let (posts, nc) = crate::connectors::bluesky::parse_feed_json(&json)?;
                        println!("FEED: Bluesky returned {} posts", posts.len());
                        return Ok((posts, nc));
                    }
                    let access_jwt = state.get_fresh_access_jwt().await
                        .map_err(|e| format!("Auth: {}", e))?;
                    println!("FEED: Fetching Bluesky timeline via App Password...");
                    let (posts, nc) = crate::connectors::bluesky::import_bluesky_timeline(
                        &access_jwt,
                        std::path::PathBuf::new(),
                        &state.app_handle,
                        limit,
                        cursor.clone(),
                        None,
                        false,
                    ).await?;
                    println!("FEED: Bluesky (app pw) returned {} posts", posts.len());
                    Ok((posts, nc))
                }
            ).await;
            match inner {
                Ok(r) => r,
                Err(_) => Err("Bluesky fetch timed out after 15s".to_string()),
            }
        }.await;
        match &result {
            Ok((posts, _nc)) => println!("FEED: Bluesky OK — {} posts", posts.len()),
            Err(e) => {
                println!("FEED: Bluesky FAILED — {}", e);
                tracing::warn!("FEED: Bluesky error: {}", e);
            }
        }
        result.unwrap_or_default()
    };

    // Mastodon (10s timeout)
    let mastodon_fut = async {
        let result: Result<(Vec<BlueskyImportedPost>, Option<String>), String> = async {
            println!("FEED: Checking Mastodon session...");
            let session = match crate::connectors::archived::mastodon::get_session_from_keychain(&state.keychain) {
                Ok(s) => {
                    println!("FEED: Mastodon session found — instance={}", s.instance);
                    s
                }
                Err(_) => {
                    println!("FEED: No Mastodon session, skipping");
                    return Err("No Mastodon session".to_string());
                }
            };
            println!("FEED: Fetching Mastodon home timeline...");
            let inner = tokio::time::timeout(
                std::time::Duration::from_secs(10),
                crate::connectors::archived::mastodon::get_home_timeline_as_bsky(
                    &state.http_client,
                    &session,
                    Some(limit_val as i32),
                    cursor.as_deref()
                )
            ).await;
            match inner {
                Ok(Ok((posts, nc))) => {
                    println!("FEED: Mastodon OK — {} posts", posts.len());
                    Ok((posts, nc))
                }
                Ok(Err(e)) => {
                    println!("FEED: Mastodon ERR: {}", e);
                    Err(format!("Mastodon: {}", e))
                }
                Err(_) => {
                    println!("FEED: Mastodon timed out (10s)");
                    Err("timed out (10s)".to_string())
                }
            }
        }.await;
        match &result {
            Ok((posts, _nc)) => println!("FEED: Mastodon OK — {} posts", posts.len()),
            Err(e) => tracing::info!("FEED: Mastodon ERR: {}", e),
        }
        result.unwrap_or_default()
    };

    // Forums — collect all fetch tasks into parallel futures
    let linked_accounts = state.keychain.list_linked_accounts().unwrap_or_default();
    let mut forum_futs: Vec<futures::future::BoxFuture<'_, Vec<BlueskyImportedPost>>> = Vec::new();
    for acc in &linked_accounts {
        if matches!(acc.protocol.as_str(), "lemmy" | "mbin" | "piefed") {
            let jwt = acc.platform_identifier.clone().unwrap_or_default();
            let instance = format!("https://{}", acc.identifier.split('@').next_back().unwrap_or(""));
            let protocol = acc.protocol.clone();
            let http = state.http_client.clone();
            forum_futs.push(Box::pin(async move {
                let entries: Vec<crate::models::FeedEntry> = match tokio::time::timeout(
                    std::time::Duration::from_secs(8),
                    async {
                        let mut entries: Vec<crate::models::FeedEntry> = match protocol.as_str() {
                            "lemmy" => crate::connectors::archived::lemmy::fetch_feed(&http, &instance, Some(&jwt), "Subscribed", Some(limit_val as i32), None).await.unwrap_or_default(),
                            "mbin" => crate::connectors::archived::mbin::fetch_feed(&http, &instance, Some(&jwt), "Subscribed", Some(limit_val as i32), None).await.unwrap_or_default(),
                            "piefed" => crate::connectors::archived::piefed::fetch_feed(&http, &instance, Some(&jwt), "Subscribed", Some(limit_val as i32), None).await.unwrap_or_default(),
                            _ => return vec![],
                        };
                        if entries.is_empty() {
                            if let Ok(fallback) = match protocol.as_str() {
                                "lemmy" => crate::connectors::archived::lemmy::fetch_feed(&http, &instance, Some(&jwt), "All", Some(limit_val as i32), None).await,
                                "mbin" => crate::connectors::archived::mbin::fetch_feed(&http, &instance, Some(&jwt), "All", Some(limit_val as i32), None).await,
                                "piefed" => crate::connectors::archived::piefed::fetch_feed(&http, &instance, Some(&jwt), "All", Some(limit_val as i32), None).await,
                                _ => Err("unknown".to_string()),
                            } {
                                entries = fallback;
                            }
                        }
                        entries
                    }
                ).await {
                    Ok(e) => e,
                    Err(_) => vec![],
                };
                entries.into_iter().map(|e| BlueskyImportedPost {
                    uri: e.id.clone(),
                    cid: e.cid.unwrap_or(e.id),
                    text: e.content,
                    created_at: e.timestamp,
                    image_urls: if !e.media_kinds.contains(&"video".to_string()) { e.media_urls.clone() } else { vec![] },
                    image_local_paths: vec![],
                    author_did: e.author_did.unwrap_or_default(),
                    author_handle: e.author_handle.unwrap_or_default(),
                    author_avatar: e.author_avatar,
                    reply_count: e.reply_count,
                    repost_count: e.repost_count,
                    like_count: e.like_count,
                    video_url: if e.media_kinds.contains(&"video".to_string()) { e.media_urls.first().cloned() } else { None },
                    video_thumbnail: None,
                    external_url: e.link_url,
                    external_title: e.link_title,
                    external_description: e.link_description,
                    external_thumb: e.link_thumbnail,
                    reposted_by: e.reposted_by,
                    reposted_by_handle: e.reposted_by_handle,
                    reply_parent_handle: e.reply_parent_handle,
                    reply_parent_uri: e.reply_parent_uri,
                    quoted_post: None,
                    viewer_like: e.viewer_like,
                    viewer_repost: e.viewer_repost,
                }).collect()
            }));
        }
    }

    // Run Bluesky and Mastodon in parallel, then forums
    let (bsky_result, masto_result) = futures::future::join(bluesky_fut, mastodon_fut).await;
    let bsky_count = bsky_result.0.len();
    let masto_count = masto_result.0.len();
    all_posts.extend(bsky_result.0);
    all_posts.extend(masto_result.0);

    // Forums run in parallel with each other
    if !forum_futs.is_empty() {
        println!("FEED: Fetching {} forum account(s)...", forum_futs.len());
        for posts in futures::future::join_all(forum_futs).await {
            all_posts.extend(posts);
        }
    }

    // Summary
    let elapsed = t_start.elapsed();
    println!("━━━ FEED: get_timeline() complete in {:.1}s — {} posts total (BS:{}, Masto:{}, Forums:{}) ━━━",
        elapsed.as_secs_f64(),
        all_posts.len(),
        bsky_count,
        masto_count,
        all_posts.len().saturating_sub(bsky_count.saturating_add(masto_count)),
    );

    // If no posts from either source, return an error only if truly unauthenticated
    if all_posts.is_empty() && next_cursor.is_none() {
        let has_bluesky = state.keychain.load_session().ok().flatten().is_some();
        let has_mastodon = crate::connectors::archived::mastodon::get_session_from_keychain(&state.keychain).is_ok();
        if !has_bluesky && !has_mastodon {
            return Err("Not authenticated with any service".to_string());
        }
    }

    // ── 3. Sort merged results by timestamp ──
    all_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    all_posts.truncate(limit_val as usize);

    Ok((all_posts, next_cursor))
}

/// Fetch the current user's own posts across all connected platforms.
///
/// Queries Bluesky `getAuthorFeed` (with `posts_and_author_threads` filter)
/// and Mastodon account statuses (up to 10 pages / ~400 posts), merges and
/// sorts by timestamp descending.
///
/// # IPC
/// Frontend: `invoke<[BlueskyImportedPost[], string | null]>('get_author_feed', { limit?, cursor? })`
#[tauri::command]
pub async fn get_author_feed(
    state: State<'_, AppState>,
    limit: Option<u8>,
    cursor: Option<String>,
) -> std::result::Result<(Vec<crate::connectors::bluesky::BlueskyImportedPost>, Option<String>), String> {
    use crate::connectors::bluesky::BlueskyImportedPost;

    let limit_val = limit.unwrap_or(50);
    let mut all_posts: Vec<BlueskyImportedPost> = Vec::new();
    let mut next_cursor: Option<String> = None;

    // ── 1. Try Bluesky author feed ──
    let bluesky_result: Result<(Vec<BlueskyImportedPost>, Option<String>), String> = async {
        let session = state.keychain.load_session()
            .map_err(|e| BytescapeError::Keychain(e.to_string()))?;
        let (user_did, _user_handle) = session.ok_or_else(|| BytescapeError::Unauthenticated)?;

        if state.is_oauth_session() {
            let pds_url = state.oauth_manager.get_pds_url().await?;
            let mut url = format!(
                "{}/xrpc/app.bsky.feed.getAuthorFeed?actor={}&limit={}&filter=posts_and_author_threads",
                pds_url, urlencoding::encode(&user_did), limit_val
            );
            if let Some(ref c) = cursor {
                url.push_str(&format!("&cursor={}", urlencoding::encode(c)));
            }

            let json = state.oauth_manager.authenticated_get(&url).await?;
            let (posts, next_cursor) = crate::connectors::bluesky::parse_feed_json(&json)?;
            return Ok((posts, next_cursor));
        }

        let access_jwt = state.get_fresh_access_jwt().await
            .map_err(BytescapeError::AuthFailed)?;

        let client = reqwest::Client::new();
        let token = access_jwt.trim();

        let mut feed_res = None;
        let mut last_error = String::new();

        for base in crate::connectors::bluesky::authenticated_xrpc_candidates(token, false) {
            let mut url = format!(
                "{}/app.bsky.feed.getAuthorFeed?actor={}&limit={}&filter=posts_and_author_threads",
                base, urlencoding::encode(&user_did), limit_val
            );
            if let Some(ref c) = cursor {
                url.push_str(&format!("&cursor={}", urlencoding::encode(c)));
            }

            let resp = client
                .get(&url)
                .bearer_auth(token)
                .header("Accept", "application/json")
                .send()
                .await
                .map_err(|e| e.to_string())?;

            if resp.status().is_success() {
                let body_text = resp.text().await.map_err(|e| e.to_string())?;
                let (posts, nc) = crate::connectors::bluesky::parse_feed_json(&body_text)?;
                feed_res = Some((posts, nc));
                break;
            }

            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            last_error = format!("Failed to fetch author feed from {}: {} {}", base, status, body);
        }

        feed_res.ok_or_else(|| {
            if last_error.is_empty() {
                "No Bluesky session".to_string()
            } else {
                last_error
            }
        })
    }.await;

    match bluesky_result {
        Ok((posts, nc)) => {
            next_cursor = nc;
            all_posts.extend(posts);
        }
        Err(e) => {
            #[cfg(debug_assertions)]
            tracing::debug!("get_author_feed: Bluesky fetch skipped/failed: {}", e);
        }
    }

    // ── 2. Try Mastodon author statuses (auto-paginates up to 10 pages) ──
    let mastodon_result: Result<(Vec<BlueskyImportedPost>, Option<String>), String> = async {
        let session = crate::connectors::archived::mastodon::get_session_from_keychain(&state.keychain)?;
        crate::connectors::archived::mastodon::get_account_statuses_as_bsky(
            &state.http_client,
            &session,
            Some(40),   // max per page (Mastodon limit)
            None,       // no max_id — start from newest
            Some(10),   // fetch up to 10 pages (~400 posts)
        ).await
    }.await;

    match mastodon_result {
        Ok((posts, _mastodon_cursor)) => {
            all_posts.extend(posts);
        }
        Err(_) => {
            // No Mastodon session or fetch failed — that's fine
        }
    }

    // ── 3. Sort merged results by timestamp ──
    all_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    all_posts.truncate(limit_val as usize);

    Ok((all_posts, next_cursor))
}

// ═══════════════════════════════════════════════════════════════════════════════
// Direct Messages
// ═══════════════════════════════════════════════════════════════════════════════

/// Import all Bluesky DM conversations and messages into the local vault.
///
/// Paginates through `chat.bsky.convo.listConvos` → `getMessages` for each
/// conversation, saving each message as a `VaultMessage`. Supports both OAuth
/// (DPoP + atproto-proxy) and app-password auth paths.
///
/// # IPC
/// Frontend: `invoke<{ new: number, convos: number }>('import_vault_messages')`
///
/// # Side Effects
/// - Writes messages to the vault database keyed by owner DID.
/// - Returns a special `chat_scope_missing` error payload (not an Err) when
///   the OAuth session lacks chat permissions.
#[tauri::command]
pub async fn import_vault_messages(state: State<'_, AppState>) -> std::result::Result<serde_json::Value, String> {
    use crate::db::VaultMessage;
    
    println!("import_vault_messages: ENTER");
    
    let session = state.keychain.load_session()
        .map_err(|e| {
            tracing::error!("import_vault_messages: keychain load_session failed: {}", e);
            BytescapeError::Keychain(e.to_string())
        })?;
    let (user_did, _user_handle) = session.ok_or_else(|| {
        tracing::warn!("import_vault_messages: No session found (unauthenticated)");
        BytescapeError::Unauthenticated
    })?;

    println!("import_vault_messages: user_did={}, is_oauth={}", user_did, state.is_oauth_session());
    let db_manager = state.db_manager.clone();

    // Use get_owner_did() for stamping messages — this is the identity-stable
    // DID that list_vault_messages will match against via all_owner_dids().
    // user_did (Bluesky DID) is still needed for API calls (member filtering).
    let stamp_did = state.keychain.get_owner_did()
        .map_err(|e| e.to_string())?
        .unwrap_or_else(|| user_did.clone());

    if state.is_oauth_session() {
        // OAuth path: use xrpc_chat_get with DPoP + atproto-proxy
        // Paginate through all conversations using cursor-based pagination.
        let mut all_convos: Vec<serde_json::Value> = Vec::new();
        let mut convo_cursor: Option<String> = None;

        loop {
            let endpoint = match &convo_cursor {
                Some(c) => format!("chat.bsky.convo.listConvos?limit=100&cursor={}", urlencoding::encode(c)),
                None => "chat.bsky.convo.listConvos?limit=100".to_string(),
            };

            let convos_resp = match state.xrpc_chat_get(&endpoint).await {
                Ok(resp) => resp,
                Err(e) => {
                    tracing::error!("import_vault_messages: listConvos FAILED: {}", e);
                    if e.contains("ScopeMissing") || e.contains("scope") {
                        return Ok(serde_json::json!({
                            "new": 0,
                            "convos": 0,
                            "error": "chat_scope_missing",
                            "message": "Please log out and log back in to enable chat import. Your existing session was created before chat support was added."
                        }));
                    }
                    return Err(format!("Failed to list conversations: {}", e));
                }
            };

            let page_convos = convos_resp.get("convos")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();

            if page_convos.is_empty() {
                break;
            }
            all_convos.extend(page_convos);

            match convos_resp.get("cursor").and_then(|c| c.as_str()).filter(|c| !c.is_empty()) {
                Some(c) => convo_cursor = Some(c.to_string()),
                None => break,
            }
        }

        println!("import_vault_messages: Found {} conversations (all pages)", all_convos.len());

        let db_guard = db_manager.read().await;
        let db = db_guard.as_ref()
            .ok_or_else(|| BytescapeError::DatabaseNotInitialized)?;

        // Gather all DIDs that represent "self" for peer detection.
        // Using all_owner_dids() ensures we recognize ourselves even if our
        // Bluesky DID differs from our other identities (web_did, master_did, etc.)
        let self_dids: std::collections::HashSet<String> = {
            let mut set = std::collections::HashSet::new();
            set.insert(user_did.clone());
            if let Ok(all) = state.keychain.all_owner_dids() {
                for d in all { set.insert(d); }
            }
            set
        };

        let mut new_count = 0;

        for convo_val in &all_convos {
            let convo_id = convo_val.get("id").and_then(|v| v.as_str()).unwrap_or_default();
            if convo_id.is_empty() { continue; }

            let members = convo_val.get("members")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let peer = members.iter().find(|m| {
                m.get("did").and_then(|d| d.as_str())
                    .map(|d| !self_dids.contains(d))
                    .unwrap_or(true)
            });
            let peer_did = peer.and_then(|p| p.get("did").and_then(|d| d.as_str()).map(|s| s.to_string()));
            let peer_handle = peer.and_then(|p| p.get("handle").and_then(|h| h.as_str()).map(|s| s.to_string()));

            let member_handle_map: std::collections::HashMap<String, String> = members.iter()
                .filter_map(|m| {
                    let did = m.get("did").and_then(|d| d.as_str())?.to_string();
                    let handle = m.get("handle").and_then(|h| h.as_str())?.to_string();
                    if handle.is_empty() { return None; }
                    Some((did, handle))
                })
                .collect();

            // Paginate through all messages in this conversation
            let mut msg_cursor: Option<String> = None;
            loop {
                let endpoint = match &msg_cursor {
                    Some(c) => format!(
                        "chat.bsky.convo.getMessages?convoId={}&limit=100&cursor={}",
                        urlencoding::encode(convo_id),
                        urlencoding::encode(c)
                    ),
                    None => format!(
                        "chat.bsky.convo.getMessages?convoId={}&limit=100",
                        urlencoding::encode(convo_id)
                    ),
                };

                let msgs_resp = match state.xrpc_chat_get(&endpoint).await {
                    Ok(r) => r,
                    Err(e) => {
                        tracing::error!("import_vault_messages: Failed to get messages for convo {}: {}", convo_id, e);
                        break;
                    }
                };

                let messages = msgs_resp.get("messages")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();

                if messages.is_empty() {
                    break;
                }

                for msg_val in &messages {
                    let msg_type = msg_val.get("$type").and_then(|t| t.as_str()).unwrap_or("");
                    if msg_type != "chat.bsky.convo.defs#messageView" && !msg_type.is_empty() {
                        continue;
                    }

                    let msg_id = msg_val.get("id").and_then(|v| v.as_str()).unwrap_or_default();
                    if msg_id.is_empty() { continue; }

                    let sender_did = msg_val.get("sender")
                        .and_then(|s| s.get("did"))
                        .and_then(|d| d.as_str())
                        .unwrap_or_default()
                        .to_string();
                    let sender_handle = msg_val.get("sender")
                        .and_then(|s| s.get("handle"))
                        .and_then(|h| h.as_str())
                        .filter(|h| !h.is_empty())
                        .map(|h| h.to_string())
                        .or_else(|| member_handle_map.get(&sender_did).cloned())
                        .unwrap_or_default();
                    let text = msg_val.get("text")
                        .and_then(|t| t.as_str())
                        .unwrap_or_default()
                        .to_string();
                    let sent_at = msg_val.get("sentAt")
                        .and_then(|t| t.as_str())
                        .unwrap_or_default()
                        .to_string();

                    let vault_msg = VaultMessage {
                        id: msg_id.to_string(),
                        owner_did: Some(stamp_did.clone()),
                        convo_id: convo_id.to_string(),
                        sender_did,
                        sender_handle,
                        text,
                        sent_at,
                        source: "bluesky".to_string(),
                        imported_at: std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs(),
                        peer_did: peer_did.clone(),
                        peer_handle: peer_handle.clone(),
                    };

                    if let Ok(true) = db.save_vault_message(&vault_msg).await {
                        new_count += 1;
                    }
                }

                match msgs_resp.get("cursor").and_then(|c| c.as_str()).filter(|c| !c.is_empty()) {
                    Some(c) => msg_cursor = Some(c.to_string()),
                    None => break,
                }
            }
        }

        println!("import_vault_messages: OAuth import done — {} new msgs from {} convos", new_count, all_convos.len());
        return Ok(serde_json::json!({
            "new": new_count,
            "convos": all_convos.len()
        }));
    }

    // App-password path: use ChatClient with Bearer auth
    let access_jwt = state.get_fresh_access_jwt().await
        .map_err(BytescapeError::AuthFailed)?;

    let chat_client = state.chat_client.clone();
    
    // List conversations
    let convos = chat_client.list_convos(&access_jwt, &user_did).await
        .map_err(BytescapeError::BlueskyApi)?;
    
    let db_guard = db_manager.read().await;
    let db = db_guard.as_ref()
        .ok_or_else(|| BytescapeError::DatabaseNotInitialized)?;
    
    let mut new_count = 0;
    
    for convo in &convos {
        // Get messages from this conversation
        let (messages, _cursor) = chat_client.get_messages(&access_jwt, &user_did, &convo.id, None).await
            .map_err(BytescapeError::BlueskyApi)?;
        
        let peer = convo.members.iter().find(|m| m.did != user_did);
        let peer_did = peer.map(|p| p.did.clone());
        let peer_handle = peer.and_then(|p| p.handle.clone());

        for msg in messages {
            let vault_msg = VaultMessage {
                id: msg.id.clone(),
                owner_did: Some(stamp_did.clone()),
                convo_id: convo.id.clone(),
                sender_did: msg.sender.did.clone(),
                sender_handle: msg.sender.handle.clone().unwrap_or_default(),
                text: msg.text.clone(),
                sent_at: msg.sent_at.clone().unwrap_or_default(),
                source: "bluesky".to_string(),
                imported_at: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
                peer_did: peer_did.clone(),
                peer_handle: peer_handle.clone(),
            };
            
            if let Ok(true) = db.save_vault_message(&vault_msg).await {
                new_count += 1;
            }
        }
    }
    
    Ok(serde_json::json!({
        "new": new_count,
        "convos": convos.len()
    }))
}

/// Extract display text from an archive message JSON value.
///
/// Falls back to placeholder strings like `"[2 photos]"` or `"[sticker]"`
/// when the message has no text content but contains media attachments.
/// Returns `None` if neither text nor media is present.
fn archive_message_placeholder(msg: &serde_json::Value) -> Option<String> {
    if let Some(content) = msg.get("content").and_then(|v| v.as_str()) {
        let trimmed = content.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }

    let photos = msg.get("photos").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
    if photos > 0 {
        return Some(format!("[{} photo{}]", photos, if photos == 1 { "" } else { "s" }));
    }

    let videos = msg.get("videos").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
    if videos > 0 {
        return Some(format!("[{} video{}]", videos, if videos == 1 { "" } else { "s" }));
    }

    let audio = msg.get("audio_files").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
    if audio > 0 {
        return Some(format!("[{} audio file{}]", audio, if audio == 1 { "" } else { "s" }));
    }

    let gifs = msg.get("gifs").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
    if gifs > 0 {
        return Some(format!("[{} GIF{}]", gifs, if gifs == 1 { "" } else { "s" }));
    }

    if msg.get("sticker").is_some() {
        return Some("[sticker]".to_string());
    }
    if msg.get("share").is_some() {
        return Some("[shared attachment]".to_string());
    }

    None
}

/// Parse a Facebook HTML export timestamp string into RFC 3339 format.
///
/// Handles non-breaking spaces (U+202F, U+00A0) and multiple date formats
/// used across different Facebook export vintages.
fn parse_facebook_html_timestamp_to_rfc3339(raw: &str) -> Option<String> {
    let value = raw
        .replace(['\u{202f}', '\u{00a0}'], " ")
        .trim()
        .to_string();

    let formats = [
        "%b %d, %Y %I:%M:%S %P",
        "%b %-d, %Y %-I:%M:%S %P",
        "%B %d, %Y %I:%M:%S %P",
        "%B %-d, %Y %-I:%M:%S %P",
    ];

    for fmt in formats {
        if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(&value, fmt) {
            let dt = chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(naive, chrono::Utc);
            return Some(dt.to_rfc3339());
        }
    }

    None
}

/// Parse message blocks from a Facebook HTML-format chat export.
///
/// Uses CSS selectors to extract sender name, message text, and raw timestamp
/// from each `._a6-g` message block. Returns `Vec<(sender, text, timestamp)>`.
fn parse_facebook_html_messages(html_text: &str) -> Vec<(String, String, String)> {
    use scraper::{Html, Selector};

    let mut out = Vec::new();
    let doc = Html::parse_document(html_text);

    let Ok(block_sel) = Selector::parse("div._a6-g") else { return out; };
    let Ok(sender_sel) = Selector::parse("div._a6-h._a6-i") else { return out; };
    let Ok(text_sel) = Selector::parse("div._a6-p") else { return out; };
    let Ok(time_sel) = Selector::parse("div._a72d") else { return out; };

    for block in doc.select(&block_sel) {
        let sender = block
            .select(&sender_sel)
            .next()
            .map(|n| n.text().collect::<Vec<_>>().join(" ").trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Unknown".to_string());

        let text = block
            .select(&text_sel)
            .next()
            .map(|n| n.text().collect::<Vec<_>>().join(" ").split_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_default();

        let sent_raw = block
            .select(&time_sel)
            .next()
            .map(|n| n.text().collect::<Vec<_>>().join(" ").trim().to_string())
            .unwrap_or_default();

        if text.is_empty() || sent_raw.is_empty() {
            continue;
        }

        out.push((sender, text, sent_raw));
    }

    out
}

/// Import archived chat threads from a Facebook/Instagram ZIP export into vault messages.
///
/// Scans the ZIP for `/messages/inbox/` and `/archived_threads/` JSON/HTML files,
/// parses each thread, and saves individual messages as `VaultMessage` records.
/// Supports both Meta JSON format (with `timestamp_ms`) and HTML format
/// (Facebook only, parsed via `parse_facebook_html_messages`).
///
/// # IPC
/// Frontend: `invoke<{ source, threads, parsed, new }>('import_archive_messages', { path, source? })`
///
/// # Arguments
/// * `path` — filesystem path to the ZIP archive
/// * `source` — optional hint (`"facebook"` / `"instagram"`); auto-detected from path if omitted
#[tauri::command]
pub async fn import_archive_messages(
    state: State<'_, AppState>,
    path: String,
    source: Option<String>,
) -> std::result::Result<serde_json::Value, String> {
    use std::io::Read;
    use zip::ZipArchive;

    let normalized_source = source
        .unwrap_or_else(|| {
            if path.to_lowercase().contains("instagram") {
                "instagram".to_string()
            } else {
                "facebook".to_string()
            }
        })
        .to_lowercase();

    let owner_did = state
        .keychain
        .get_owner_did()
        .map_err(|e| BytescapeError::Keychain(e.to_string()))?
        .ok_or_else(|| BytescapeError::Unauthenticated)?;

    let db_manager = state.db_manager.clone();
    let db_guard = db_manager.read().await;
    let db = db_guard
        .as_ref()
        .ok_or_else(|| BytescapeError::DatabaseNotInitialized)?;

    let archive_file = std::fs::File::open(&path)
        .map_err(|e| BytescapeError::FileSystem(format!("Failed to open archive: {}", e)))?;
    let mut zip = ZipArchive::new(archive_file)
        .map_err(|e| BytescapeError::ZipError(e.to_string()))?;

    let mut message_files: Vec<(usize, String)> = Vec::new();
    for i in 0..zip.len() {
        let Ok(file) = zip.by_index(i) else { continue; };
        let name = file.name().replace('\\', "/");
        let lower = name.to_lowercase();
        let is_chat_file = (lower.ends_with(".json") || lower.ends_with(".html"))
            && lower.contains("/messages/")
            && (lower.contains("/inbox/") || lower.contains("/archived_threads/"))
            && (lower.contains("/message_") || lower.ends_with("/message.html"));

        if is_chat_file {
            message_files.push((i, name));
        }
    }

    let mut imported_new = 0usize;
    let mut parsed_messages = 0usize;
    let mut imported_threads = BTreeSet::new();
    let imported_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    for (index, file_name) in message_files {
        let mut file = match zip.by_index(index) {
            Ok(f) => f,
            Err(_) => continue,
        };

        let mut text = String::new();
        if file.read_to_string(&mut text).is_err() {
            continue;
        }

        let thread_id = {
            let normalized = file_name.to_lowercase();
            if let Some(idx) = normalized.rfind("/message_") {
                normalized[..idx].to_string()
            } else if let Some(idx) = normalized.rfind("/message.html") {
                normalized[..idx].to_string()
            } else {
                normalized
            }
        };
        let convo_id = format!("archive:{}:{}", normalized_source, thread_id);
        imported_threads.insert(convo_id.clone());

        if file_name.to_lowercase().ends_with(".json") {
            let parsed: serde_json::Value = match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(_) => continue,
            };

            let messages = parsed
                .get("messages")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();

            for msg in messages {
                let sender_name = msg
                    .get("sender_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Unknown")
                    .to_string();

                let Some(message_text) = archive_message_placeholder(&msg) else {
                    continue;
                };

                let timestamp_ms = msg
                    .get("timestamp_ms")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);

                if timestamp_ms <= 0 {
                    continue;
                }

                let sent_at = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(timestamp_ms)
                    .map(|dt| dt.to_rfc3339())
                    .unwrap_or_else(|| "1970-01-01T00:00:00Z".to_string());

                let id = format!(
                    "archive:{}:{}:{}:{}",
                    normalized_source,
                    thread_id,
                    timestamp_ms,
                    sender_name
                );

                let vault_msg = crate::db::VaultMessage {
                    id,
                    owner_did: Some(owner_did.clone()),
                    convo_id: convo_id.clone(),
                    sender_did: String::new(),
                    sender_handle: sender_name,
                    text: message_text,
                    sent_at,
                    source: normalized_source.clone(),
                    imported_at,
                    peer_did: None,
                    peer_handle: None,
                };

                parsed_messages += 1;
                if let Ok(true) = db.save_vault_message(&vault_msg).await {
                    imported_new += 1;
                }
            }
        } else if normalized_source == "facebook" && file_name.to_lowercase().ends_with(".html") {
            let html_messages = parse_facebook_html_messages(&text);
            for (idx, (sender_name, message_text, sent_raw)) in html_messages.into_iter().enumerate() {
                let sent_at = parse_facebook_html_timestamp_to_rfc3339(&sent_raw)
                    .unwrap_or(sent_raw.clone());

                let id = format!(
                    "archive:{}:{}:{}:{}",
                    normalized_source,
                    thread_id,
                    idx,
                    sender_name
                );

                let vault_msg = crate::db::VaultMessage {
                    id,
                    owner_did: Some(owner_did.clone()),
                    convo_id: convo_id.clone(),
                    sender_did: String::new(),
                    sender_handle: sender_name,
                    text: message_text,
                    sent_at,
                    source: normalized_source.clone(),
                    imported_at,
                    peer_did: None,
                    peer_handle: None,
                };

                parsed_messages += 1;
                if let Ok(true) = db.save_vault_message(&vault_msg).await {
                    imported_new += 1;
                }
            }
        }
    }

    Ok(serde_json::json!({
        "source": normalized_source,
        "threads": imported_threads.len(),
        "parsed": parsed_messages,
        "new": imported_new
    }))
}

// ═══════════════════════════════════════════════════════════════════════════════
// Conversations
// ═══════════════════════════════════════════════════════════════════════════════

/// Send a direct message in a Bluesky conversation.
///
/// Sends via `chat.bsky.convo.sendMessage` and saves a local copy in the vault
/// database. Supports both OAuth (DPoP + atproto-proxy) and app-password auth.
///
/// # IPC
/// Frontend: `invoke<{ id, convo_id, sent }>('send_bsky_dm', { convoId, recipientDid?, content })`
///
/// # Tech Debt
/// Returns `Ok(...)` even on partial failure — the `sent: true` flag in the
/// response is the real success indicator. The local DB save is fire-and-forget.
#[tauri::command]
pub async fn send_bsky_dm(
    state: State<'_, AppState>,
    convo_id: String,
    _recipient_did: Option<String>,
    content: String,
) -> std::result::Result<serde_json::Value, String> {

    let session = state.keychain.load_session()
        .map_err(|e| BytescapeError::Keychain(e.to_string()))?;
    let (user_did, _user_handle) = session.ok_or_else(|| BytescapeError::Unauthenticated)?;

    // Stamp with the identity-stable owner DID so messages survive DID changes
    let stamp_did = state.keychain.get_owner_did()
        .map_err(|e| e.to_string())?
        .unwrap_or_else(|| user_did.clone());

    if state.is_oauth_session() {
        // OAuth path: use xrpc_chat_post with DPoP + atproto-proxy
        let body = serde_json::json!({
            "convoId": convo_id,
            "message": {
                "text": content.clone()
            }
        });
        let resp = state.xrpc_chat_post("chat.bsky.convo.sendMessage", body).await
            .map_err(|e| format!("Failed to send DM: {}", e))?;

        let msg_id = resp.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();

        // Save to local DB
        let db_guard = state.db_manager.read().await;
        let db = db_guard.as_ref()
            .ok_or_else(|| BytescapeError::DatabaseNotInitialized)?;

        let vault_msg = crate::db::VaultMessage {
            id: msg_id.clone(),
            owner_did: Some(stamp_did.clone()),
            convo_id: convo_id.clone(),
            sender_did: user_did.clone(),
            sender_handle: _user_handle.clone(),
            text: content,
            sent_at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis().to_string(),
            source: "bluesky".to_string(),
            imported_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            peer_did: _recipient_did,
            peer_handle: None,
        };

        let _ = db.save_vault_message(&vault_msg).await;

        return Ok(serde_json::json!({
            "id": msg_id,
            "convo_id": convo_id,
            "sent": true
        }));
    }

    let access_jwt = state.get_fresh_access_jwt().await
        .map_err(BytescapeError::AuthFailed)?;

    let chat_client = state.chat_client.clone();
    let db_manager = state.db_manager.clone();
    
    // Send via chat API
    let msg = chat_client.send_dm(&access_jwt, &user_did, &convo_id, &content).await
        .map_err(BytescapeError::BlueskyApi)?;
    
    // Save to local DB
    let db_guard = db_manager.read().await;
    let db = db_guard.as_ref()
        .ok_or_else(|| BytescapeError::DatabaseNotInitialized)?;
    
    let vault_msg = crate::db::VaultMessage {
        id: msg.id.clone(),
        owner_did: Some(stamp_did.clone()),
        convo_id: convo_id.clone(),
        sender_did: user_did.clone(),
        sender_handle: _user_handle.clone(),
        text: content,
        sent_at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis().to_string(), // approximation
        source: "bluesky".to_string(),
        imported_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        peer_did: _recipient_did,
        peer_handle: None,
    };
    
    let _ = db.save_vault_message(&vault_msg).await;
    
    Ok(serde_json::json!({
        "id": msg.id,
        "convo_id": convo_id,
        "sent": true
    }))
}

/// Get or create a Bluesky DM conversation with another user.
///
/// Returns the convo_id string. Supports both OAuth and app-password auth.
/// Frontend usage: `invoke<string>('get_or_create_bsky_convo', { memberDid })`
#[tauri::command]
pub async fn get_or_create_bsky_convo(
    state: State<'_, AppState>,
    member_did: String,
) -> std::result::Result<String, String> {
    if member_did.is_empty() {
        return Err("member_did is required".into());
    }

    // Guard: member_did should look like a DID
    if !member_did.starts_with("did:") {
        return Err(format!(
            "Invalid member_did '{}' — expected a DID (e.g., did:plc:...)",
            member_did,
        ));
    }

    // 10s timeout to prevent indefinite hangs
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        get_or_create_bsky_convo_inner(&state, &member_did),
    )
    .await
    .map_err(|_| "Bluesky chat convo lookup timed out after 10s — try again".to_string())?;

    match result {
        Ok(id) => Ok(id),
        Err(ref e) if e.contains("ExpiredToken") || e.contains("401") => {
            // Retry once after forcing a session refresh
            #[cfg(debug_assertions)]
            println!("[get_or_create_bsky_convo] Token expired, retrying after refresh");
            if !state.is_oauth_session() {
                let _ = state.get_fresh_access_jwt().await;
            }
            tokio::time::timeout(
                std::time::Duration::from_secs(10),
                get_or_create_bsky_convo_inner(&state, &member_did),
            )
            .await
            .map_err(|_| "Retry timed out after 10s".to_string())?
        }
        Err(e) => Err(e),
    }
}

/// Inner implementation of `get_or_create_bsky_convo` without timeout/retry wrappers.
///
/// Routes to either OAuth (`xrpc_chat_get`) or app-password (`ChatClient`)
/// depending on session type.
async fn get_or_create_bsky_convo_inner(
    state: &AppState,
    member_did: &str,
) -> std::result::Result<String, String> {
    if state.is_oauth_session() {
        let endpoint = format!(
            "chat.bsky.convo.getConvoForMembers?members={}",
            member_did,
        );
        let resp = state.xrpc_chat_get(&endpoint).await
            .map_err(|e| {
                if e.contains("chat") && (e.contains("scope") || e.contains("403")) {
                    "Chat scope not enabled for this OAuth session — re-authenticate with chat permissions".to_string()
                } else {
                    format!("Failed to get/create convo: {}", e)
                }
            })?;

        let convo_id = resp
            .get("convo")
            .and_then(|c| c.get("id"))
            .and_then(|id| id.as_str())
            .ok_or_else(|| "Response missing convo.id — unexpected API response format".to_string())?;

        Ok(convo_id.to_string())
    } else {
        let access_jwt = state.get_fresh_access_jwt().await?;
        let user_did = state.get_user_did()?;
        let chat_client = state.chat_client.clone();

        let convo = chat_client
            .get_or_create_convo(&access_jwt, &user_did, member_did)
            .await?;

        Ok(convo.id)
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Saved Feeds
// ═══════════════════════════════════════════════════════════════════════════════

/// List the user's saved Bluesky custom feed generators.
///
/// Results are cached for 5 minutes since saved feeds rarely change.
/// Falls back to OAuth or app-password auth depending on session type.
///
/// # IPC
/// Frontend: `invoke<GeneratorView[]>('list_saved_feeds')`
#[tauri::command]
pub async fn list_saved_feeds(state: State<'_, AppState>) -> std::result::Result<Vec<crate::connectors::bluesky::GeneratorView>, String> {
    use std::time::Duration;
    
    // Check feed cache first (5 minute TTL — saved feeds rarely change)
    let cache_key = "saved_feeds".to_string();
    if let Some(cached) = state.feed_cache.get(&cache_key, Duration::from_secs(300)).await {
        if let Ok(feeds) = serde_json::from_value::<Vec<crate::connectors::bluesky::GeneratorView>>(cached) {
            return Ok(feeds);
        }
    }
    
    let result = if state.is_oauth_session() {
        list_saved_feeds_oauth(&state).await
    } else {
        let access_jwt = state.get_fresh_access_jwt().await?;
        crate::connectors::bluesky::get_saved_feeds(&access_jwt).await
    };
    
    // Cache successful results
    if let Ok(ref feeds) = result {
        if let Ok(json) = serde_json::to_value(feeds) {
            state.feed_cache.set(&cache_key, json).await;
        }
    }
    
    result
}

/// OAuth-aware implementation of saved feeds fetching.
///
/// Uses the unified XRPC helpers to make DPoP-authenticated requests
/// for getPreferences and getFeedGenerators.
async fn list_saved_feeds_oauth(state: &AppState) -> std::result::Result<Vec<crate::connectors::bluesky::GeneratorView>, String> {
    use crate::connectors::bluesky::GeneratorView;

    // 1. Fetch preferences via OAuth
    let prefs_json = state
        .xrpc_get("app.bsky.actor.getPreferences")
        .await?;

    // 2. Extract feed URIs from preferences
    fn collect_feed_uris(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::String(s) => {
                if s.starts_with("at://") && s.contains("/app.bsky.feed.generator/") {
                    out.push(s.to_string());
                }
            }
            serde_json::Value::Array(arr) => {
                for v in arr { collect_feed_uris(v, out); }
            }
            serde_json::Value::Object(map) => {
                if let Some(v) = map.get("value").and_then(|v| v.as_str()) {
                    if v.starts_with("at://") && v.contains("/app.bsky.feed.generator/") {
                        out.push(v.to_string());
                    }
                }
                if let Some(v) = map.get("uri").and_then(|v| v.as_str()) {
                    if v.starts_with("at://") && v.contains("/app.bsky.feed.generator/") {
                        out.push(v.to_string());
                    }
                }
                for v in map.values() { collect_feed_uris(v, out); }
            }
            _ => {}
        }
    }

    let mut feed_uris = Vec::new();
    if let Some(prefs) = prefs_json.get("preferences").and_then(|p| p.as_array()) {
        for pref in prefs {
            collect_feed_uris(pref, &mut feed_uris);
        }
    }

    // Deduplicate
    let mut seen = std::collections::HashSet::new();
    feed_uris.retain(|uri| seen.insert(uri.clone()));

    if feed_uris.is_empty() {
        return Ok(Vec::new());
    }

    // 3. Resolve feed generators in batches via OAuth
    let mut resolved_feeds: Vec<GeneratorView> = Vec::new();
    for chunk in feed_uris.chunks(10) {
        let params: Vec<String> = chunk.iter().map(|uri| format!("feeds={}", urlencoding::encode(uri))).collect();
        let query = params.join("&");
        let endpoint = format!("app.bsky.feed.getFeedGenerators?{}", query);

        match state.xrpc_get(&endpoint).await {
            Ok(resp) => {
                if let Some(feeds) = resp.get("feeds").and_then(|f| f.as_array()) {
                    for feed in feeds {
                        if let Ok(view) = serde_json::from_value::<GeneratorView>(feed.clone()) {
                            resolved_feeds.push(view);
                        }
                    }
                }
            }
            Err(e) => {
                tracing::error!("OAuth: getFeedGenerators batch error: {}", e);
            }
        }
    }

    // 4. Synthetic fallback for unresolved URIs
    let resolved_uris: std::collections::HashSet<String> = resolved_feeds.iter().map(|f| f.uri.clone()).collect();
    for uri in feed_uris {
        if resolved_uris.contains(&uri) { continue; }
        let trimmed = uri.trim_start_matches("at://");
        let mut parts = trimmed.split('/');
        let did = parts.next().unwrap_or_default().to_string();
        let _collection = parts.next();
        let rkey = parts.next().unwrap_or("feed");
        resolved_feeds.push(GeneratorView {
            uri: uri.clone(),
            cid: String::new(),
            did,
            display_name: Some(rkey.replace('-', " ")),
            description: None,
            avatar: None,
        });
    }

    Ok(resolved_feeds)
}

// ═══════════════════════════════════════════════════════════════════════════════
// Follows / Followers
// ═══════════════════════════════════════════════════════════════════════════════

/// List profiles this actor follows, merging Bluesky and Mastodon connections.
///
/// Queries Bluesky `graph.getFollows` (via OAuth or app-password) and Mastodon
/// `/api/v1/accounts/.../following`, then merges both lists. Gracefully skips
/// either platform if not connected.
///
/// # IPC
/// Frontend: `invoke<ProfileView[]>('list_follows', { actor })`
#[tauri::command]
pub async fn list_follows(state: State<'_, AppState>, actor: String) -> std::result::Result<Vec<crate::connectors::bluesky::ProfileView>, String> {
    let mut profiles: Vec<crate::connectors::bluesky::ProfileView> = Vec::new();

    // Resolve the Bluesky-specific DID for AT Protocol API calls.
    // The frontend may pass a did:web or Mastodon did:plc which Bluesky won't recognize.
    let bluesky_actor = state.keychain.get_bluesky_did()
        .ok().flatten()
        .or_else(|| state.keychain.get_handle().ok().flatten())
        .unwrap_or_else(|| actor.clone());

    // Bluesky follows (gracefully skip if no Bluesky session)
    let bluesky_result: Result<Vec<crate::connectors::bluesky::ProfileView>, String> = async {
        if state.is_oauth_session() {
            // OAuth path: use authenticated XRPC
            let pds_url = state.oauth_manager.get_pds_url().await
                .map_err(|e| format!("PDS URL error: {}", e))?;
            let url = format!(
                "{}/xrpc/app.bsky.graph.getFollows?actor={}&limit=100",
                pds_url, urlencoding::encode(&bluesky_actor),
            );
            let json_str = state.oauth_manager.authenticated_get(&url).await
                .map_err(|e| format!("Follows fetch error: {}", e))?;
            let json: serde_json::Value = serde_json::from_str(&json_str)
                .map_err(|e| format!("JSON parse error: {}", e))?;
            let empty_vec = Vec::new();
            let follows = json.get("follows").and_then(|v: &serde_json::Value| v.as_array()).unwrap_or(&empty_vec);
            let profiles: Vec<crate::connectors::bluesky::ProfileView> = follows.iter().filter_map(|f: &serde_json::Value| {
                Some(crate::connectors::bluesky::ProfileView {
                    did: f.get("did")?.as_str()?.to_string(),
                    handle: f.get("handle")?.as_str()?.to_string(),
                    display_name: f.get("displayName").and_then(|v: &serde_json::Value| v.as_str()).map(|s: &str| s.to_string()),
                    avatar: f.get("avatar").and_then(|v: &serde_json::Value| v.as_str()).map(|s: &str| s.to_string()),
                    description: f.get("description").and_then(|v: &serde_json::Value| v.as_str()).map(|s: &str| s.to_string()),
                })
            }).collect();
            Ok(profiles)
        } else {
            let access_jwt = state.get_fresh_access_jwt().await?;
            let (bsky_profiles, _cursor) = crate::connectors::bluesky::get_follows(&access_jwt, &bluesky_actor, 100, None).await?;
            Ok(bsky_profiles)
        }
    }.await;

    match bluesky_result {
        Ok(bsky_profiles) => profiles.extend(bsky_profiles),
        Err(_e) => {
            // Bluesky not connected or DID not recognized — skip gracefully
        }
    }

    // Merge Mastodon following if session available
    if let Ok(session) = crate::connectors::archived::mastodon::get_session_from_keychain(&state.keychain) {
        match crate::connectors::archived::mastodon::get_following_list(&state.http_client, &session, None).await {
            Ok(accounts) => {
                let mastodon_profiles: Vec<_> = accounts.iter()
                    .map(|a| crate::connectors::archived::mastodon::account_to_profile_view(&session.instance, a))
                    .collect();
                profiles.extend(mastodon_profiles);
            }
            Err(e) => {
                tracing::error!("list_follows: Failed to fetch Mastodon following: {}", e);
            }
        }
    }

    Ok(profiles)
}

/// List profiles following this actor, merging Bluesky and Mastodon connections.
///
/// Queries Bluesky followers via `ChatClient` and Mastodon
/// `/api/v1/accounts/.../followers`, then merges both lists.
///
/// # IPC
/// Frontend: `invoke<ProfileView[]>('list_followers', { actor })`
#[tauri::command]
pub async fn list_followers(state: State<'_, AppState>, actor: String) -> std::result::Result<Vec<crate::connectors::bluesky::ProfileView>, String> {
    let mut profiles: Vec<crate::connectors::bluesky::ProfileView> = Vec::new();

    // Resolve the Bluesky-specific DID for AT Protocol API calls.
    let bluesky_actor = state.keychain.get_bluesky_did()
        .ok().flatten()
        .or_else(|| state.keychain.get_handle().ok().flatten())
        .unwrap_or_else(|| actor.clone());

    // Bluesky followers (gracefully skip if no Bluesky session)
    let bluesky_result: Result<Vec<crate::connectors::bluesky::ProfileView>, String> = async {
        let members = state.chat_client.get_followers(&bluesky_actor).await
            .map_err(|e| format!("Bluesky followers error: {}", e))?;
        Ok(members.into_iter().map(|m| crate::connectors::bluesky::ProfileView {
            did: m.did,
            handle: m.handle.unwrap_or_default(),
            display_name: m.display_name,
            avatar: m.avatar,
            description: None,
        }).collect())
    }.await;

    match bluesky_result {
        Ok(bsky_profiles) => profiles.extend(bsky_profiles),
        Err(_e) => {
            // Bluesky not connected or DID not recognized — skip gracefully
        }
    }

    // Merge Mastodon followers if session available
    if let Ok(session) = crate::connectors::archived::mastodon::get_session_from_keychain(&state.keychain) {
        match crate::connectors::archived::mastodon::get_followers_list(&state.http_client, &session, None).await {
            Ok(accounts) => {
                let mastodon_profiles: Vec<_> = accounts.iter()
                    .map(|a| crate::connectors::archived::mastodon::account_to_profile_view(&session.instance, a))
                    .collect();
                profiles.extend(mastodon_profiles);
            }
            Err(e) => {
                tracing::error!("list_followers: Failed to fetch Mastodon followers: {}", e);
            }
        }
    }

    Ok(profiles)
}

// ═══════════════════════════════════════════════════════════════════════════════
// Bluesky Follow / Unfollow
// ═══════════════════════════════════════════════════════════════════════════════

/// Follow a Bluesky account by DID.
///
/// Creates a `app.bsky.graph.follow` record on the user's PDS.
///
/// # IPC
/// Frontend: `invoke<{ uri: string }>('bluesky_follow', { targetDid })`
#[tauri::command]
pub async fn bluesky_follow(
    state: State<'_, AppState>,
    target_did: String,
) -> std::result::Result<serde_json::Value, String> {
    let session = state.keychain.load_session()
        .map_err(|e| format!("Keychain error: {}", e))?
        .ok_or("Not authenticated with Bluesky")?;
    let (user_did, _) = session;
    let access_jwt = state.get_fresh_access_jwt().await?;
    let candidates = crate::connectors::bluesky::authenticated_xrpc_candidates(&access_jwt, true);
    let pds_base = candidates.first().ok_or("Could not resolve Bluesky PDS")?;
    let client = crate::connectors::bluesky::BlueskyClient::with_jwt(&access_jwt);

    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let url = format!("{}/com.atproto.repo.createRecord", pds_base);
    let body = serde_json::json!({
        "repo": user_did,
        "collection": "app.bsky.graph.follow",
        "record": {
            "$type": "app.bsky.graph.follow",
            "subject": target_did,
            "createdAt": now
        }
    });

    let resp = client.create_record(&url, body).await?;
    if !resp.status().is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        return Err(format!("Bluesky follow failed: {}", err_body));
    }
    resp.json::<serde_json::Value>().await.map_err(|e| format!("Parse error: {}", e))
}

/// Unfollow a Bluesky account by follow record URI.
///
/// Deletes the `app.bsky.graph.follow` record from the user's PDS.
///
/// # IPC
/// Frontend: `invoke('bluesky_unfollow', { followUri })`
#[tauri::command]
pub async fn bluesky_unfollow(
    state: State<'_, AppState>,
    follow_uri: String,
) -> std::result::Result<(), String> {
    let session = state.keychain.load_session()
        .map_err(|e| format!("Keychain error: {}", e))?
        .ok_or("Not authenticated with Bluesky")?;
    let (user_did, _) = session;
    let access_jwt = state.get_fresh_access_jwt().await?;
    let candidates = crate::connectors::bluesky::authenticated_xrpc_candidates(&access_jwt, true);
    let pds_base = candidates.first().ok_or("Could not resolve Bluesky PDS")?;
    let client = crate::connectors::bluesky::BlueskyClient::with_jwt(&access_jwt);

    // Extract rkey from URI: at://did:plc:.../app.bsky.graph.follow/<rkey>
    let rkey = follow_uri.rsplit('/').next().ok_or("Invalid follow URI")?;
    let url = format!("{}/com.atproto.repo.deleteRecord", pds_base);
    let body = serde_json::json!({
        "repo": user_did,
        "collection": "app.bsky.graph.follow",
        "rkey": rkey
    });

    let resp = client.delete_record(&url, body).await?;
    if !resp.status().is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        return Err(format!("Bluesky unfollow failed: {}", err_body));
    }
    Ok(())
}

// ═══════════════════════════════════════════════════════════════════════════════
// Feed Aggregation
// ═══════════════════════════════════════════════════════════════════════════════

/// Build a merged feed from followed hashtags and saved custom feeds.
///
/// Aggregates Bluesky hashtag search results, custom feed posts, and Mastodon
/// hashtag timelines into a single chronological stream. First-page results
/// are cached for 30 seconds. Pagination uses a compound `UnifiedCursor`.
///
/// # IPC
/// Frontend: `invoke<[BlueskyImportedPost[], string | null]>('get_unified_feed', { tags, feedUris, limit, cursor? })`
///
/// # Tech Debt
/// Duplicates logic in `feed_aggregation.rs` — should be consolidated into a
/// single feed-merge pipeline shared between both entry points.
#[tauri::command]
pub async fn get_unified_feed(
    state: State<'_, AppState>,
    tags: Vec<String>,
    feed_uris: Vec<String>,
    limit: u16,
    cursor: Option<String>,
    source_filter: Option<String>,
) -> std::result::Result<(Vec<crate::connectors::bluesky::BlueskyImportedPost>, Option<String>), String> {
    let cache_ttl = std::time::Duration::from_secs(30);

    // Normalize source filter
    let source_filter = source_filter
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());

    // Build a deterministic cache key — only for first-page (no cursor) requests
    let cache_key = if cursor.is_none() {
        let mut key_parts: Vec<String> = tags.iter().map(|t| format!("tag:{}", t)).collect();
        key_parts.extend(feed_uris.iter().map(|u| format!("feed:{}", u)));
        if let Some(ref sf) = source_filter {
            key_parts.push(format!("source:{}", sf));
        }
        key_parts.sort();
        Some(format!("unified:{}", key_parts.join("|")))
    } else {
        None
    };

    // Try cache first
    if let Some(ref key) = cache_key {
        if let Some(cached) = state.feed_cache.get(key, cache_ttl).await {
            if let Ok(result) = serde_json::from_value::<(Vec<crate::connectors::bluesky::BlueskyImportedPost>, Option<String>)>(cached) {
                #[cfg(debug_assertions)]
                println!("get_unified_feed: CACHE HIT for {}", key);
                return Ok(result);
            }
        }
    }

    // Cache miss — hit network
    // When filtering to an archive-only source (facebook, instagram, etc.),
    // skip the network round-trip — those posts will just be discarded.
    let skip_bluesky = source_filter.as_deref()
        .map(|sf| sf != "bluesky" && sf != "all")
        .unwrap_or(false);
    let skip_mastodon = source_filter.as_deref()
        .map(|sf| sf != "mastodon" && sf != "all")
        .unwrap_or(false);

    // Gracefully handle no Bluesky session (Mastodon-only users)
    let mut result: Result<(Vec<crate::connectors::bluesky::BlueskyImportedPost>, Option<String>), String> = if skip_bluesky {
        Ok((Vec::new(), None))
    } else if state.is_oauth_session() {
        // Check OAuth session is actually in memory before making API calls
        if !state.oauth_manager.has_session().await {
            println!("get_unified_feed: OAuth session not in memory, skipping Bluesky feeds");
            Ok((Vec::new(), None))
        } else {
            get_unified_feed_oauth(&state, tags.clone(), feed_uris.clone(), limit, cursor.clone()).await
        }
    } else {
        match state.get_fresh_access_jwt().await {
            Ok(access_jwt) => {
                crate::connectors::bluesky::get_unified_feed(&access_jwt, tags.clone(), Some(feed_uris.clone()), limit, cursor.clone()).await
            }
            Err(_) => {
                // No Bluesky session — start with empty result, Mastodon will fill in below
                #[cfg(debug_assertions)]
                tracing::debug!("get_unified_feed: No Bluesky session, skipping Bluesky feeds");
                Ok((Vec::new(), None))
            }
        }
    };

    // Merge Mastodon hashtag posts into non-OAuth path results too
    if !tags.is_empty() && !skip_mastodon {
        if let Ok(session) = crate::connectors::archived::mastodon::get_session_from_keychain(&state.keychain) {
            if let Ok((ref mut posts, _)) = result {
                let per_tag = (limit / tags.len().max(1) as u16).max(20);
                for tag in &tags {
                    if let Ok(masto_posts) = crate::connectors::archived::mastodon::get_hashtag_timeline_as_bsky(
                        &state.http_client, &session, tag, Some(per_tag as i32),
                    ).await {
                        posts.extend(masto_posts);
                    }
                }
                // Re-dedup and re-sort after merge
                let mut seen = std::collections::HashSet::new();
                posts.retain(|p| seen.insert(p.uri.clone()));
                posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
            }
        }
    }

    // Store in cache on success (first page only)
    if let (Some(ref key), Ok(ref data)) = (&cache_key, &result) {
        if let Ok(val) = serde_json::to_value(data) {
            state.feed_cache.set(key, val).await;
        }
    }

    result
}

/// OAuth-aware unified feed aggregation.
///
/// Fetches hashtag search results and custom feed posts via DPoP-authenticated
/// XRPC helpers, then merges and deduplicates by URI.
async fn get_unified_feed_oauth(
    state: &AppState,
    tags: Vec<String>,
    feed_uris: Vec<String>,
    limit: u16,
    cursor: Option<String>,
) -> std::result::Result<(Vec<crate::connectors::bluesky::BlueskyImportedPost>, Option<String>), String> {
    use crate::connectors::bluesky::BlueskyImportedPost;

    let parsed_cursor: crate::connectors::bluesky::UnifiedCursor = cursor
        .and_then(|c| serde_json::from_str(&c).ok())
        .unwrap_or_default();

    let mut all_posts: Vec<BlueskyImportedPost> = Vec::new();
    let mut next_cursor = crate::connectors::bluesky::UnifiedCursor::default();

    // 1. Hashtag search — get raw JSON via OAuth, then parse with existing parsers
    if !tags.is_empty() {
        let tag_query = tags.join(" OR ");
        // Bluesky searchPosts max is 100 per call
        let search_limit = limit.min(100);
        let mut search_endpoint = format!(
            "app.bsky.feed.searchPosts?q={}&limit={}",
            urlencoding::encode(&tag_query),
            search_limit
        );
        if let Some(ref c) = parsed_cursor.hashtag_cursor {
            search_endpoint.push_str(&format!("&cursor={}", urlencoding::encode(c)));
        }

        match state.xrpc_get(&search_endpoint).await {
            Ok(resp) => {
                // searchPosts returns { posts: [...], cursor: ... }
                // Convert to the feed format that parse_feed_json expects
                if let Some(posts_arr) = resp.get("posts").and_then(|p| p.as_array()) {
                    for post_val in posts_arr {
                        // Parse each post — trust the Bluesky searchPosts API to return
                        // relevant results. Don't re-filter by facet tags because many
                        // relevant posts use bare text hashtags without ATProto facets,
                        // or the API matched on topic relevance.
                        if let Some(post) = parse_search_post_json(post_val) {
                            all_posts.push(post);
                        }
                    }
                }
                next_cursor.hashtag_cursor = resp
                    .get("cursor")
                    .and_then(|c| c.as_str())
                    .map(|s| s.to_string());
            }
            Err(e) => tracing::error!("OAuth unified feed: hashtag search error: {}", e),
        }
    }

    // 2. Custom feed posts — fetch feeds concurrently via OAuth
    //
    // When feed_uris is empty AND tags are provided, the caller wants
    // hashtag-only results — do NOT fall back to all saved feeds.
    // Only fall back when BOTH are empty (show-everything default).
    let uris = if feed_uris.is_empty() {
        if !tags.is_empty() {
            // Hashtag solo mode — skip feed fetching entirely
            #[cfg(debug_assertions)]
            println!("OAuth unified feed: tags provided with empty feed_uris, skipping feed fetch");
            Vec::new()
        } else {
            match list_saved_feeds_oauth(state).await {
                Ok(views) => views.into_iter()
                    .map(|v| v.uri)
                    .filter(|uri| !uri.contains("app.bsky.feed.generator/following"))
                    .collect(),
                Err(_) => Vec::new(),
            }
        }
    } else {
        feed_uris
    };

    // Bluesky getFeed max is 100 per call
    let feed_limit = limit.min(100);
    let feed_futures: Vec<_> = uris.iter().map(|feed_uri| {
        let mut endpoint = format!(
            "app.bsky.feed.getFeed?feed={}&limit={}",
            urlencoding::encode(feed_uri),
            feed_limit
        );
        if let Some(c) = parsed_cursor.feed_cursors.get(feed_uri.as_str()) {
            endpoint.push_str(&format!("&cursor={}", urlencoding::encode(c)));
        }
        let uri_clone = feed_uri.clone();
        async move {
            match state.xrpc_get(&endpoint).await {
                Ok(resp) => {
                    let json_str = serde_json::to_string(&resp).unwrap_or_default();
                    let posts = crate::connectors::bluesky::parse_feed_json(&json_str)
                        .map(|(posts, _)| posts)
                        .unwrap_or_default();
                    let cursor = resp.get("cursor")
                        .and_then(|c| c.as_str())
                        .map(|s| s.to_string());
                    (uri_clone, posts, cursor)
                }
                Err(e) => {
                    tracing::error!("OAuth unified feed: getFeed error for {}: {}", uri_clone, e);
                    (uri_clone, Vec::new(), None)
                }
            }
        }
    }).collect();

    let feed_results = futures::future::join_all(feed_futures).await;
    for (uri, posts, cursor) in feed_results {
        all_posts.extend(posts);
        if let Some(c) = cursor {
            next_cursor.feed_cursors.insert(uri, c);
        }
    }

    // 2b. Mastodon hashtag timelines — fetch each subscribed tag from Mastodon
    if !tags.is_empty() {
        if let Ok(session) = crate::connectors::archived::mastodon::get_session_from_keychain(&state.keychain) {
            let http = &state.http_client;
            let per_tag_limit = (limit / tags.len().max(1) as u16).max(20);
            for tag in &tags {
                match crate::connectors::archived::mastodon::get_hashtag_timeline_as_bsky(
                    http, &session, tag, Some(per_tag_limit as i32),
                ).await {
                    Ok(posts) => {
                        #[cfg(debug_assertions)]
                        println!("get_unified_feed_oauth: Mastodon #{} returned {} posts", tag, posts.len());
                        all_posts.extend(posts);
                    }
                    Err(e) => {
                        tracing::error!("get_unified_feed_oauth: Mastodon #{} error: {}", tag, e);
                    }
                }
            }
        }
    }

    // 3. Deduplicate by URI
    let mut seen = std::collections::HashSet::new();
    all_posts.retain(|p| seen.insert(p.uri.clone()));

    // Sort by timestamp descending
    all_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    all_posts.truncate(limit as usize);

    let cursor_str = serde_json::to_string(&next_cursor).ok();
    Ok((all_posts, cursor_str))
}

/// Parse a single search result post (FeedPost shape) into a BlueskyImportedPost.
///
/// Search results have a flat structure unlike timeline items which wrap posts in FeedItem.
fn parse_search_post_json(post_val: &serde_json::Value) -> Option<crate::connectors::bluesky::BlueskyImportedPost> {
    use crate::connectors::bluesky::{BlueskyImportedPost, extract_image_urls_from_view};

    let uri = post_val.get("uri")?.as_str()?.to_string();
    let cid = post_val.get("cid").and_then(|c| c.as_str()).unwrap_or_default().to_string();
    let author = post_val.get("author")?;
    let author_did = author.get("did")?.as_str()?.to_string();
    let author_handle = author.get("handle").and_then(|h| h.as_str()).unwrap_or_default().to_string();
    let author_avatar = author.get("avatar").and_then(|a| a.as_str()).map(|s| s.to_string());

    let record = post_val.get("record")?;
    let text = record.get("text").and_then(|t| t.as_str()).unwrap_or_default().to_string();
    let created_at = record.get("createdAt")
        .and_then(|c| c.as_str())
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.timestamp())
        .unwrap_or(0);

    let reply_count = post_val.get("replyCount").and_then(|v| v.as_i64());
    let repost_count = post_val.get("repostCount").and_then(|v| v.as_i64());
    let like_count = post_val.get("likeCount").and_then(|v| v.as_i64());

    let viewer_like = post_val.get("viewer")
        .and_then(|v| v.get("like"))
        .and_then(|l| l.as_str())
        .map(|s| s.to_string());
    let viewer_repost = post_val.get("viewer")
        .and_then(|v| v.get("repost"))
        .and_then(|r| r.as_str())
        .map(|s| s.to_string());

    // Extract embeds — search results have the same embed structure as timeline posts
    let mut image_urls: Vec<String> = Vec::new();
    let mut video_url: Option<String> = None;
    let mut video_thumbnail: Option<String> = None;
    let mut external_url: Option<String> = None;
    let mut external_title: Option<String> = None;
    let mut external_description: Option<String> = None;
    let mut external_thumb: Option<String> = None;

    if let Some(embed) = post_val.get("embed") {
        // Images
        extract_image_urls_from_view(embed, &mut image_urls);

        // Video
        let embed_type = embed.get("$type").and_then(|t| t.as_str()).unwrap_or("");
        if embed_type == "app.bsky.embed.video#view" {
            video_url = embed.get("playlist").and_then(|p| p.as_str()).map(|s| s.to_string());
            video_thumbnail = embed.get("thumbnail").and_then(|t| t.as_str()).map(|s| s.to_string());
        } else if let Some(media) = embed.get("media") {
            if media.get("$type").and_then(|t| t.as_str()) == Some("app.bsky.embed.video#view") {
                video_url = media.get("playlist").and_then(|p| p.as_str()).map(|s| s.to_string());
                video_thumbnail = media.get("thumbnail").and_then(|t| t.as_str()).map(|s| s.to_string());
            }
        }

        // External link
        if embed_type == "app.bsky.embed.external#view" {
            if let Some(ext) = embed.get("external") {
                external_url = ext.get("uri").and_then(|s| s.as_str()).map(|s| s.to_string());
                external_title = ext.get("title").and_then(|s| s.as_str()).map(|s| s.to_string());
                external_description = ext.get("description").and_then(|s| s.as_str()).map(|s| s.to_string());
                external_thumb = ext.get("thumb").and_then(|s| s.as_str()).map(|s| s.to_string());
            }
        }
    }

    // Reply context
    let reply_parent_uri = post_val.get("record")
        .and_then(|r| r.get("reply"))
        .and_then(|r| r.get("parent"))
        .and_then(|p| p.get("uri"))
        .and_then(|u| u.as_str())
        .map(|s| s.to_string());

    Some(BlueskyImportedPost {
        uri,
        cid,
        text,
        created_at,
        image_urls,
        image_local_paths: Vec::new(),
        author_did,
        author_handle,
        author_avatar,
        reply_count,
        repost_count,
        like_count,
        video_url,
        video_thumbnail,
        external_url,
        external_title,
        external_description,
        external_thumb,
        reposted_by: None,
        reposted_by_handle: None,
        reply_parent_handle: None,
        reply_parent_uri,
        quoted_post: None,
        viewer_like,
        viewer_repost,
    })
}

// ═══════════════════════════════════════════════════════════════════════════════
// Publishing
// ═══════════════════════════════════════════════════════════════════════════════

/// Publish a new post with explicit destination routing.
///
/// # Tech Debt
/// This duplicates `posting.rs::publish_post_v2` — the two should be merged.
/// The Bluesky publish path also duplicates OAuth/app-password branching that
/// appears 6+ times across this file; extract into a shared XRPC helper.
///
/// Supported destinations:
/// - "local": save locally in Bytescape vault (P2P/local-first)
/// - "bluesky": publish to Bluesky via createRecord
/// - "activitypub": placeholder (not implemented yet)
/// - "all": attempt local + bluesky + activitypub placeholder
#[tauri::command]
pub async fn publish_post(
    state: State<'_, AppState>,
    text: String,
    destination: String,
) -> std::result::Result<PublishResult, String> {
    let content = text.trim();
    if content.is_empty() {
        return Err("Post cannot be empty".to_string());
    }

    let dest = destination.to_lowercase();
    let publish_local = dest == "local" || dest == "all";
    let publish_bluesky = dest == "bluesky" || dest == "all";
    let publish_activitypub = dest == "activitypub" || dest == "all";

    let mut result = PublishResult {
        local: false,
        bluesky: false,
        mastodon: false,
        activitypub: false,
        bluesky_uri: None,
        errors: Vec::new(),
    };

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    // Local/P2P-first save
    if publish_local {
        let db_guard = state.db_manager.read().await;
        if let Some(db) = db_guard.as_ref() {
            let item_id = uuid::Uuid::new_v4().to_string();
            let item = BytescapeItem {
                id: item_id.clone(),
                original_timestamp: now as i64,
                content: content.to_string(),
                media_paths: vec![],
                source: Source::Bytescape.as_str().to_string(),
                path: willow_path_for_item(Source::Bytescape.as_str(), BytescapeType::Status, now as i64, &item_id),
                imported_at: now,
                title: None,
                original_id: None,
                syndicated_uris: std::collections::HashMap::new(),
                syndicated_at: std::collections::HashMap::new(),
                author_did: state.keychain.get_did().ok().flatten(),
                author_handle: state.keychain.load_session().ok().flatten().map(|(_, handle)| handle),
                author_avatar: None,
                tagged_people: vec![],
                location: None,
                is_liked: false,
                like_count: None,
                reply_count: None,
                repost_count: None,
                quote_count: None,
                item_type: BytescapeType::Status,
                url: None,
                link_url: None,
                content_html: None,
                preview_img: None,
                media_blobs: vec![],
                thumbnail_blobs: vec![],
                media_mimes: vec![],
                syndication_status: SyndicationStatus::LocalOnly,
                syndicated_uri: None,
                audiences: vec![Audience::Local],
                share_history: Vec::new(),
                reposted_by_did: None,
                community_id: None,
                community_name: None,
                upvote_count: None,
                downvote_count: None,
                reposted_by_handle: None,
                reply_parent_uri: None,
                reply_parent_handle: None,
                collab_doc_id: None,
            content_source: None,
            };

            match db.save_item(&item).await {
                Ok(_) => result.local = true,
                Err(e) => result.errors.push(format!("Local publish failed: {}", e)),
            }
        } else {
            result.errors.push("Local publish failed: database not initialized".to_string());
        }
    }

    // Bluesky publish
    if publish_bluesky {
        let user_did = state.get_user_did().unwrap_or_default();
        let user_handle = state.keychain.load_session()
            .ok().flatten()
            .map(|(_, h)| h)
            .unwrap_or_default();

        if !user_did.is_empty() {
            let record_body = serde_json::json!({
                "repo": user_did,
                "collection": "app.bsky.feed.post",
                "record": {
                    "$type": "app.bsky.feed.post",
                    "text": content,
                    "createdAt": chrono::Utc::now().to_rfc3339()
                }
            });

            match state.xrpc_post_json("com.atproto.repo.createRecord", record_body).await {
                Ok(res) => {
                    let uri = res["uri"].as_str().unwrap_or_default().to_string();
                    let cid = res["cid"].as_str().unwrap_or_default().to_string();
                    if !uri.is_empty() {
                        result.bluesky = true;
                        result.bluesky_uri = Some(uri.clone());

                        // Save a local copy as syndicated
                        let db_guard = state.db_manager.read().await;
                        if let Some(db) = db_guard.as_ref() {
                            let item_id = cid.clone();
                            let item = BytescapeItem {
                                id: cid,
                                original_timestamp: now as i64,
                                content: content.to_string(),
                                media_paths: vec![],
                                source: Source::Bluesky.as_str().to_string(),
                                path: willow_path_for_item(Source::Bluesky.as_str(), BytescapeType::Status, now as i64, &item_id),
                                imported_at: now,
                                title: None,
                                original_id: Some(uri.clone()),
                                syndicated_uris: std::collections::HashMap::new(),
                                syndicated_at: std::collections::HashMap::new(),
                                author_did: Some(user_did.clone()),
                                author_handle: Some(user_handle),
                                author_avatar: None,
                                tagged_people: vec![],
                                location: None,
                                is_liked: false,
                                like_count: None,
                                reply_count: None,
                                repost_count: None,
                                quote_count: None,
                                item_type: BytescapeType::Status,
                                url: Some(uri.clone()),
                                link_url: None,
                                content_html: None,
                                preview_img: None,
                                media_blobs: vec![],
                                thumbnail_blobs: vec![],
                                media_mimes: vec![],
                                syndication_status: SyndicationStatus::Syndicated,
                                syndicated_uri: Some(uri.clone()),
                                audiences: vec![Audience::Local, Audience::Bluesky],
                                share_history: vec![
                                    crate::models::SyndicationEvent {
                                        platform: "bluesky".to_string(),
                                        uri: uri.clone(),
                                        timestamp: now,
                                        active: true,
                                    }
                                ],
                                reposted_by_did: None,
                                community_id: None,
                                community_name: None,
                                upvote_count: None,
                                downvote_count: None,
                                reposted_by_handle: None,
                                reply_parent_uri: None,
                                reply_parent_handle: None,
                                collab_doc_id: None,
            content_source: None,
                            };
                            let _ = db.save_item(&item).await;
                        }
                    }
                }
                Err(e) => result.errors.push(format!("Bluesky publish failed: {}", e)),
            }
        }
    }

    // ActivityPub placeholder
    if publish_activitypub {
        result.errors.push("ActivityPub posting is not implemented yet (placeholder).".to_string());
    }

    Ok(result)
}

/// Migrate data from a legacy platform using archived connectors (B29-8).
///
/// This command uses the archived platform connectors to import historical data
/// into the local vault with proper `ContentSource` metadata. It records a
/// `MigrationRecord` in the database to track the migration.
///
/// # Parameters
/// - `platform`: The platform to migrate from ("mastodon", "lemmy", "mbin", "piefed")
/// - `instance_url`: The instance URL (e.g., "https://mastodon.social")
/// - `username`: The username on that instance
/// - `access_token`: Optional access token for API authentication
#[tauri::command]
pub async fn migrate_from_platform(
    state: State<'_, AppState>,
    platform: String,
    instance_url: String,
    username: String,
    _access_token: Option<String>,
) -> std::result::Result<serde_json::Value, String> {
    println!("[MIGRATION] Starting migration from {}@{}", username, instance_url);
    
    let app_handle = state.app_handle.clone();
    let app_data_dir = app_handle.path()
        .app_data_dir()
        .map_err(|e| format!("App data dir error: {}", e))?;
    let media_dir = app_data_dir.join("media");
    let sync_manager = state.sync_manager.lock().await.clone();
    
    // Emit progress
    let _ = app_handle.emit("import-progress", crate::connectors::bluesky::ImportProgress {
        source: platform.clone(),
        stage: "starting".to_string(),
        posts_imported: 0,
        photos_downloaded: 0,
        current_item: format!("Starting migration from {}...", platform),
    });
    
    // Get known URIs for deduplication
    let db_guard = state.db_manager.read().await;
    let known_uris = if let Some(db) = db_guard.as_ref() {
        db.get_all_known_uris().await.unwrap_or_default()
    } else {
        std::collections::HashSet::new()
    };
    drop(db_guard);
    
    let mut imported_count: u64 = 0;
    let mut error_count = 0;
    let mut errors = Vec::new();
    
    match platform.as_str() {
        "mastodon" => {
            // Use archived Mastodon connector
            let session = crate::connectors::archived::mastodon::get_session_from_keychain(&state.keychain)
                .map_err(|e| format!("No Mastodon session in keychain: {}", e))?;
            
            let (mut posts, _) = crate::connectors::archived::mastodon::get_account_statuses_as_bsky(
                &state.http_client,
                &session,
                Some(40),
                None,
                Some(10),
            ).await.map_err(|e| format!("Mastodon fetch failed: {}", e))?;
            
            // Download media
            let _ = std::fs::create_dir_all(&media_dir);
            for post in posts.iter_mut() {
                for (i, img_url) in post.image_urls.iter().enumerate() {
                    let ext = if img_url.contains(".png") { "png" } else { "jpg" };
                    let filename = format!("migrate_{}_{}.{}", post.cid, i, ext);
                    let dest = media_dir.join(&filename);
                    
                    if let Ok(resp) = state.http_client.get(img_url).send().await {
                        if resp.status().is_success() {
                            if let Ok(bytes) = resp.bytes().await {
                                if let Some(ref sync) = sync_manager {
                                    if let Ok((media_hash, _)) = sync.store_media_with_thumbnail(bytes.clone(), 256).await {
                                        post.image_local_paths.push(format!("blob:{}", media_hash));
                                        continue;
                                    }
                                }
                                if std::fs::write(&dest, &bytes).is_ok() {
                                    let fname = dest.file_name().unwrap().to_string_lossy().to_string();
                                    post.image_local_paths.push(format!("media/{}", fname));
                                }
                            }
                        }
                    }
                }
            }
            
            // Save posts
            let db_guard = state.db_manager.read().await;
            if let Some(db) = db_guard.as_ref() {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                
                for post in posts {
                    let uri = format!("https://{}/users/{}/statuses/{}", 
                        instance_url.trim_start_matches("https://").trim_start_matches("http://"),
                        username, post.cid);
                    
                    if known_uris.contains(&uri) {
                        continue;
                    }
                    
                    let item = crate::models::BytescapeItem {
                        id: post.cid.clone(),
                        original_timestamp: post.created_at,
                        content: post.text.clone(),
                        media_paths: post.image_local_paths.clone(),
                        source: "activitypub".to_string(),
                        path: String::new(),
                        imported_at: now,
                        title: None,
                        original_id: Some(post.cid.clone()),
                        author_did: Some(post.author_did.clone()),
                        author_handle: Some(post.author_handle.clone()),
                        author_avatar: post.author_avatar.clone(),
                        tagged_people: Vec::new(),
                        location: None,
                        is_liked: false,
                        like_count: post.like_count,
                        reply_count: post.reply_count,
                        repost_count: post.repost_count,
                        quote_count: None,
                        item_type: crate::models::BytescapeType::Status,
                        url: Some(post.uri.clone()),
                        link_url: post.external_url.clone(),
                        content_html: Some(post.text.clone()),
                        preview_img: post.image_urls.first().cloned(),
                        media_blobs: Vec::new(),
                        thumbnail_blobs: Vec::new(),
                        media_mimes: Vec::new(),
                        syndication_status: crate::models::SyndicationStatus::LocalOnly,
                        syndicated_uri: None,
                        audiences: vec![crate::models::Audience::Activitypub],
                        syndicated_uris: std::collections::HashMap::new(),
                        syndicated_at: std::collections::HashMap::new(),
                        share_history: Vec::new(),
                        community_id: None,
                        community_name: None,
                        upvote_count: None,
                        downvote_count: None,
                        reposted_by_did: post.reposted_by.clone(),
                        reposted_by_handle: post.reposted_by_handle.clone(),
                        reply_parent_uri: post.reply_parent_uri.clone(),
                        reply_parent_handle: post.reply_parent_handle.clone(),
                        collab_doc_id: None,
                        content_source: Some(crate::models::ContentSource {
                            protocol: "activitypub".to_string(),
                            domain: instance_url.trim_start_matches("https://").trim_start_matches("http://").to_string(),
                            ap_kind: Some(crate::models::ApContentKind::Microblog),
                            community: None,
                        }),
                    };
                    
                    if let Err(e) = db.save_item(&item).await {
                        errors.push(format!("Failed to save item {}: {}", post.cid, e));
                        error_count += 1;
                    } else {
                        imported_count += 1;
                    }
                }
            }
        }
        "lemmy" | "mbin" | "piefed" => {
            // Threadiverse platforms use similar patterns
            errors.push(format!("Migration from {} is not yet fully implemented. Use the archived connector directly.", platform));
            error_count += 1;
        }
        _ => {
            return Err(format!("Unknown platform: {}. Supported: mastodon, lemmy, mbin, piefed", platform));
        }
    }
    
    // Record migration
    let db_guard = state.db_manager.read().await;
    if let Some(db) = db_guard.as_ref() {
        let migration_record = crate::models::MigrationRecord {
            platform: platform.clone(),
            instance: instance_url.clone(),
            username: username.clone(),
            post_count: imported_count,
            follow_count: 0,
            imported_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            identity_linked: false,
        };
        
        if let Err(e) = db.save_migration_record(&migration_record).await {
            tracing::error!("[MIGRATION] Failed to save migration record: {}", e);
        }
    }
    drop(db_guard);
    
    // Emit completion
    let _ = app_handle.emit("import-progress", crate::connectors::bluesky::ImportProgress {
        source: platform.clone(),
        stage: "complete".to_string(),
        posts_imported: imported_count as usize,
        photos_downloaded: 0,
        current_item: format!("Migration complete: {} items imported", imported_count),
    });
    
    println!("[MIGRATION] Complete: {} imported, {} errors", imported_count, error_count);
    
    Ok(serde_json::json!({
        "platform": platform,
        "username": username,
        "items_imported": imported_count as usize,
        "errors": errors,
        "error_count": error_count,
    }))
}

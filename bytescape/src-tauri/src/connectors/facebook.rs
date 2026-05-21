use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

use crate::sync::SyncManager;
// Structured logging (B30-6)
use tracing;

// =============================================================
// Facebook Export JSON Schema Structs
// =============================================================

/// A single post from `posts/your_posts_1.json`
/// Facebook exports posts as either a flat array `[...]` or wrapped in `{"status_updates": [...]}`
/// Supports both old DYI format and new Accounts Center export format.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FacebookPost {
    #[serde(default)]
    pub timestamp: i64,
    #[serde(default)]
    pub data: Vec<FacebookPostData>,
    #[serde(default)]
    pub attachments: Vec<FacebookAttachmentGroup>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub tags: Option<Vec<FacebookTag>>,
    /// Newer exports may use creation_timestamp instead
    #[serde(default, alias = "creation_timestamp")]
    pub created_timestamp: Option<i64>,
    /// Newer Meta Accounts Center exports use string_map_data for text content
    #[serde(default)]
    pub string_map_data: Option<serde_json::Value>,
    /// Some exports include a "backdate_timestamp"
    #[serde(default)]
    pub backdate_timestamp: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FacebookPostData {
    pub post: Option<String>,
    pub update_timestamp: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FacebookAttachmentGroup {
    #[serde(default)]
    pub data: Vec<FacebookAttachment>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FacebookAttachment {
    pub media: Option<FacebookMedia>,
    pub external_context: Option<FacebookExternalContext>,
    pub place: Option<FacebookPlace>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FacebookMedia {
    pub uri: Option<String>,
    pub creation_timestamp: Option<i64>,
    pub title: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FacebookExternalContext {
    pub url: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FacebookPlace {
    pub name: Option<String>,
    pub coordinate: Option<FacebookCoordinate>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FacebookCoordinate {
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FacebookTag {
    pub name: Option<String>,
}

/// Wrapper for old-format Facebook exports (pre-~2019)
/// Posts wrapped in `{"status_updates": [...]}`
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FacebookPostsWrapper {
    #[serde(default)]
    pub status_updates: Option<Vec<FacebookPost>>,
    /// Newer Meta exports sometimes use different key names
    #[serde(default, alias = "your_posts_1", alias = "your_posts")]
    pub posts: Option<Vec<FacebookPost>>,
}

/// Off-Facebook Activity (surveillance data)
/// Found in `apps_and_websites_off_of_facebook/your_off-facebook_activity.json`
/// or `ads_and_businesses/your_off-facebook_activity/*.json`
#[derive(Debug, Deserialize, Clone)]
pub struct OffFacebookActivityFile {
    #[serde(alias = "off_facebook_activity_v2")]
    #[serde(alias = "off_facebook_activity")]
    pub off_facebook_activity: Option<Vec<OffFacebookActivity>>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct OffFacebookActivity {
    pub name: String,
    #[serde(default)]
    pub events: Vec<OffFacebookEvent>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct OffFacebookEvent {
    pub id: Option<i64>,
    #[serde(rename = "type")]
    pub event_type: Option<String>,
    pub timestamp: Option<i64>,
}

// =============================================================
// Parse Result Types (sent to frontend)
// =============================================================

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ParseProgress {
    pub stage: String,
    pub posts_found: usize,
    pub photos_found: usize,
    pub videos_found: usize,
    pub trackers_found: usize,
    pub current_file: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TrackerEntry {
    pub name: String,
    pub event_count: usize,
    pub event_types: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ParseResult {
    pub posts: Vec<ParsedPost>,
    pub trackers: Vec<TrackerEntry>,
    pub total_photos: usize,
    pub total_videos: usize,
    pub total_tracker_events: usize,
    #[serde(default)]
    pub messages: Vec<crate::models::VaultMessage>,
    #[serde(default)]
    pub source: String,
}

/// A cleaned-up post ready for display/storage
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ParsedPost {
    pub timestamp: i64,
    pub content: String,
    pub media_uris: Vec<String>,        // original URIs within the ZIP
    pub media_local_paths: Vec<String>, // extracted local file paths
    pub title: Option<String>,
    #[serde(default)]
    pub author_name: Option<String>,
    #[serde(default)]
    pub action_type: Option<String>,
    #[serde(default)]
    pub tagged_people: Vec<String>,
    #[serde(default)]
    pub location: Option<crate::models::PostLocation>,
}

// =============================================================
// Parser Implementation
// =============================================================

/// Decode Facebook's broken UTF-8 encoding.
/// Facebook exports encode non-ASCII text as escaped UTF-8 byte sequences,
/// e.g. "café" becomes "\u00c3\u00a9" (each UTF-8 byte as a \u00XX escape).
/// This function detects and fixes that encoding.
pub fn decode_facebook_text(text: &str) -> String {
    // Check if the string contains the characteristic \u00XX pattern
    // by looking for bytes in the 0x80-0xFF range (high bytes from UTF-8)
    let bytes: Vec<u8> = text
        .chars()
        .map(|c| c as u32)
        .filter(|&c| c < 256)
        .map(|c| c as u8)
        .collect();

    if bytes.len() == text.len() {
        // All chars fit in a single byte — try re-interpreting as UTF-8
        if let Ok(decoded) = String::from_utf8(bytes.clone()) {
            if decoded != text && !decoded.is_ascii() {
                return decoded;
            }
        }
    }

    text.to_string()
}

/// Check if a file path within a Facebook export ZIP is known non-post data.
/// Returns true if this file should be EXCLUDED from post parsing.
pub fn is_excluded_path(lower_name: &str) -> bool {
    // Categories of non-post data in Facebook exports
    let excluded_segments = [
        // Messages / conversations
        "messages/",
        "/inbox/",
        "/archived_threads/",
        "/filtered_threads/",
        "/message_requests/",
        // Friends / connections
        "friends/",
        "friends_and_followers/",
        "friend_requests",
        "rejected_friend_requests",
        "removed_friends",
        // Account lifecycle (deactivated/reactivated etc.)
        "account_status",
        "account_activity",
        // Comments and reactions on OTHER people's content
        "comments_and_reactions/",
        "likes_and_reactions/",
        // Security and login
        "security_and_login",
        "login_and_security",
        "logins_and_logouts",
        "active_sessions",
        "recognized_devices",
        "account_access",
        "login_protection",
        // Search history
        "search/",
        "search_history",
        // Notifications
        "notifications/",
        // Ads, apps, off-facebook (already handled, but belt-and-suspenders)
        "off_facebook",
        "off-facebook",
        "apps_and_websites",
        "advertisers",
        "ads_and_businesses",
        "ads_information",
        // Profile metadata (not posts)
        "profile_information/",
        "personal_information/",
        // Preferences / settings
        "preferences/",
        "settings/",
        // Saved items (bookmarks, not user's own posts)
        "saved_items",
        "collections/",
        // Pages, groups, events, marketplace
        "pages/",
        "groups/",
        "events/",
        "marketplace/",
        // Payments
        "payments/",
        "facebook_payments",
        // Stories (ephemeral, separate from wall)
        "stories/",
        // Location history (GPS logs, not check-in posts)
        "location/",
        "your_places/",
        // Other non-post metadata
        "other_logged_information/",
        "bug_bounty/",
        "fundraisers/",
        "polls/",
        "your_topics/",
        "in_app_messages/",
        // Trash and edits
        "trash",
        "edits_you_made_to_posts",
        // Navigation / index files
        "index.htm",
    ];

    excluded_segments.iter().any(|seg| lower_name.contains(seg))
}

/// Check if a file path looks like it contains actual user posts.
/// More precise than the previous broad matching.
pub fn is_post_file_path(lower_name: &str) -> bool {
    // Must NOT be an excluded path first
    if is_excluded_path(lower_name) {
        return false;
    }

    // Positive patterns for actual post files
    lower_name.contains("your_posts")
        || lower_name.contains("/posts/")
        || lower_name.contains("your_photos")
        || lower_name.contains("timeline.")
        || lower_name.contains("/wall.")
        || lower_name.contains("your_uncategorized_photos")
        || lower_name.contains("your_videos")
        || lower_name.contains("check-ins")
        || lower_name.contains("check_ins")
        || lower_name.contains("status_updates")
        || lower_name.contains("photos_and_videos")
        || lower_name.contains("album")
}

/// Check if post content looks like noise that shouldn't be shown on the wall.
/// Returns true if the post should be FILTERED OUT.
pub fn is_noise_content(content: &str, title: Option<&str>) -> bool {
    let lower_content = content.to_lowercase();
    let combined = if let Some(t) = title {
        format!("{} {}", t.to_lowercase(), lower_content)
    } else {
        lower_content.clone()
    };

    // Account lifecycle events
    let account_noise = [
        "account deactivated",
        "account reactivated",
        "account status change",
        "account status update",
    ];
    if account_noise.iter().any(|n| combined.contains(n)) {
        return true;
    }

    // Content that is ONLY timestamps / "Time:" records (combined status logs)
    // e.g. "Account reactivated Time:Nov 09, 2019 4:34:55 pm Account deactivated Time:Oct 07, 2019 5:01:37 pm"
    if combined.contains("time:") && account_noise.iter().any(|n| combined.contains(n)) {
        return true;
    }

    // Friend connection records
    let friend_noise = [
        "is now friends with",
        "became friends",
        "accepted your friend request",
        "sent you a friend request",
        "friend request",
    ];
    if friend_noise.iter().any(|n| combined.contains(n)) {
        return true;
    }

    // Logged actions that aren't posts
    let action_noise = [
        "logged in",
        "logged out",
        "changed password",
        "added a phone number",
        "removed a phone number",
        "session updated",
        "settings changed",
        "security check",
    ];
    if action_noise.iter().any(|n| combined.contains(n)) {
        return true;
    }

    // Very short content that's just a label (not a real post)
    let label_noise = [
        "account status changes",
        "login activity",
        "security and login",
        "active sessions",
    ];
    if label_noise.iter().any(|n| combined.trim() == *n) {
        return true;
    }

    // Lifecycle / birth noise
    let lifecycle_noise = [
        "born on",
        "lives in",
        "started school",
        "relationship status",
    ];
    if lifecycle_noise.iter().any(|n| combined.contains(n)) {
        return true;
    }

    // Shared a post without extra content
    if combined.trim() == "shared a post" {
        return true;
    }

    // Empty content with no meaningful title
    if content.trim().is_empty() && title.is_none_or(|t| t.trim().is_empty()) {
        return true;
    }

    false
}

/// Detect if a post is a profile or cover photo change, and return an appropriate label.
/// Returns Some("Updated profile picture") or Some("Updated cover photo") if detected.
pub fn detect_photo_change_label(content: &str, title: Option<&str>) -> Option<String> {
    let combined = format!(
        "{} {}",
        title.unwrap_or("").to_lowercase(),
        content.to_lowercase()
    );

    if combined.contains("profile picture")
        || combined.contains("profile photo")
        || combined.contains("updated their profile")
        || combined.contains("updated his profile")
        || combined.contains("updated her profile")
    {
        return Some("Updated profile picture".to_string());
    }

    if combined.contains("cover photo")
        || combined.contains("updated their cover")
        || combined.contains("updated his cover")
        || combined.contains("updated her cover")
    {
        return Some("Updated cover photo".to_string());
    }

    // Header image is sometimes how cover photos are described
    if combined.contains("header image") || combined.contains("header photo") {
        return Some("Updated cover photo".to_string());
    }

    None
}

pub fn parse_facebook_zip(
    zip_path: PathBuf,
    media_dir: PathBuf,
    app_handle: &AppHandle,
    sync_manager: Option<Arc<SyncManager>>,
    rt_handle: tokio::runtime::Handle,
) -> Result<ParseResult, String> {
    let file = std::fs::File::open(&zip_path).map_err(|e| format!("Failed to open ZIP: {}", e))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Failed to read ZIP archive: {}", e))?;

    let mut posts: Vec<ParsedPost> = Vec::new();
    let mut trackers: Vec<TrackerEntry> = Vec::new();
    let mut total_photos: usize = 0;
    let mut total_videos: usize = 0;

    // Ensure media dir exists
    std::fs::create_dir_all(&media_dir)
        .map_err(|e| format!("Failed to create media directory: {}", e))?;

    // Collect all file names and detect the top-level folder prefix
    let file_names: Vec<String> = (0..archive.len())
        .filter_map(|i| archive.by_index(i).ok().map(|f| f.name().to_string()))
        .collect();

    // Detect top-level prefix (e.g. "facebook-username/")
    // Facebook exports wrap everything in a single top-level folder
    let top_prefix = detect_top_level_prefix(&file_names);
    if let Some(ref prefix) = top_prefix {
        println!("facebook: Detected top-level prefix: {}", prefix);
    }
    println!("facebook: ZIP contains {} entries", file_names.len());

    // Build a lookup map of lowercase zip entry names for fuzzy media matching
    let entry_lookup: HashMap<String, String> = file_names
        .iter()
        .map(|n| (n.to_lowercase(), n.clone()))
        .collect();

    // Debug: detect export format (JSON vs HTML)
    let json_count = file_names
        .iter()
        .filter(|n| n.to_lowercase().ends_with(".json"))
        .count();
    let html_count = file_names
        .iter()
        .filter(|n| n.to_lowercase().ends_with(".html") || n.to_lowercase().ends_with(".htm"))
        .count();
    println!(
        "facebook: Found {} JSON files, {} HTML files in archive",
        json_count, html_count
    );

    let is_html_export = json_count == 0 && html_count > 0;

    if is_html_export {
        println!("facebook: HTML format export detected — parsing HTML files");
        // =============================================
        // HTML FORMAT PARSING
        // =============================================
        for file_name in &file_names {
            let lower_name = file_name.to_lowercase();

            let _ = app_handle.emit(
                "parse-progress",
                ParseProgress {
                    stage: "scanning".to_string(),
                    posts_found: posts.len(),
                    photos_found: total_photos,
                    videos_found: total_videos,
                    trackers_found: trackers.len(),
                    current_file: file_name.clone(),
                },
            );

            if !lower_name.ends_with(".html") && !lower_name.ends_with(".htm") {
                continue;
            }

            // Read HTML contents
            let contents = if let Ok(mut entry) = archive.by_name(file_name) {
                let mut buf = String::new();
                if entry.read_to_string(&mut buf).is_ok() {
                    buf
                } else {
                    continue;
                }
            } else {
                continue;
            };

            // Determine file type from path using precise matching
            let is_off_facebook = lower_name.contains("off_facebook")
                || lower_name.contains("off-facebook")
                || lower_name.contains("apps_and_websites")
                || lower_name.contains("your_off-facebook")
                || lower_name.contains("advertisers");

            // Skip files in known non-post directories
            if is_excluded_path(&lower_name) && !is_off_facebook {
                continue;
            }

            let is_posts_file = is_post_file_path(&lower_name);

            if is_posts_file {
                let parsed = parse_html_posts(&contents, file_name, &top_prefix);
                if !parsed.is_empty() {
                    for p in &parsed {
                        for uri in &p.media_uris {
                            let lower_uri = uri.to_lowercase();
                            if lower_uri.ends_with(".jpg")
                                || lower_uri.ends_with(".png")
                                || lower_uri.ends_with(".jpeg")
                                || lower_uri.ends_with(".gif")
                                || lower_uri.ends_with(".webp")
                            {
                                total_photos += 1;
                            } else if lower_uri.ends_with(".mp4")
                                || lower_uri.ends_with(".mov")
                                || lower_uri.ends_with(".avi")
                            {
                                total_videos += 1;
                            }
                        }
                    }
                    println!(
                        "facebook: ✅ Parsed {} posts (HTML) from {}",
                        parsed.len(),
                        file_name
                    );
                    posts.extend(parsed);
                }
            } else if is_off_facebook {
                let tracker_entries = parse_html_trackers(&contents, file_name);
                if !tracker_entries.is_empty() {
                    // Deduplicate: only add trackers we haven't seen across files
                    let mut added = 0usize;
                    for t in tracker_entries {
                        // Merge by name — if we already have this tracker, add to its count
                        if let Some(existing) = trackers.iter_mut().find(|x| x.name == t.name) {
                            existing.event_count =
                                existing.event_count.saturating_add(t.event_count);
                        } else {
                            trackers.push(t);
                            added += 1;
                        }
                    }
                    if added > 0 {
                        println!(
                            "facebook: Added {} new trackers from {} (total: {})",
                            added,
                            file_name,
                            trackers.len()
                        );
                    }
                }
            }
        }

        // If strict path matching found nothing, try ALL HTML files as posts
        if posts.is_empty() {
            println!("facebook: Named path matching found 0 posts, trying ALL HTML files...");
            for file_name in &file_names {
                let lower_name = file_name.to_lowercase();
                if !lower_name.ends_with(".html") && !lower_name.ends_with(".htm") {
                    continue;
                }
                // Skip non-post files using the comprehensive exclusion list
                if is_excluded_path(&lower_name) {
                    continue;
                }

                let contents = if let Ok(mut entry) = archive.by_name(file_name) {
                    let mut buf = String::new();
                    if entry.read_to_string(&mut buf).is_ok() {
                        buf
                    } else {
                        continue;
                    }
                } else {
                    continue;
                };

                let parsed = parse_html_posts(&contents, file_name, &top_prefix);
                if !parsed.is_empty() {
                    for p in &parsed {
                        for uri in &p.media_uris {
                            let lower_uri = uri.to_lowercase();
                            if lower_uri.ends_with(".jpg")
                                || lower_uri.ends_with(".png")
                                || lower_uri.ends_with(".jpeg")
                                || lower_uri.ends_with(".gif")
                                || lower_uri.ends_with(".webp")
                            {
                                total_photos += 1;
                            } else if lower_uri.ends_with(".mp4")
                                || lower_uri.ends_with(".mov")
                                || lower_uri.ends_with(".avi")
                            {
                                total_videos += 1;
                            }
                        }
                    }
                    println!(
                        "facebook: ✅ Parsed {} posts (HTML, broad scan) from {}",
                        parsed.len(),
                        file_name
                    );
                    posts.extend(parsed);
                }
            }
        }
    } else {
        // =============================================
        // JSON FORMAT PARSING (existing logic)
        // =============================================
        for file_name in &file_names {
            // Emit progress
            let _ = app_handle.emit(
                "parse-progress",
                ParseProgress {
                    stage: "scanning".to_string(),
                    posts_found: posts.len(),
                    photos_found: total_photos,
                    videos_found: total_videos,
                    trackers_found: trackers.len(),
                    current_file: file_name.clone(),
                },
            );

            let lower_name = file_name.to_lowercase();

            // Skip non-JSON files
            if !lower_name.ends_with(".json") {
                continue;
            }

            // Read the JSON file contents
            let contents = if let Ok(mut entry) = archive.by_name(file_name) {
                let mut buf = String::new();
                if entry.read_to_string(&mut buf).is_ok() {
                    buf
                } else {
                    continue;
                }
            } else {
                continue;
            };

            // Classify and parse the file
            let is_off_facebook = lower_name.contains("off_facebook_activity")
                || lower_name.contains("off-facebook")
                || lower_name.contains("off_facebook");

            if is_off_facebook {
                // Parse off-Facebook activity (tracker/surveillance data)
                if let Ok(activity_file) =
                    serde_json::from_str::<OffFacebookActivityFile>(&contents)
                {
                    if let Some(activities) = activity_file.off_facebook_activity {
                        for activity in &activities {
                            let event_types: Vec<String> = activity
                                .events
                                .iter()
                                .filter_map(|e| e.event_type.clone())
                                .collect::<std::collections::HashSet<_>>()
                                .into_iter()
                                .collect();

                            trackers.push(TrackerEntry {
                                name: activity.name.clone(),
                                event_count: activity.events.len(),
                                event_types,
                            });
                        }
                        println!(
                            "facebook: Found {} trackers from {}",
                            activities.len(),
                            file_name
                        );
                    }
                } else if let Ok(activities) =
                    serde_json::from_str::<Vec<OffFacebookActivity>>(&contents)
                {
                    for activity in &activities {
                        let event_types: Vec<String> = activity
                            .events
                            .iter()
                            .filter_map(|e| e.event_type.clone())
                            .collect::<std::collections::HashSet<_>>()
                            .into_iter()
                            .collect();

                        trackers.push(TrackerEntry {
                            name: activity.name.clone(),
                            event_count: activity.events.len(),
                            event_types,
                        });
                    }
                }
            } else if !is_excluded_path(&lower_name) {
                // Try to parse JSON files that aren't in excluded directories as posts.
                // Only attempt files that could plausibly contain posts.
                let fb_posts = parse_posts_json(&contents, file_name);
                if !fb_posts.is_empty() {
                    for fb_post in &fb_posts {
                        // Only accept posts that have meaningful content
                        let has_timestamp = fb_post.timestamp > 0;
                        let has_content = fb_post.data.iter().any(|d| d.post.is_some());
                        let has_attachments =
                            fb_post.attachments.iter().any(|ag| !ag.data.is_empty());
                        let has_title = fb_post.title.is_some();
                        let has_string_map = fb_post
                            .string_map_data
                            .as_ref()
                            .is_some_and(|v| !v.is_null());

                        if !has_timestamp
                            && !has_content
                            && !has_attachments
                            && !has_title
                            && !has_string_map
                        {
                            continue; // Skip empty/meaningless entries
                        }

                        // Extract text content from the `data` array
                        let mut content = fb_post
                            .data
                            .iter()
                            .filter_map(|d| d.post.as_ref())
                            .cloned()
                            .collect::<Vec<String>>()
                            .join("\n");

                        // Also try string_map_data (newer Accounts Center exports)
                        if content.is_empty() {
                            if let Some(ref smd) = fb_post.string_map_data {
                                if let Some(obj) = smd.as_object() {
                                    for (_key, val) in obj {
                                        if let Some(inner) = val.as_object() {
                                            if let Some(serde_json::Value::String(text)) =
                                                inner.get("value")
                                            {
                                                if !text.is_empty() {
                                                    if !content.is_empty() {
                                                        content.push('\n');
                                                    }
                                                    content.push_str(text);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        let mut media_uris = Vec::new();
                        for ag in &fb_post.attachments {
                            for att in &ag.data {
                                if let Some(ref media) = att.media {
                                    if let Some(ref uri) = media.uri {
                                        media_uris.push(uri.clone());
                                        let lower_uri = uri.to_lowercase();
                                        if lower_uri.ends_with(".jpg")
                                            || lower_uri.ends_with(".png")
                                            || lower_uri.ends_with(".jpeg")
                                            || lower_uri.ends_with(".gif")
                                            || lower_uri.ends_with(".webp")
                                        {
                                            total_photos += 1;
                                        } else if lower_uri.ends_with(".mp4")
                                            || lower_uri.ends_with(".mov")
                                            || lower_uri.ends_with(".avi")
                                        {
                                            total_videos += 1;
                                        }
                                    }
                                }
                            }
                        }

                        let decoded_content = decode_facebook_text(&content);
                        let decoded_title = fb_post.title.as_ref().map(|t| decode_facebook_text(t));

                        // Filter out noise content (account status, friend records, etc.)
                        if is_noise_content(&decoded_content, decoded_title.as_deref()) {
                            continue;
                        }

                        // Detect profile/cover photo changes and use a clear label
                        let display_title =
                            detect_photo_change_label(&decoded_content, decoded_title.as_deref())
                                .or(decoded_title);

                        posts.push(ParsedPost {
                            timestamp: fb_post.timestamp,
                            content: decoded_content,
                            media_uris,
                            media_local_paths: Vec::new(),
                            title: display_title,
                            author_name: None,
                            action_type: None,
                            tagged_people: Vec::new(),
                            location: None,
                        });
                    }
                    println!(
                        "facebook: ✅ Parsed {} posts from {}",
                        fb_posts.len(),
                        file_name
                    );
                }
            }
        }
    } // end JSON format else block

    // Second pass: extract media files
    let _ = app_handle.emit(
        "parse-progress",
        ParseProgress {
            stage: "extracting_media".to_string(),
            posts_found: posts.len(),
            photos_found: total_photos,
            videos_found: total_videos,
            trackers_found: trackers.len(),
            current_file: "Extracting media files...".to_string(),
        },
    );

    // Use the runtime handle passed from the async caller
    let rt_handle = Some(rt_handle);

    let total_media_refs: usize = posts.iter().map(|p| p.media_uris.len()).sum();
    let skippable_refs: usize = posts
        .iter()
        .map(|p| {
            p.media_uris
                .iter()
                .filter(|u| {
                    u.starts_with("data:") || u.starts_with("http://") || u.starts_with("https://")
                })
                .count()
        })
        .sum();
    println!("facebook: Second pass — extracting {} media refs across {} posts ({} external/inline skipped)",
        total_media_refs, posts.len(), skippable_refs);
    let mut media_found = 0usize;
    let mut media_missed = 0usize;

    for post in &mut posts {
        let mut local_paths = Vec::new();
        for uri in &post.media_uris {
            // Skip URIs that can't be found in a ZIP file:
            //  - data: URIs are inline base64 icons/emojis embedded in HTML
            //  - http/https URLs are external links (tenor, giphy, etc.)
            if uri.starts_with("data:") || uri.starts_with("http://") || uri.starts_with("https://")
            {
                continue;
            }

            // Try the URI as-is first, then with top-level prefix prepended
            let candidates = match &top_prefix {
                Some(prefix) => vec![uri.clone(), format!("{}{}", prefix, uri)],
                None => vec![uri.clone()],
            };

            let mut found = false;
            for candidate in &candidates {
                // Try exact match first
                if let Ok(mut entry) = archive.by_name(candidate) {
                    let file_name = PathBuf::from(uri)
                        .file_name()
                        .map(|f| f.to_string_lossy().to_string())
                        .unwrap_or_else(|| format!("media_{}", post.timestamp));

                    let mut data = Vec::new();
                    if entry.read_to_end(&mut data).is_ok() && !data.is_empty() {
                        if let Some(path) = store_media_data(
                            &data,
                            &file_name,
                            &media_dir,
                            &sync_manager,
                            &rt_handle,
                        ) {
                            local_paths.push(path);
                            found = true;
                            media_found += 1;
                            break;
                        }
                    }
                }
            }

            // Fallback: case-insensitive lookup
            if !found {
                let lower_uri = uri.to_lowercase();
                let candidates_lower: Vec<String> = match &top_prefix {
                    Some(prefix) => vec![
                        lower_uri.clone(),
                        format!("{}{}", prefix.to_lowercase(), lower_uri),
                    ],
                    None => vec![lower_uri],
                };
                for candidate_lower in &candidates_lower {
                    if let Some(real_name) = entry_lookup.get(candidate_lower.as_str()) {
                        if let Ok(mut entry) = archive.by_name(real_name) {
                            let file_name = PathBuf::from(uri)
                                .file_name()
                                .map(|f| f.to_string_lossy().to_string())
                                .unwrap_or_else(|| format!("media_{}", post.timestamp));

                            let mut data = Vec::new();
                            if entry.read_to_end(&mut data).is_ok() && !data.is_empty() {
                                if let Some(path) = store_media_data(
                                    &data,
                                    &file_name,
                                    &media_dir,
                                    &sync_manager,
                                    &rt_handle,
                                ) {
                                    local_paths.push(path);
                                    found = true;
                                    media_found += 1;
                                    break;
                                }
                            }
                        }
                    }
                }
            }

            if !found {
                media_missed += 1;
                // Log first few misses for debugging
                if media_missed <= 5 {
                    println!("facebook: ⚠️ Media not found in ZIP: '{}'", uri);
                }
            }
        }
        post.media_local_paths = local_paths;
    }

    println!(
        "facebook: Media extraction — {} found, {} missed out of {} total refs",
        media_found, media_missed, total_media_refs
    );

    // Sort posts by timestamp descending (newest first)
    posts.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));

    // Sort trackers by event count descending (worst offenders first)
    trackers.sort_by(|a, b| b.event_count.cmp(&a.event_count));

    // Recalculate total tracker events from the final deduplicated list
    let total_tracker_events: usize = trackers.iter().map(|t| t.event_count).sum();
    println!(
        "facebook: Final tracker stats — {} unique trackers, {} total events",
        trackers.len(),
        total_tracker_events
    );

    // Final progress event
    let _ = app_handle.emit(
        "parse-progress",
        ParseProgress {
            stage: "complete".to_string(),
            posts_found: posts.len(),
            photos_found: total_photos,
            videos_found: total_videos,
            trackers_found: trackers.len(),
            current_file: "Done!".to_string(),
        },
    );

    println!(
        "facebook: Import complete — {} posts, {} photos, {} videos, {} trackers",
        posts.len(),
        total_photos,
        total_videos,
        trackers.len()
    );

    Ok(ParseResult {
        posts,
        trackers,
        total_photos,
        total_videos,
        total_tracker_events,
        messages: Vec::new(),
        source: "facebook".to_string(),
    })
}

/// Detect the common top-level folder prefix in a ZIP archive.
/// Facebook exports typically wrap everything in `facebook-<username>/`.
fn detect_top_level_prefix(file_names: &[String]) -> Option<String> {
    let first = file_names.first()?;
    let prefix = if let Some(slash_pos) = first.find('/') {
        &first[..=slash_pos]
    } else {
        return None;
    };

    // Verify this prefix is common to all (or most) entries
    let matching = file_names.iter().filter(|n| n.starts_with(prefix)).count();
    if matching > file_names.len() / 2 {
        Some(prefix.to_string())
    } else {
        None
    }
}

/// Check if parsed FacebookPosts have any real content (not just default values)
fn has_meaningful_posts(posts: &[FacebookPost]) -> bool {
    posts.iter().any(|p| {
        p.timestamp > 0
            || p.created_timestamp.is_some_and(|t| t > 0)
            || p.data.iter().any(|d| d.post.is_some())
            || p.attachments.iter().any(|ag| !ag.data.is_empty())
            || p.title.is_some()
            || p.string_map_data.as_ref().is_some_and(|v| !v.is_null())
    })
}

/// Try to parse a JSON string as Facebook posts, supporting multiple formats.
fn parse_posts_json(contents: &str, file_name: &str) -> Vec<FacebookPost> {
    // Try 1: Modern flat array format `[{timestamp, data, attachments}, ...]`
    if let Ok(mut fb_posts) = serde_json::from_str::<Vec<FacebookPost>>(contents) {
        if !fb_posts.is_empty() && has_meaningful_posts(&fb_posts) {
            // Fix up timestamps: use created_timestamp as fallback
            for post in &mut fb_posts {
                if post.timestamp == 0 {
                    if let Some(ct) = post.created_timestamp {
                        post.timestamp = ct;
                    }
                }
            }
            println!(
                "facebook: ✅ Parsed {} posts (flat array) from {}",
                fb_posts.len(),
                file_name
            );
            return fb_posts;
        }
    }

    // Try 2: Old wrapper format `{"status_updates": [...]}`
    if let Ok(wrapper) = serde_json::from_str::<FacebookPostsWrapper>(contents) {
        if let Some(mut posts) = wrapper.status_updates {
            if !posts.is_empty() && has_meaningful_posts(&posts) {
                for post in &mut posts {
                    if post.timestamp == 0 {
                        if let Some(ct) = post.created_timestamp {
                            post.timestamp = ct;
                        }
                    }
                }
                println!(
                    "facebook: ✅ Parsed {} posts (status_updates) from {}",
                    posts.len(),
                    file_name
                );
                return posts;
            }
        }
        if let Some(mut posts) = wrapper.posts {
            if !posts.is_empty() && has_meaningful_posts(&posts) {
                for post in &mut posts {
                    if post.timestamp == 0 {
                        if let Some(ct) = post.created_timestamp {
                            post.timestamp = ct;
                        }
                    }
                }
                println!(
                    "facebook: ✅ Parsed {} posts (posts key) from {}",
                    posts.len(),
                    file_name
                );
                return posts;
            }
        }
    }

    // Try 3: JSON object with any key containing an array of post-like objects
    if let Ok(obj) = serde_json::from_str::<serde_json::Value>(contents) {
        if let Some(map) = obj.as_object() {
            for (key, value) in map {
                if let Some(arr) = value.as_array() {
                    if arr.is_empty() {
                        continue;
                    }
                    if let Ok(mut fb_posts) = serde_json::from_value::<Vec<FacebookPost>>(
                        serde_json::Value::Array(arr.clone()),
                    ) {
                        if !fb_posts.is_empty() && has_meaningful_posts(&fb_posts) {
                            for post in &mut fb_posts {
                                if post.timestamp == 0 {
                                    if let Some(ct) = post.created_timestamp {
                                        post.timestamp = ct;
                                    }
                                }
                            }
                            println!(
                                "facebook: ✅ Parsed {} posts (key='{}') from {}",
                                fb_posts.len(),
                                key,
                                file_name
                            );
                            return fb_posts;
                        }
                    }
                }
            }
        }
    }

    // Don't log failures for every file since we're trying every JSON file now
    Vec::new()
}

/// Store media data in Iroh blobs or filesystem, returning the path/hash string.
fn store_media_data(
    data: &[u8],
    file_name: &str,
    media_dir: &std::path::Path,
    sync_manager: &Option<Arc<SyncManager>>,
    rt_handle: &Option<tokio::runtime::Handle>,
) -> Option<String> {
    // Try Iroh blobs first
    if let (Some(ref sync), Some(ref handle)) = (sync_manager, rt_handle) {
        let sync_clone = sync.clone();
        let bytes = bytes::Bytes::from(data.to_vec());
        match handle
            .block_on(async move { sync_clone.store_media_with_thumbnail(bytes, 256).await })
        {
            Ok((media_hash, _thumb_hash)) => {
                return Some(format!("blob:{}", media_hash));
            }
            Err(e) => {
                tracing::error!("facebook: Failed to store in Iroh, falling back: {}", e);
            }
        }
    }

    // Fallback: write to filesystem
    let dest = media_dir.join(file_name);
    if std::fs::write(&dest, data).is_ok() {
        Some(dest.to_string_lossy().to_string())
    } else {
        None
    }
}

// =============================================================
// HTML Format Parsing
// =============================================================
// Facebook HTML exports use a structure like:
///   <div class="...">
///     <div class="...">Post text content</div>
///     <div class="..."><img src="photos/image.jpg" /></div>
///     <div class="...">Jan 1, 2024, 12:00 PM</div>
///   </div>
///
/// The CSS classes change between exports, so we use structural heuristics
/// rather than class-based selectors.
///
/// Parse posts from a Facebook HTML export file.
/// Facebook HTML exports group each post in a container div. We look for these
/// containers and extract text, timestamps, and media from each one.
fn parse_html_posts(html: &str, file_name: &str, _top_prefix: &Option<String>) -> Vec<ParsedPost> {
    let document = Html::parse_document(html);
    let mut posts: Vec<ParsedPost> = Vec::new();

    // Compute the directory of this HTML file within the ZIP, so we can
    // resolve relative media paths (e.g. src="../photos_and_videos/img.jpg")
    let html_dir = if let Some(slash) = file_name.rfind('/') {
        &file_name[..=slash]
    } else {
        ""
    };

    // Facebook HTML exports use container divs with obfuscated class names.
    // Each post container typically holds:
    //   - text content (the post body)
    //   - a timestamp string
    //   - optional <img>/<video> elements for media
    //
    // Known container class patterns (these change across export versions):
    let container_selectors = [
        "div._a6-g",         // Modern Meta exports 2024+
        "div._2pin",         // Older exports
        "div[class*='pim']", // Variant
    ];

    // Helper: resolve a relative media src to a ZIP-friendly path.
    // Facebook HTML exports use inconsistent relative paths — sometimes
    // relative to the HTML file's directory (with ../), sometimes relative
    // to the top-level export folder. We resolve ../ paths against html_dir,
    // but pass through other relative paths as-is so the second pass can
    // try them with the top-level prefix prepended.
    let resolve_media_path = |src: &str| -> String {
        if src.starts_with("http") || src.starts_with('/') {
            return src.to_string();
        }
        // Only resolve against html_dir if the path uses ../ (truly relative)
        if src.contains("../") && !html_dir.is_empty() {
            let mut resolved = format!("{}{}", html_dir, src);
            // Normalize ../ segments
            while let Some(pos) = resolved.find("/../") {
                if let Some(parent_end) = resolved[..pos].rfind('/') {
                    resolved = format!("{}{}", &resolved[..parent_end], &resolved[pos + 3..]);
                } else {
                    break;
                }
            }
            return resolved;
        }
        // Non-../ paths: return raw src so the second pass can try prefix+src
        src.to_string()
    };

    // Try container class selectors
    for sel_str in &container_selectors {
        if let Ok(sel) = Selector::parse(sel_str) {
            let elements: Vec<_> = document.select(&sel).collect();
            if elements.is_empty() {
                continue;
            }
            println!(
                "facebook: HTML selector '{}' matched {} elements in {}",
                sel_str,
                elements.len(),
                file_name
            );

            for el in &elements {
                // Extract text content
                let text = el.text().collect::<Vec<_>>().join(" ").trim().to_string();
                if text.is_empty() {
                    continue;
                }

                // Extract images from within this container
                let img_sel = Selector::parse("img").unwrap();
                let mut media_uris: Vec<String> = Vec::new();
                for img in el.select(&img_sel) {
                    if let Some(src) = img.value().attr("src") {
                        media_uris.push(resolve_media_path(src));
                    }
                }
                // Extract videos
                let video_sel = Selector::parse("video source, video").unwrap();
                for vid in el.select(&video_sel) {
                    if let Some(src) = vid.value().attr("src") {
                        media_uris.push(resolve_media_path(src));
                    }
                }
                // Also check <a> tags linking to media
                let a_sel = Selector::parse("a").unwrap();
                for a in el.select(&a_sel) {
                    if let Some(href) = a.value().attr("href") {
                        let lower = href.to_lowercase();
                        if lower.ends_with(".jpg")
                            || lower.ends_with(".jpeg")
                            || lower.ends_with(".png")
                            || lower.ends_with(".mp4")
                            || lower.ends_with(".mov")
                            || lower.ends_with(".gif")
                            || lower.ends_with(".webp")
                        {
                            media_uris.push(resolve_media_path(href));
                        }
                    }
                }

                // Try to extract timestamp from the text
                let timestamp = extract_timestamp_from_text(&text).unwrap_or(0);

                // Clean the content: remove the timestamp portion from the text
                let content = clean_post_text(&text);

                let decoded_content = decode_facebook_text(&content);

                // Filter out noise content (account status changes, friend records, etc.)
                if is_noise_content(&decoded_content, None) {
                    continue;
                }

                if !decoded_content.is_empty() || !media_uris.is_empty() {
                    // Detect profile/cover photo changes and set an appropriate title
                    let title = detect_photo_change_label(&decoded_content, None);

                    posts.push(ParsedPost {
                        timestamp,
                        content: decoded_content,
                        media_uris,
                        media_local_paths: Vec::new(),
                        title,
                        author_name: None,
                        action_type: None,
                        tagged_people: Vec::new(),
                        location: None,
                    });
                }
            }
            if !posts.is_empty() {
                break;
            }
        }
    }

    // Fallback: If class selectors didn't work, try a broader structural approach
    if posts.is_empty() {
        println!(
            "facebook: Class selectors found nothing, trying structural parse in {}",
            file_name
        );

        // Collect ALL images and videos from the document
        let img_sel = Selector::parse("img").unwrap();
        let all_images: Vec<String> = document
            .select(&img_sel)
            .filter_map(|el| el.value().attr("src").map(&resolve_media_path))
            .collect();

        // Find text blocks that look like post content
        let div_sel = Selector::parse("div").unwrap();
        let mut seen_texts: std::collections::HashSet<String> = std::collections::HashSet::new();

        for div in document.select(&div_sel) {
            let direct_text: String = div.text().collect::<Vec<_>>().join(" ");
            let trimmed = direct_text.trim().to_string();

            if trimmed.len() < 2 || seen_texts.contains(&trimmed) {
                continue;
            }

            let has_substantive_content = trimmed.len() > 15
                && !trimmed.starts_with("<!")
                && !looks_like_fb_date(&trimmed)
                && !trimmed.contains("Facebook")
                && !trimmed.contains("Settings")
                && !trimmed.contains("Log Out");

            if has_substantive_content {
                let is_parent_of_existing = posts
                    .iter()
                    .any(|p| trimmed.contains(&p.content) && trimmed.len() > p.content.len() + 50);
                if !is_parent_of_existing {
                    let decoded = decode_facebook_text(&clean_post_text(&trimmed));

                    // Filter out noise content
                    if is_noise_content(&decoded, None) {
                        continue;
                    }

                    seen_texts.insert(trimmed.clone());
                    let timestamp = extract_timestamp_from_text(&trimmed).unwrap_or(0);

                    // Find images within this div element
                    let mut media_uris: Vec<String> = Vec::new();
                    for img in div.select(&img_sel) {
                        if let Some(src) = img.value().attr("src") {
                            media_uris.push(resolve_media_path(src));
                        }
                    }

                    let title = detect_photo_change_label(&decoded, None);

                    posts.push(ParsedPost {
                        timestamp,
                        content: decoded,
                        media_uris,
                        media_local_paths: Vec::new(),
                        title,
                        author_name: None,
                        action_type: None,
                        tagged_people: Vec::new(),
                        location: None,
                    });
                }
            }
        }

        // If posts have no images yet, distribute document images across posts
        let posts_without_media = posts.iter().filter(|p| p.media_uris.is_empty()).count();
        if posts_without_media == posts.len() && !all_images.is_empty() && !posts.is_empty() {
            let images_per_post = (all_images.len() / posts.len()).max(1);
            for (i, post) in posts.iter_mut().enumerate() {
                let start = i * images_per_post;
                let end = ((i + 1) * images_per_post).min(all_images.len());
                if start < all_images.len() {
                    post.media_uris.extend_from_slice(&all_images[start..end]);
                }
            }
        }
    }

    // Deduplicate
    posts.dedup_by(|a, b| a.content == b.content);

    println!(
        "facebook: parse_html_posts found {} posts with {} total media refs in {}",
        posts.len(),
        posts.iter().map(|p| p.media_uris.len()).sum::<usize>(),
        file_name
    );

    posts
}

/// Extract a timestamp from text that may contain a Facebook date string
fn extract_timestamp_from_text(text: &str) -> Option<i64> {
    // Facebook dates in HTML often appear as separate text within the div
    // Split text into segments and check each for date patterns
    let segments: Vec<&str> = text.split('\n').collect();
    for seg in &segments {
        let trimmed = seg.trim();
        if looks_like_fb_date(trimmed) {
            if let Some(ts) = try_parse_fb_date(trimmed) {
                return Some(ts);
            }
        }
    }
    // Also try the whole text
    if looks_like_fb_date(text) {
        return try_parse_fb_date(text);
    }
    None
}

/// Clean post text by removing timestamp portions and other noise
fn clean_post_text(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let cleaned: Vec<&str> = lines
        .iter()
        .filter(|line| {
            let trimmed = line.trim();
            !trimmed.is_empty() && !looks_like_fb_date(trimmed)
        })
        .copied()
        .collect();
    cleaned.join(" ").trim().to_string()
}

/// Check if a string looks like a Facebook date format
fn looks_like_fb_date(text: &str) -> bool {
    let trimmed = text.trim();
    // Facebook dates: "January 1, 2024 at 12:00 PM", "Jan 1, 2024, 12:00 PM",
    // "1 January 2024", "2024-01-01", etc.
    let months = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
        "jan",
        "feb",
        "mar",
        "apr",
        "jun",
        "jul",
        "aug",
        "sep",
        "oct",
        "nov",
        "dec",
    ];
    let lower = trimmed.to_lowercase();

    // Must be reasonably short (dates aren't paragraphs)
    if trimmed.len() > 80 {
        return false;
    }

    months.iter().any(|m| lower.contains(m)) && (lower.contains("20") || lower.contains("19"))
}

/// Try to extract timestamps from the HTML document and associate them with posts
#[allow(dead_code)]
fn extract_timestamps_from_html(_document: &Html, _posts: &mut [ParsedPost]) {
    // No longer used — timestamps are extracted per-post in parse_html_posts
}

/// Try to parse a Facebook-style date string into a Unix timestamp
fn try_parse_fb_date(text: &str) -> Option<i64> {
    let cleaned = text.trim().replace(" at ", " ").replace("  ", " ");

    // Try several known formats
    let formats = [
        "%B %d, %Y %I:%M %p",    // "January 1, 2024 12:00 PM"
        "%B %d, %Y, %I:%M %p",   // "January 1, 2024, 12:00 PM"
        "%b %d, %Y %I:%M %p",    // "Jan 1, 2024 12:00 PM"
        "%b %d, %Y, %I:%M %p",   // "Jan 1, 2024, 12:00 PM"
        "%B %d, %Y %H:%M",       // "January 1, 2024 13:00"
        "%B %d, %Y",             // "January 1, 2024"
        "%d %B %Y",              // "1 January 2024"
        "%Y-%m-%d %H:%M:%S",     // "2024-01-01 12:00:00"
        "%Y-%m-%d",              // "2024-01-01"
        "%b %d, %Y %I:%M:%S %p", // "Jan 1, 2024 12:00:00 PM"
    ];

    for fmt in &formats {
        if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(&cleaned, fmt) {
            return Some(dt.and_utc().timestamp());
        }
        // Try as date only (no time)
        if let Ok(d) = chrono::NaiveDate::parse_from_str(&cleaned, fmt) {
            return Some(d.and_hms_opt(0, 0, 0)?.and_utc().timestamp());
        }
    }

    None
}

/// Parse off-Facebook activity tracker entries from an HTML file.
///
/// Facebook off-Facebook activity HTML pages list companies that tracked the
/// user.  The structure varies across export versions, but generally each
/// company appears inside a container div (often with the same obfuscated
/// class names used by posts) and may include:
///   - Company / app name
///   - Event count ("N interactions", "N events")
///   - Event types (e.g. "CUSTOM", "PAGE_VIEW", "PURCHASE")
///
/// We try multiple strategies:
///   1. Container class selectors (same obfuscated classes used elsewhere)
///   2. Leaf-level text divs — small divs whose text looks like a company name
///   3. List items and table rows
fn parse_html_trackers(html: &str, file_name: &str) -> Vec<TrackerEntry> {
    let document = Html::parse_document(html);
    let mut trackers: Vec<TrackerEntry> = Vec::new();
    let mut seen_names: std::collections::HashSet<String> = std::collections::HashSet::new();

    // Helper: extract an event count from text like "3 interactions" or "12 events"
    // Only matches patterns where digits are immediately followed by " interactions"/" events"
    // Rejects year-like numbers (1900-2099) and anything over 100,000
    let extract_event_count = |text: &str| -> usize {
        let lower = text.to_lowercase();
        // Only match "interactions" and "events" (not "activity" which catches year strings)
        for keyword in &[" interactions", " events"] {
            if let Some(pos) = lower.find(keyword) {
                let before = text[..pos].trim_end();
                if let Some(num_str) = before
                    .rsplit_once(|c: char| !c.is_ascii_digit())
                    .map(|(_, n)| n)
                    .or_else(|| {
                        if before.chars().all(|c| c.is_ascii_digit()) && !before.is_empty() {
                            Some(before)
                        } else {
                            None
                        }
                    })
                {
                    if let Ok(n) = num_str.parse::<usize>() {
                        // Reject year-like numbers and absurdly large counts
                        if n > 0 && n < 100_000 && !(1900..=2099).contains(&n) {
                            return n;
                        }
                    }
                }
            }
        }
        1
    };

    // ----- Strategy 1: container class selectors -----
    let container_selectors = ["div._a6-g", "div._2pin", "div[class*='pim']"];
    for sel_str in &container_selectors {
        if let Ok(sel) = Selector::parse(sel_str) {
            for el in document.select(&sel) {
                let text: String = el.text().collect::<Vec<_>>().join(" ");
                let trimmed = text.trim().to_string();
                if trimmed.len() < 2 || trimmed.len() > 500 || seen_names.contains(&trimmed) {
                    continue;
                }
                // Skip navigation / chrome
                if trimmed.contains("Settings")
                    || trimmed.contains("Log Out")
                    || trimmed.contains("Help Center")
                {
                    continue;
                }
                seen_names.insert(trimmed.clone());

                let count = extract_event_count(&trimmed);
                let mut types = vec!["UNKNOWN".to_string()];
                // Try to extract event types (comma-separated list of uppercase words)
                let upper_words: Vec<String> = trimmed
                    .split_whitespace()
                    .filter(|w| {
                        w.len() > 2
                            && *w == w.to_uppercase()
                            && w.chars().all(|c| c.is_ascii_alphabetic() || c == '_')
                    })
                    .map(|w| w.to_string())
                    .collect();
                if !upper_words.is_empty() {
                    types = upper_words;
                }

                // Use the first short text segment as the name
                let name = trimmed
                    .split('\n')
                    .next()
                    .or_else(|| trimmed.split("  ").next())
                    .unwrap_or(&trimmed)
                    .trim()
                    .to_string();

                trackers.push(TrackerEntry {
                    name,
                    event_count: count,
                    event_types: types,
                });
            }
        }
        if !trackers.is_empty() {
            break;
        }
    }

    // ----- Strategy 2: leaf-level text divs -----
    // Only try this if Strategy 1 found nothing, and apply stricter filters
    if trackers.is_empty() {
        let div_sel = Selector::parse("div").unwrap();
        for div in document.select(&div_sel) {
            if trackers.len() >= 5000 {
                break; // Safety cap per file
            }
            // Only consider "leaf" divs (those without child divs)
            let child_div_sel = Selector::parse("div").unwrap();
            if div.select(&child_div_sel).count() > 1 {
                continue;
            }
            let text: String = div.text().collect::<Vec<_>>().join(" ");
            let trimmed = text.trim().to_string();
            // Company names are short — reject very short or very long text
            if trimmed.len() < 3 || trimmed.len() > 80 || seen_names.contains(&trimmed) {
                continue;
            }
            // Skip any text with common Facebook chrome words
            let lower = trimmed.to_lowercase();
            if lower.contains("facebook")
                || lower.contains("settings")
                || lower.contains("help")
                || lower.contains("privacy")
                || lower.contains("download")
                || lower.contains("manage")
                || lower.contains("learn more")
                || lower.contains("log out")
                || lower.contains("©")
                || lower.starts_with("your ")
                || lower.starts_with("this ")
                || lower.starts_with("we ")
                || lower.starts_with("the ")
            {
                continue;
            }
            // Reject pure numbers, single words that look like labels, etc.
            if trimmed
                .chars()
                .all(|c| c.is_ascii_digit() || c == ',' || c == '.')
            {
                continue;
            }
            // Company names start with uppercase
            if !trimmed
                .chars()
                .next()
                .map(|c| c.is_uppercase())
                .unwrap_or(false)
            {
                continue;
            }
            // Reject text that's just a date
            if looks_like_fb_date(&trimmed) {
                continue;
            }
            seen_names.insert(trimmed.clone());

            let count = extract_event_count(&trimmed);

            trackers.push(TrackerEntry {
                name: trimmed,
                event_count: count,
                event_types: vec!["UNKNOWN".to_string()],
            });
        }
    }

    // ----- Strategy 3: list items / table rows -----
    if trackers.is_empty() {
        let li_sel = Selector::parse("li, tr").unwrap();
        for el in document.select(&li_sel) {
            if trackers.len() >= 5000 {
                break; // Safety cap per file
            }
            let text: String = el.text().collect::<Vec<_>>().join(" ");
            let trimmed = text.trim().to_string();
            if trimmed.len() < 3 || trimmed.len() > 120 || seen_names.contains(&trimmed) {
                continue;
            }
            let lower = trimmed.to_lowercase();
            if lower.contains("facebook")
                || lower.contains("settings")
                || lower.contains("help")
                || lower.contains("privacy")
                || lower.contains("©")
            {
                continue;
            }
            seen_names.insert(trimmed.clone());
            let count = extract_event_count(&trimmed);
            trackers.push(TrackerEntry {
                name: trimmed,
                event_count: count,
                event_types: vec!["UNKNOWN".to_string()],
            });
        }
    }

    println!(
        "facebook: parse_html_trackers found {} tracker entries from {}",
        trackers.len(),
        file_name
    );
    trackers
}

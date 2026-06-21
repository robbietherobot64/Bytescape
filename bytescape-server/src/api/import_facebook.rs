use axum::{
    extract::{DefaultBodyLimit, Multipart, State},
    http::HeaderMap,
    routing::post,
    Json, Router,
};
use serde::Serialize;
use uuid::Uuid;
use tokio::io::AsyncWriteExt;
use std::io::Read;
use regex::Regex;
use std::sync::LazyLock;

use crate::{auth, db, error::AppError, AppState};

/// Regex for extracting images from HTML fragments in Facebook export.
static FB_IMG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r##"<img[^>]+src="(your_facebook_activity[^"]+)"[^>]*>"##
).unwrap());

/// Regex for extracting video elements from HTML fragments.
static FB_VIDEO_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r##"<(?:video|source)[^>]+src="(your_facebook_activity/[^"]+\.(?:mp4|mov|webm))"[^>]*>"##
).unwrap());

/// Regex for <a> tags linking to video files (Facebook sometimes uses this pattern).
static FB_A_VIDEO_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r##"<a[^>]+href="(your_facebook_activity/[^"]+\.(?:mp4|mov|webm))"[^>]*>"##
).unwrap());

// ─── Shared pre-compiled regexes ────────────────────────────────────────────

/// Date pattern: "Jan 15, 2024 3:45:30 pm"
static DATE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\s+(\d{1,2}),\s+(\d{4})\s+(\d{1,2}):(\d{2}):(\d{2})\s+(am|pm)"
).unwrap());

/// Whitespace collapse
static WS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());

// ─── should_skip_post regexes ──────────────────────────────────────────────

static SKIP_ACTION_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)(?:commented\s+on|replied\s+to|updated\s+(?:his|her|their)\s+status|updated\s+(?:his|her|their)\s+cover\s+photo|updated\s+(?:his|her|their)\s+profile\s+(?:picture|video)|is\s+following|is\s+with|was\s+with|changed\s+(?:his|her|their)\s+birthday|added\s+a\s+life\s+event|became\s+engaged|started\s+a\s+relationship|ended\s+a\s+relationship|created\s+(?:an\s+event|a\s+life\s+event)|shared\s+a\s+memory|shared\s+\d+\s+photos?|posted\s+a\s+link\s+to|posted\s+a\s+photo|posted\s+a\s+video|is\s+(?:feeling|celebrating)|is\s+traveling\s+to|is\s+at|was\s+at|checked\s+in|reacted\s+to|was\s+tagged\s+in)"
).unwrap());

static SKIP_ALBUM_META_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)^(Taken(?:\s+on)?|Generated\s+by)\s+(?:by\s+)?[A-Z][a-z]+\s+(?:on\s+)?(?:Sunday|Monday|Tuesday|Wednesday|Thursday|Friday|Saturday)?,?\s*(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\s+\d{1,2},?\s+\d{4}"
).unwrap());

static SKIP_PHOTO_COUNT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)^-?\s*\d*\s*(?:photos?|videos?|updates?)\s*(?:-\s*\d+\s*(?:photos?|videos?|updates?))?\s*(?:Month|Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)"
).unwrap());

static SKIP_ALBUM_LABEL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)^(?:Timeline Photos?|Mobile Uploads?|Cover Photos?|Profile Pictures?)\s*[:\-]?\s*\d+\s*(?:photos?|videos?)\s*"
).unwrap());

static SKIP_UPDATE_TS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)^Updated (?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\s+\d{1,2},?\s+\d{4}\s+\d{1,2}:\d{2}:\d{2}\s*(?:am|pm)"
).unwrap());

static SKIP_COMMENT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)^\s*(?:reply|replied|comment|commented|respostou|responder|Reply to|@\w+)\b"
).unwrap());

// ─── clean_facebook_content regexes ─────────────────────────────────────────

static CLEAN_ACTION_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"^[A-Z][a-z]+ [A-Z][a-z]+ (?:updated his|updated her|updated their|shared [a-z]+|added \d* new photos?|is with|was with|is at|was at|is feeling|was feeling|added a new photo|added a new video|created an event|checked in|commented on|replied to|reacted to|shared a memory|posted a link to)(?: [^.]*\.\s*)?"
).unwrap());

static CLEAN_TAG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)(?:you|me|user) (?:tagged|was tagged) [\w\s]+ (?:in )?\w+ (?:photos?|tags?|timeline|posts?)[\.\s]*"
).unwrap());

static CLEAN_SHARED_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"\b(?:Shared a (?:link|post|photo|video))\b\.?"
).unwrap());

static CLEAN_EXIF_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?:Camera|ISO|Aperture|Exposure|Focal Length|Flash|Metering Mode|Focal Ratio|Color Space|Make|Model|Orientation|Software|File Size|Image Dimensions|XResolution|YResolution)\s*:\s*[^;\n]*(?:;|\.|\n)?"
).unwrap());

static CLEAN_IP_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b"
).unwrap());

static CLEAN_ALBUM_LABELS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"\b(?:Timeline Photos?|Mobile [Uu]ploads?|Cover Photos?|Profile Pictures?|Added by Facebook)\b\.?"
).unwrap());

static CLEAN_UPDATE_TS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)Updated (?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\s+\d{1,2},\s+\d{4}\s+\d{1,2}:\d{2}:\d{2}\s+(?:am|pm)\.?\s*"
).unwrap());

static CLEAN_TAKEN_ON_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)Taken\s+(?:on\s+)?(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\s+\d{1,2},\s+\d{4}\s+\d{1,2}:\d{2}:\d{2}\s+(?:am|pm)\.?\s*"
).unwrap());

static CLEAN_TAKEN_PLACE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)Taken\s+[\w\s,.\-']+\s+\d{4}\.?\s*"
).unwrap());

static CLEAN_GPS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)(?:lat(?:itude)?[\s:]*\d{1,3}\.\d+[\s°,]*[NS]?[,\s]*lon(?:gitude)?[\s:]*\d{1,3}\.\d+[\s°,]*[EW]?|\d{1,3}\.\d+°?\s*[NS],?\s*\d{1,3}\.\d+°?\s*[EW])\s*\.?"
).unwrap());

static CLEAN_EXTRA_EXIF_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)(?:Exposure Time|F Number|Max Aperture Value|Brightness Value|Exposure Bias|Digital Zoom Ratio|Focal Length in 35mm Film|Contrast|Saturation|Sharpness|Scene Capture Type|Exposure Program|Subject Distance Range|Custom Rendered|White Balance)\s*:\s*[^;\n]*(?:;|\.|\n)?"
).unwrap());

static CLEAN_PHOTO_COUNT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)(?:^|\s)-?\s*\d+\s*(?:photos?|videos?|updates?)\s*-?\s*(?:\d+\s*(?:photos?|videos?|updates?))?\s*"
).unwrap());

static CLEAN_ALBUM_TITLE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)^[\w\s']+\s*[-–—:]*\s*\d+\s*(?:photos?|videos?|items?)\s*$"
).unwrap());

// ─── extract_posts_from_html regexes ────────────────────────────────────────

static ACTION_PREFIX_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"^(?P<name>[A-Z][a-z]+ [A-Z][a-z]+)\s+(?P<action>updated (?:his|her|their) status|shared [a-z]+|added \d* new photos?|is with|was with|is at|was at|is feeling|was feeling|added a new photo|added a new video|created an event|checked in|commented on|replied to|reacted to|shared a memory|posted a link to|is following|was tagged in|updated (?:his|her|their) cover photo|updated (?:his|her|their) profile (?:picture|video)|added \d+ new photos?|is celebrating)\b[^.]*\.\s*"
).unwrap());

static POSTED_IN_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"^(?P<name>[A-Z][a-z]+ [A-Z][a-z]+) posted in (?P<group>[^.]+)\.\s*"
).unwrap());

static LOCATION_ONLY_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"^(?:in\s+)?[A-Z][a-zA-Z\s.']+(?:,\s*[A-Z]{2})?(?:,\s*[A-Z][a-zA-Z\s.']+)?$"
).unwrap());

// ─── extract_images_from_2pin regexes ──────────────────────────────────────

static PIN_IMG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r##"<img[^>]+src="(your_facebook_activity/posts/media/[^"]+)"[^>]*>"##
).unwrap());

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/import/facebook", post(import_facebook_archive))
        .layer(DefaultBodyLimit::disable())
}

fn extract_user_id(headers: &HeaderMap, secret: &str) -> Result<Uuid, AppError> {
    let auth = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Missing or invalid Authorization header".into()))?;
    let claims = auth::validate_token(auth, secret)?;
    Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("Invalid user ID in token".into()))
}

#[derive(Serialize)]
struct ImportResponse {
    imported: usize,
    session_id: String,
    errors: Vec<String>,
}

fn parse_fb_timestamp(val: &serde_json::Value) -> Option<chrono::DateTime<chrono::Utc>> {
    if let Some(ts) = val.as_i64() {
        return chrono::DateTime::from_timestamp(ts, 0);
    }
    if let Some(s) = val.as_str()
        && let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
            return Some(dt.with_timezone(&chrono::Utc));
        }
    None
}

#[derive(Clone)]
pub struct ParsedPost {
    pub content_text: String,
    pub display_name: Option<String>,
    pub action_text: Option<String>,
    pub group_name: Option<String>,
    pub link_url: Option<String>,
    pub link_title: Option<String>,
    pub original_ts: chrono::DateTime<chrono::Utc>,
    pub media_urls: Vec<String>,
}

// ─── Date parsing helpers ───────────────────────────────────────────────────

fn parse_fb_date(date_text: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    DATE_RE.captures(date_text).and_then(|dc| {
        let month_num = match &dc[1] {
            "Jan"=>1,"Feb"=>2,"Mar"=>3,"Apr"=>4,"May"=>5,"Jun"=>6,
            "Jul"=>7,"Aug"=>8,"Sep"=>9,"Oct"=>10,"Nov"=>11,"Dec"=>12,_=>1,
        };
        let day: u32 = dc[2].parse().ok()?;
        let year: i32 = dc[3].parse().ok()?;
        let hour_raw: u32 = dc[4].parse().unwrap_or(12);
        let minute: u32 = dc[5].parse().unwrap_or(0);
        let second: u32 = dc[6].parse().unwrap_or(0);
        let hour = match &dc[7] {
            "am" if hour_raw == 12 => 0,
            "pm" if hour_raw != 12 => hour_raw + 12,
            _ => hour_raw,
        };
        chrono::NaiveDate::from_ymd_opt(year, month_num, day)?
            .and_hms_opt(hour, minute, second)
            .map(|dt| chrono::DateTime::from_naive_utc_and_offset(dt, chrono::Utc))
    })
}

// ─── Content cleaning ───────────────────────────────────────────────────────

fn should_skip_post(text: &str, original: Option<&str>) -> bool {
    let text = text.trim();
    if text.len() < 10 { return true; }
    if text.starts_with("Appropriateness of content for") { return true; }

    // Also check the ORIGINAL text before action-prefix decomposition
    if let Some(orig) = original {
        let orig = orig.trim();
        if orig.len() >= 10 {
            if SKIP_ACTION_RE.is_match(orig) { return true; }
        }
    }

    // Taken / Generated by patterns (album metadata)
    if SKIP_ALBUM_META_RE.is_match(text) { return true; }

    // Photo metadata cards: "Haines Falls, NY 2023 - 0 photos"
    if SKIP_PHOTO_COUNT_RE.is_match(text) { return true; }

    // Album metadata: "Timeline photos - 7 photos Dec 11, 2024"
    if SKIP_ALBUM_LABEL_RE.is_match(text) { return true; }

    // "Updated May 04, 2022 5:56:34 am" type timestamps (Facebook edit markers)
    if SKIP_UPDATE_TS_RE.is_match(text) { return true; }

    // Comments / replies (still check final text in case decomposition missed it)
    if SKIP_COMMENT_RE.is_match(text) { return true; }

    // Empty shells: just a name with no content
    if text.chars().filter(|c| c.is_alphanumeric()).count() < 5 { return true; }

    false
}

fn clean_facebook_content(text: &str) -> String {
    let mut result = text.to_string();

    // Strip action prefixes like "Rob Meyer updated his status. "
    result = CLEAN_ACTION_RE.replace(&result, "").to_string();

    // Strip "You tagged X in User Timeline photos" patterns
    result = CLEAN_TAG_RE.replace_all(&result, "").to_string();

    // Strip "Shared a ..." standalone
    result = CLEAN_SHARED_RE.replace_all(&result, "").to_string();

    // Strip EXIF/camera metadata
    result = CLEAN_EXIF_RE.replace_all(&result, "").to_string();

    // Strip IP addresses
    result = CLEAN_IP_RE.replace_all(&result, "").to_string();

    // Strip generic photo album labels
    result = CLEAN_ALBUM_LABELS_RE.replace_all(&result, "").to_string();

    // Strip update timestamp markers
    result = CLEAN_UPDATE_TS_RE.replace_all(&result, "").to_string();

    // Strip "Taken ..." from album view (with or without "on" prefix)
    result = CLEAN_TAKEN_ON_RE.replace_all(&result, "").to_string();

    // Strip "Taken [Place] [Year]" without "on" prefix (e.g. "Taken Haines Falls, NY 2023")
    result = CLEAN_TAKEN_PLACE_RE.replace_all(&result, "").to_string();

    // Strip GPS coordinate patterns (lat/long)
    result = CLEAN_GPS_RE.replace_all(&result, "").to_string();

    // Strip additional camera EXIF fields not already covered
    result = CLEAN_EXTRA_EXIF_RE.replace_all(&result, "").to_string();

    // Strip photo count labels in various formats (e.g. "- 0 photos", "7 photos - Update")
    result = CLEAN_PHOTO_COUNT_RE.replace_all(&result, "").to_string();

    // Strip album metadata with location names (e.g. "AlbumName - 5 photos")
    result = CLEAN_ALBUM_TITLE_RE.replace_all(&result, "").to_string();

    // Strip leading/trailing punctuation and whitespace
    result = result.trim().trim_start_matches(['.', ',', '!', '?', '-', ' ']).to_string();

    // Collapse whitespace
    result = WS_RE.replace_all(&result, " ").trim().to_string();

    result
}

// ─── Image extraction helpers ──────────────────────────────────────────────

/// Extract local image paths from HTML `_2pin` elements.
/// Filters out stickers, UI icons, and tiny images.
fn extract_images_from_2pin(pin_html: &str) -> Vec<String> {
    PIN_IMG_RE.captures_iter(pin_html)
        .map(|c| c[1].to_string())
        .filter(|p| {
            // Skip stickers directory
            if p.contains("/stickers_used/") { return false; }
            // Skip tiny icon images (typically UI elements)
            if p.contains("_n_") {
                // Facebook photo filenames: long numeric IDs are real photos
                // Short names or known UI patterns are icons
                let filename = p.rsplit('/').next().unwrap_or(p);
                // Real photos have long numeric names like 470683772_1524442305614448_7767541228344759791_n_1524442168947795.jpg
                // Icons/stickers have shorter names
                if filename.len() < 40 { return false; }
            }
            true
        })
        .collect()
}

/// Resolve a ZIP media path to a URL path.
fn media_url_from_zip_path(zip_path: &str) -> String {
    // Strip the prefix to get relative path, then URL-encode it
    let relative = zip_path
        .strip_prefix("your_facebook_activity/posts/media/")
        .unwrap_or(zip_path);
    format!("/uploads/import/{}", relative)
}

// ─── HTML parsing ──────────────────────────────────────────────────────────

/// Main HTML post parser.
/// Re-designed from first principles:
/// Each `div._2ph_` is ONE timeline entry containing date + text + images.
/// Extract ALL `_2pin` blocks inside the `_2ph_` and combine them into a single post.
/// Decompose action prefix "DisplayName action_text. Content..." into separate fields.
fn extract_posts_from_html(html: &str, _errors: &mut Vec<String>) -> Vec<ParsedPost> {
    let document = scraper::Html::parse_document(html);
    let mut posts = Vec::new();

    // All regexes are pre-compiled as static LazyLock<Regex> at module level

    // ── Format 1: _2ph_ containers — each is ONE post entry ──
    if let Ok(entry_sel) = scraper::Selector::parse("div._2ph_") {
        for entry in document.select(&entry_sel) {
            // 1. Extract date from _a72d inside this entry
            let date_text = if let Ok(a72_sel) = scraper::Selector::parse("div._a72d") {
                entry.select(&a72_sel).next()
                    .map(|el| el.text().collect::<Vec<_>>().join(" "))
                    .unwrap_or_default()
            } else { String::new() };

            let ts = parse_fb_date(&date_text).unwrap_or_else(chrono::Utc::now);

            // 2. Extract ALL _2pin blocks inside this entry
            let mut combined_text = String::new();
            let mut all_media_urls = Vec::new();

            let mut link_url: Option<String> = None;
            let mut link_title: Option<String> = None;

            if let Ok(pin_sel) = scraper::Selector::parse("div._2pin")
                && let Ok(a_sel) = scraper::Selector::parse("a[href]") {
                    for pin_el in entry.select(&pin_sel) {
                        let inner_html = pin_el.inner_html();
                        let text = pin_el.text().collect::<Vec<_>>().join(" ");
                        let text_clean = WS_RE.replace_all(&text, " ").trim().to_string();

                        // Clean each _2pin block individually BEFORE concatenation
                        let cleaned_pin = clean_facebook_content(&text_clean);

                        // Skip if it's pure metadata (empty after cleaning)
                        // or just a date string repeating
                        if cleaned_pin.is_empty()
                            || cleaned_pin == date_text
                            || WS_RE.replace_all(&cleaned_pin, " ").trim().is_empty()
                        {
                            continue; // Don't concatenate this block
                        }

                        // Accumulate text (only meaningful content)
                        if !combined_text.is_empty() { combined_text.push(' '); }
                        combined_text.push_str(&cleaned_pin);

                        // Extract link from <a href> inside this _2pin
                        if link_url.is_none() {
                            for a_el in pin_el.select(&a_sel) {
                                if let Some(href) = a_el.value().attr("href") {
                                    // Skip internal/anchor links and known UI links
                                    if href.starts_with('#') || href.starts_with('/') {
                                        // Could be a relative internal link — check if it's media
                                        if href.contains(".mp4") || href.contains(".mov") || href.contains(".webm") {
                                            let url = if href.starts_with('/') {
                                                format!("your_facebook_activity{}", href)
                                            } else {
                                                href.to_string()
                                            };
                                            let media_url = media_url_from_zip_path(&url);
                                            if !all_media_urls.contains(&media_url) {
                                                all_media_urls.push(media_url);
                                            }
                                        }
                                        continue;
                                    }
                                    // Skip facebook.com internal navigation links
                                    if href.contains("facebook.com") || href.contains("fb.com") {
                                        continue;
                                    }
                                    // Skip links that look like external URLs embedded in text
                                    let anchor_text = a_el.text().collect::<Vec<_>>().join(" ").trim().to_string();
                                    link_url = Some(href.to_string());
                                    link_title = if anchor_text.is_empty() || anchor_text == href {
                                        None  // Don't duplicate URL as title
                                    } else {
                                        Some(anchor_text)
                                    };
                                    break;
                                }
                            }
                        }

                        // Extract ALL images from this _2pin
                        for caps in FB_IMG_RE.captures_iter(&inner_html) {
                            let path = &caps[1];
                            if path.contains("/stickers_used/") { continue; }
                            let url = media_url_from_zip_path(path);
                            if !all_media_urls.contains(&url) {
                                all_media_urls.push(url);
                            }
                        }

                        // Extract ALL videos from this _2pin (video/source tags)
                        for caps in FB_VIDEO_RE.captures_iter(&inner_html) {
                            let path = &caps[1];
                            let url = media_url_from_zip_path(path);
                            if !all_media_urls.contains(&url) {
                                all_media_urls.push(url);
                            }
                        }

                        // Extract video URLs from <a href="...mp4"> links too
                        for caps in FB_A_VIDEO_RE.captures_iter(&inner_html) {
                            let path = &caps[1];
                            let url = media_url_from_zip_path(path);
                            if !all_media_urls.contains(&url) {
                                all_media_urls.push(url);
                            }
                        }
                    }
                }

            // 3. Skip if empty
            if combined_text.is_empty() && all_media_urls.is_empty() {
                continue;
            }

            // 4. Decompose: display_name + action_text + post_text
            let mut display_name: Option<String> = None;
            let mut action_text: Option<String> = None;
            let mut group_name: Option<String> = None;
            let original_combined = combined_text.clone();
            let mut post_text = combined_text;

            // Try group name first
            if let Some(caps) = POSTED_IN_RE.captures(&post_text) {
                display_name = Some(caps[1].to_string());
                group_name = Some(caps["group"].trim().to_string());
                post_text = POSTED_IN_RE.replace(&post_text, "").trim().to_string();
            }

            // Then action prefix
            if let Some(caps) = ACTION_PREFIX_RE.captures(&post_text) {
                if display_name.is_none() {
                    display_name = Some(caps[1].to_string());
                }
                action_text = Some(caps["action"].to_string());
                post_text = ACTION_PREFIX_RE.replace(&post_text, "").trim().to_string();
            }

            // 5. Clean up post text
            post_text = clean_facebook_content(&post_text);

            // 6. Skip date-only posts (just a date string after cleaning)
            if !post_text.is_empty() && DATE_RE.is_match(&post_text) {
                continue;
            }

            // 7. Skip posts where text is only a location name (city, state patterns)
            if !post_text.is_empty() && LOCATION_ONLY_RE.is_match(&post_text) && all_media_urls.is_empty() {
                // Check if this looks like a real location (not content)
                let word_count = post_text.split_whitespace().count();
                if word_count <= 5 {
                    continue;
                }
            }

            // 8. Skip if still garbage — check BOTH original and decomposed text
            if post_text.len() < 5 && all_media_urls.is_empty() { continue; }
            if should_skip_post(&post_text, Some(&original_combined)) { continue; }

            posts.push(ParsedPost {
                content_text: post_text,
                display_name,
                action_text,
                group_name,
                link_url,
                link_title,
                original_ts: ts,
                media_urls: all_media_urls,
            });
        }
    }

    posts
}

// ─── Media-file HTML parser ────────────────────────────────────────────────
/// Parse photo/video/album HTML files which have different structure than timeline.
/// These files typically contain individual media items with timestamps but less text.
/// Each media item becomes a single ParsedPost.
fn extract_media_posts_from_html(html: &str, album_name: Option<&str>) -> Vec<ParsedPost> {
    let document = scraper::Html::parse_document(html);
    let mut posts = Vec::new();
    // DATE_RE is pre-compiled at module level
    // Look for image blocks — these could be in various containers
    // Common patterns: div._a6y, div._2ph_, div.uiBoxWhite, li.uiListItem, etc.
    let container_selectors = [
        "div._a6y", "div._2ph_", "div.uiBoxWhite",
        "li.uiListItem", "div._2let", "div._4a6i",
    ];

    let mut found_any = false;

    for selector_str in &container_selectors {
        if let Ok(sel) = scraper::Selector::parse(selector_str) {
            for container in document.select(&sel) {
                found_any = true;
                let inner = container.inner_html();

                // Extract timestamp from container text
                let container_text = container.text().collect::<Vec<_>>().join(" ");
                let ts = parse_fb_date(&container_text).unwrap_or_else(chrono::Utc::now);

                // Extract media URLs
                let mut media_urls = Vec::new();
                for caps in FB_IMG_RE.captures_iter(&inner) {
                    let path = &caps[1];
                    if path.contains("/stickers_used/") { continue; }
                    let url = media_url_from_zip_path(path);
                    if !media_urls.contains(&url) {
                        media_urls.push(url);
                    }
                }
                for caps in FB_VIDEO_RE.captures_iter(&inner) {
                    let path = &caps[1];
                    let url = media_url_from_zip_path(path);
                    if !media_urls.contains(&url) {
                        media_urls.push(url);
                    }
                }

                if media_urls.is_empty() { continue; }

                // Generate content text: use album name if provided, otherwise just a description
                let content_text = album_name
                    .map(|a| format!("{} - {} media", a, media_urls.len()))
                    .unwrap_or_else(|| format!("{} media item(s)", media_urls.len()));

                posts.push(ParsedPost {
                    content_text,
                    display_name: album_name.map(|a| a.to_string()),
                    action_text: None,
                    group_name: None,
                    link_url: None,
                    link_title: None,
                    original_ts: ts,
                    media_urls,
                });
            }
        }
        if found_any { break; }
    }

    // If no containers matched, fallback: extract all images grouped by proximity
    if !found_any {
        let mut media_urls = Vec::new();
        for caps in FB_IMG_RE.captures_iter(html) {
            let path = &caps[1];
            if path.contains("/stickers_used/") { continue; }
            let url = media_url_from_zip_path(path);
            if !media_urls.contains(&url) {
                media_urls.push(url);
            }
        }
        for caps in FB_VIDEO_RE.captures_iter(html) {
            let path = &caps[1];
            let url = media_url_from_zip_path(path);
            if !media_urls.contains(&url) {
                media_urls.push(url);
            }
        }

        if !media_urls.is_empty() {
            // Try to find any timestamp in the page
            let page_text = document.root_element().text().collect::<Vec<_>>().join(" ");
            let ts = parse_fb_date(&page_text).unwrap_or_else(chrono::Utc::now);
            let content_text = album_name
                .map(|a| format!("{} - {} media", a, media_urls.len()))
                .unwrap_or_else(|| format!("{} media item(s)", media_urls.len()));

            posts.push(ParsedPost {
                content_text,
                display_name: album_name.map(|a| a.to_string()),
                action_text: None,
                group_name: None,
                link_url: None,
                link_title: None,
                original_ts: ts,
                media_urls,
            });
        }
    }

    posts
}

// ─── JSON parsing ──────────────────────────────────────────────────────────
/// Extract posts from JSON format (older Facebook exports).
fn extract_posts_from_json(json_val: &serde_json::Value, _errors: &mut Vec<String>) -> Vec<ParsedPost> {
    let mut posts = Vec::new();

    let posts_data: Vec<serde_json::Value> = if let Some(items) = json_val.get("posts").and_then(|v| v.as_array()) {
        items.clone()
    } else if let Some(items) = json_val.get("status_updates").and_then(|v| v.as_array()) {
        items.clone()
    } else if let Some(arr) = json_val.as_array() {
        arr.clone()
    } else if json_val.is_object() {
        let mut combined = Vec::new();
        if let Some(p) = json_val.get("posts").and_then(|v| v.as_array()) { combined.extend(p.clone()); }
        if let Some(p) = json_val.get("status_updates").and_then(|v| v.as_array()) { combined.extend(p.clone()); }
        combined
    } else {
        vec![json_val.clone()]
    };

    for post_val in &posts_data {
        let content_text = post_val.get("post")
            .or_else(|| post_val.get("content"))
            .or_else(|| post_val.get("text"))
            .or_else(|| post_val.get("title"))
            .or_else(|| {
                post_val.get("attachments")
                    .and_then(|v| v.as_array())
                    .and_then(|arr| arr.first())
                    .and_then(|att| att.get("data"))
                    .and_then(|v| v.as_array())
                    .and_then(|arr| arr.first())
                    .and_then(|data| data.get("post"))
            })
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        if content_text.trim().is_empty() { continue; }

        let original_ts = post_val.get("timestamp")
            .or_else(|| post_val.get("update_timestamp"))
            .and_then(parse_fb_timestamp)
            .unwrap_or_else(chrono::Utc::now);

        posts.push(ParsedPost { content_text, display_name: None, action_text: None, group_name: None, link_url: None, link_title: None, original_ts, media_urls: vec![] });
    }
    posts
}

// ─── Media extraction ──────────────────────────────────────────────────────

/// Extract media files from the ZIP to ./uploads/import/.
/// Returns a set of URL paths that were extracted.
fn extract_media_from_zip(zip: &mut zip::ZipArchive<std::fs::File>, _user_id: Uuid, _errors: &mut Vec<String>) -> Vec<(String, String)> {
    let mut extracted = Vec::new();
    let prefix = "your_facebook_activity/posts/media/";
    let base_uploads = "./uploads/import";

    let _ = std::fs::create_dir_all(base_uploads);

    for i in 0..zip.len() {
        let name = {
            let entry = match zip.by_index(i) {
                Ok(e) => e,
                Err(_) => continue,
            };
            entry.name().to_string()
        };

        // Look for ANY path segment that contains "posts/media/" or "media/"
        let media_idx = if let Some(idx) = name.find(prefix) {
            idx
        } else if let Some(idx) = name.find("/media/") {
            idx + 1  // start from "media/"
        } else {
            continue;
        };

        let relative = &name[media_idx + prefix.len()..];  // e.g. "Coverphotos_O-AmGVHypQ/xxx.jpg"
        if relative.is_empty() || name.ends_with('/') { continue; }

        // Skip sticker files — these are UI elements, not user photos
        if relative.contains("stickers_used/") { continue; }

        let dest_dir = format!("{}/{}", base_uploads, std::path::Path::new(relative).parent().unwrap_or(std::path::Path::new("")).display());
        let dest_path = format!("{}/{}", base_uploads, relative);

        let _ = std::fs::create_dir_all(&dest_dir);

        if let Ok(mut src) = zip.by_index(i)
            && let Ok(mut file) = std::fs::File::create(&dest_path)
                && std::io::copy(&mut src, &mut file).is_ok() {
                    let storage_url = format!("/uploads/import/{}", relative);
                    extracted.push((dest_path, storage_url));
                }
    }

    extracted
}

// ─── Main import handler ───────────────────────────────────────────────────

/// Public entry point for unified import — processes a temp ZIP file path.
pub async fn import_facebook_archive_from_path(
    state: &AppState,
    user_id: Uuid,
    temp_path: &str,
) -> Result<(usize, String, Vec<String>), AppError> {
    let session = db::imports::ImportRow::create(&state.db, user_id, "facebook")
        .await
        .map_err(AppError::Database)?;

    db::imports::ImportRow::start(&state.db, session.id).await.ok();

    let mut errors: Vec<String> = Vec::new();

    // ---- Phase 1: Extract media from ZIP ----
    let std_file = match std::fs::File::open(temp_path) {
        Ok(f) => f,
        Err(e) => return Err(AppError::BadRequest(format!("Failed to open file: {}", e))),
    };
    let mut archive = match zip::ZipArchive::new(std_file) {
        Ok(a) => a,
        Err(e) => return Err(AppError::BadRequest(format!("Invalid ZIP: {}", e))),
    };

    let extracted_media = extract_media_from_zip(&mut archive, user_id, &mut errors);
    if !extracted_media.is_empty() {
        errors.push(format!("Extracted {} media files", extracted_media.len()));
    }

    // Create MediaRow entries for extracted media
    let mut _media_count = 0usize;
    for (file_path, storage_url) in &extracted_media {
        let mime = if file_path.ends_with(".mp4") || file_path.ends_with(".mov") {
            "video/mp4"
        } else if file_path.ends_with(".webp") {
            "image/webp"
        } else if file_path.ends_with(".png") {
            "image/png"
        } else {
            "image/jpeg"
        };
        if let Ok(file_meta) = std::fs::metadata(file_path) {
            let _ = crate::db::media::MediaRow::create_for_user(
                &state.db, user_id, storage_url, None, mime,
                None, None, None, Some(file_meta.len() as i64),
            ).await;
            _media_count += 1;
        }
    }

    // ---- Phase 2: Parse posts from ZIP ----
    let mut parsed_posts: Vec<ParsedPost> = Vec::new();

    drop(archive);
    let std_file = match std::fs::File::open(temp_path) {
        Ok(f) => f,
        Err(e) => return Err(AppError::BadRequest(format!("Failed to re-open file: {}", e))),
    };
    let mut archive = match zip::ZipArchive::new(std_file) {
        Ok(a) => a,
        Err(e) => return Err(AppError::BadRequest(format!("Invalid ZIP (re-open): {}", e))),
    };

    // JSON files
    for i in 0..archive.len() {
        let path = {
            let entry = match archive.by_index(i) { Ok(e) => e, Err(_) => continue };
            entry.name().to_string()
        };
        if !path.contains("posts") || !path.ends_with(".json") || path.contains("comments") { continue; }

        let content = {
            let mut entry = match archive.by_index(i) { Ok(e) => e, Err(_) => continue };
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf).ok();
            buf
        };
        if content.is_empty() { continue; }

        let json_val: serde_json::Value = match serde_json::from_slice(&content) {
            Ok(v) => v,
            Err(e) => { errors.push(format!("JSON parse error in {}: {}", path, e)); continue; }
        };
        parsed_posts.extend(extract_posts_from_json(&json_val, &mut errors));
    }

    // HTML files: process all post/photo/video/album/group files
    for i in 0..archive.len() {
        let path = {
            let entry = match archive.by_index(i) { Ok(e) => e, Err(_) => continue };
            entry.name().to_string()
        };
        if !path.ends_with(".html") { continue; }
        // Skip known non-content files
        let hard_skip = [
            "media_used_for", "edits_you", "content_sharing", "trash",
            "posts_on_other", "places_you_have", "visual_search", "fundraiser",
            "anonymous_posts",
        ];
        if hard_skip.iter().any(|p| path.contains(p)) { continue; }

        let content = {
            let mut entry = match archive.by_index(i) { Ok(e) => e, Err(_) => continue };
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf).ok();
            buf
        };
        if content.is_empty() { continue; }
        let html = String::from_utf8_lossy(&content);

        // Route to the appropriate parser based on file type
        if path.contains("group_posts_and_comments") {
            // Group posts have timeline-like structure with group names
            parsed_posts.extend(extract_posts_from_html(&html, &mut errors));
        } else if path.contains("your_photos") || path.contains("uncategorized_photos") {
            // Photo gallery files
            parsed_posts.extend(extract_media_posts_from_html(&html, Some("Photos")));
        } else if path.contains("your_videos") {
            // Video gallery files
            parsed_posts.extend(extract_media_posts_from_html(&html, Some("Videos")));
        } else if path.contains("album/") {
            // Album files — extract album name from path
            let album_name = path
                .split('/')
                .find(|seg| seg.starts_with("album_") || seg.starts_with("album-"))
                .or_else(|| {
                    // Try to get the path segment after "album/"
                    let parts: Vec<&str> = path.split("album/").collect();
                    if parts.len() > 1 {
                        parts[1].split('/').next()
                    } else {
                        None
                    }
                })
                .map(|s| {
                    // Decode URL encoding and strip extension
                    let decoded = s.replace("%20", " ").replace("_", " ").replace(".html", "");
                    decoded.trim().to_string()
                });
            parsed_posts.extend(extract_media_posts_from_html(&html, album_name.as_deref()));
        } else {
            // Default: timeline posts
            parsed_posts.extend(extract_posts_from_html(&html, &mut errors));
        }
    }

    drop(archive);

    // ---- Phase 2b: Deduplicate posts ----
    // The same post may appear in multiple HTML files (timeline, group feed, album, etc.)
    // Use a HashMap: key = fingerprint, value = post (keep best version)
    let mut dedup_map: std::collections::HashMap<String, ParsedPost> = std::collections::HashMap::new();
    for post in parsed_posts.iter() {
        // Fingerprint: timestamp + first media filename (same media at same time = same post)
        let ts_secs = post.original_ts.timestamp();
        let fingerprint = if let Some(first_media) = post.media_urls.first() {
            let filename = first_media.rsplit('/').next().unwrap_or(first_media);
            format!("{}|{}", ts_secs, filename)
        } else {
            // No media: use timestamp + first 200 chars of cleaned text
            let text_prefix: String = post.content_text.chars().take(200).collect();
            format!("{}|{}", ts_secs, text_prefix)
        };

        // When keeping duplicates, prefer the one with MORE media_urls
        if let Some(existing) = dedup_map.get(&fingerprint) {
            if post.media_urls.len() > existing.media_urls.len() {
                dedup_map.insert(fingerprint, post.clone());
            }
        } else {
            dedup_map.insert(fingerprint, post.clone());
        }
    }

    let deduped_posts: Vec<ParsedPost> = dedup_map.into_values().collect();
    let removed_count = parsed_posts.len() - deduped_posts.len();
    if removed_count > 0 {
        errors.push(format!(
            "Dedup: removed {} duplicate posts ({} unique remaining)",
            removed_count,
            deduped_posts.len()
        ));
    }

    // ---- Phase 3: Insert into DB ----
    let mut imported = 0usize;
    for post in deduped_posts {
            let content_obj = serde_json::json!({
                "text": post.content_text,
                "display_name": post.display_name,
                "action_text": post.action_text,
                "group_name": post.group_name,
                "link_url": post.link_url,
                "link_title": post.link_title,
                "media_urls": post.media_urls,
            });

        match db::posts::PostRow::create(
            &state.db, user_id, "facebook", None, None, &content_obj, "short",
            None, None, post.original_ts, true, Some(session.id), "public",
        ).await {
            Ok(_) => imported += 1,
            Err(e) => errors.push(format!("DB insert error: {}", e)),
        }
    }

    if imported > 0 {
        db::imports::ImportRow::complete(&state.db, session.id, imported as i32, 0).await.ok();
    } else {
        db::imports::ImportRow::fail(
            &state.db, session.id, &format!("No posts imported. Errors: {}", errors.join("; "))).await.ok();
    }

    Ok((imported, session.id.to_string(), errors))
}

/// Streaming variant of `import_facebook_archive_from_path`.
/// Synchronous parsing — designed to run in a std::thread, NOT in the tokio runtime.
/// Sends events through a std::sync::mpsc channel as it parses.
/// Returns (deduped_posts, errors) for the caller to do DB inserts.
pub fn parse_facebook_archive_sync(
    temp_path: &str,
    tx: &crate::api::import::StdSyncSender,
) -> (Vec<ParsedPost>, Vec<String>) {
    let mut errors: Vec<String> = Vec::new();

    let send = |val: serde_json::Value| {
        let _ = tx.send(val.to_string());
    };

    let base_uploads = "./uploads/import";
    let _ = std::fs::create_dir_all(base_uploads);

    send(serde_json::json!({"type":"phase","phase":"scanning_archive","total":0}));

    let std_file = match std::fs::File::open(temp_path) {
        Ok(f) => f,
        Err(e) => {
            send(serde_json::json!({"type":"error","message":format!("Failed to open file: {}", e)}));
            return (vec![], vec![format!("Failed to open file: {}", e)]);
        }
    };
    let mut archive = match zip::ZipArchive::new(std_file) {
        Ok(a) => a,
        Err(e) => {
            send(serde_json::json!({"type":"error","message":format!("Invalid ZIP: {}", e)}));
            return (vec![], vec![format!("Invalid ZIP: {}", e)]);
        }
    };

    let tracker_categories: &[(&str, &[&str])] = &[
        ("ad_preferences", &["ad_preferences", "advertisers"]),
        ("off_facebook_activity", &["off_facebook_activity", "your_off_facebook_activity"]),
        ("apps_and_websites", &["apps_and_websites"]),
        ("location_history", &["location_history", "location"]),
        ("search_history", &["search_history"]),
        ("device_info", &["device_info"]),
        ("account_activity", &["account_activity"]),
    ];

    let streaming_hard_skip: &[&str] = &[
        "media_used_for", "edits_you", "content_sharing", "trash",
        "posts_on_other", "places_you_have", "visual_search", "fundraiser",
        "anonymous_posts",
        "profile_information", "security_and_login_information",
        "contact_info", "peer_group", "friend_lists", "friends_and_followers",
        "messages", "pokes", "account_management", "preferences", "about_you",
        "your_activity_history", "your_activity_time_spent",
    ];

    let max_file_size: u64 = 100 * 1024 * 1024;
    let total_entries = archive.len() as u64;
    let mut html_files: Vec<(usize, String)> = Vec::new();
    let mut json_files: Vec<usize> = Vec::new();
    let mut media_count = 0u64;
    let mut scan_progress = 0u64;
    let mut zip_index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();

    // Detect the top-level directory prefix (e.g. "facebook-rabiezaater-2025-01-12-TwiR2QHB/")
    let mut zip_prefix: String = String::new();
    for i in 0..archive.len() {
        let name = match archive.by_index(i) { Ok(e) => e.name().to_string(), Err(_) => continue };
        if name.contains("your_facebook_activity/posts/") {
            if let Some(prefix_end) = name.find("your_facebook_activity/") {
                zip_prefix = name[..prefix_end].to_string();
            }
            break;
        }
    }

    for i in 0..archive.len() {
        scan_progress += 1;
        if scan_progress % 500 == 0 || scan_progress == total_entries {
            send(serde_json::json!({"type":"phase","phase":"scanning_archive","total":total_entries,"progress":scan_progress}));
        }

        let (name, size) = {
            let entry = match archive.by_index(i) { Ok(e) => e, Err(_) => continue };
            (entry.name().to_string(), entry.size())
        };

        zip_index.insert(name.clone(), i);

        for (category, patterns) in tracker_categories {
            if patterns.iter().any(|p| name.contains(p)) {
                send(serde_json::json!({"type":"tracker","category":category,"filename":name.clone(),"count":1}));
                break;
            }
        }

        if name.contains("/media/") && !name.ends_with('/') && !name.contains("stickers_used/") {
            media_count += 1;
        }

        // Only parse HTML files under your_facebook_activity/posts/ — skip everything else
        if name.ends_with(".html") && size <= max_file_size
            && name.contains("your_facebook_activity/posts/")
            && !streaming_hard_skip.iter().any(|p| name.contains(p))
        {
            html_files.push((i, name.clone()));
        }

        if name.contains("posts") && name.ends_with(".json") && !name.contains("comments") && size <= max_file_size {
            json_files.push(i);
        }
    }

    send(serde_json::json!({"type":"phase","phase":"archive_scanned","media_count":media_count,"html_files":html_files.len(),"json_files":json_files.len()}));

    // ---- Phase 2: Parse posts ----
    send(serde_json::json!({"type":"phase","phase":"parsing_posts","total":html_files.len() + json_files.len()}));

    let mut parsed_posts: Vec<ParsedPost> = Vec::new();
    let max_posts = 10000usize;

    for &i in &json_files {
        if parsed_posts.len() >= max_posts { break; }
        let mut entry = match archive.by_index(i) { Ok(e) => e, Err(_) => continue };
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).ok();
        if buf.is_empty() { continue; }

        let json_val: serde_json::Value = match serde_json::from_slice(&buf) {
            Ok(v) => v,
            Err(e) => { errors.push(format!("JSON parse error: {}", e)); continue; }
        };
        for post in extract_posts_from_json(&json_val, &mut errors) {
            if parsed_posts.len() >= max_posts { break; }
            let idx = parsed_posts.len() + 1;
            send(serde_json::json!({
                "type":"post",
                "title":post.content_text.chars().take(100).collect::<String>(),
                "timestamp":post.original_ts.to_rfc3339(),
                "media_count":post.media_urls.len(),
                "index":idx,
            }));
            parsed_posts.push(post);
        }
    }

    let mut html_file_idx = 0usize;
    for (i, path) in &html_files {
        if parsed_posts.len() >= max_posts { break; }
        html_file_idx += 1;
        if html_file_idx % 5 == 0 {
            send(serde_json::json!({"type":"phase","phase":"parsing_posts","total":html_files.len() + json_files.len(),"progress":html_file_idx + json_files.len()}));
        }

        let mut entry = match archive.by_index(*i) { Ok(e) => e, Err(_) => continue };
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).ok();
        if buf.is_empty() { continue; }
        let html = String::from_utf8_lossy(&buf);

        let new_posts: Vec<ParsedPost> = if path.contains("group_posts_and_comments") {
            extract_posts_from_html(&html, &mut errors)
        } else if path.contains("your_photos") || path.contains("uncategorized_photos") {
            extract_media_posts_from_html(&html, Some("Photos"))
        } else if path.contains("your_videos") {
            extract_media_posts_from_html(&html, Some("Videos"))
        } else if path.contains("album/") {
            let album_name = path.rsplit('/').nth(1).map(|s| s.replace("%20", " ").replace("_", " ").replace(".html", ""));
            extract_media_posts_from_html(&html, album_name.as_deref())
        } else {
            extract_posts_from_html(&html, &mut errors)
        };

        for post in new_posts {
            if parsed_posts.len() >= max_posts { break; }
            let idx = parsed_posts.len() + 1;
            send(serde_json::json!({
                "type":"post",
                "title":post.content_text.chars().take(100).collect::<String>(),
                "timestamp":post.original_ts.to_rfc3339(),
                "media_count":post.media_urls.len(),
                "index":idx,
            }));
            parsed_posts.push(post);
        }
    }

    // ---- Phase 2b: Deduplicate ----
    send(serde_json::json!({"type":"phase","phase":"deduplicating","total":parsed_posts.len()}));

    let mut dedup_map: std::collections::HashMap<String, ParsedPost> = std::collections::HashMap::new();
    for post in parsed_posts.iter() {
        let ts_secs = post.original_ts.timestamp();
        let fingerprint = if let Some(first_media) = post.media_urls.first() {
            let filename = first_media.rsplit('/').next().unwrap_or(first_media);
            format!("{}|{}", ts_secs, filename)
        } else {
            let text_prefix: String = post.content_text.chars().take(200).collect();
            format!("{}|{}", ts_secs, text_prefix)
        };

        if let Some(existing) = dedup_map.get(&fingerprint) {
            if post.media_urls.len() > existing.media_urls.len() {
                dedup_map.insert(fingerprint, post.clone());
            }
        } else {
            dedup_map.insert(fingerprint, post.clone());
        }
    }

    let deduped_posts: Vec<ParsedPost> = dedup_map.into_values().collect();
    let removed_count = parsed_posts.len() - deduped_posts.len();
    if removed_count > 0 {
        errors.push(format!("Dedup: removed {} duplicates ({} remaining)", removed_count, deduped_posts.len()));
    }

    // ---- Phase 2c: Extract ONLY referenced media ----
    send(serde_json::json!({"type":"phase","phase":"extracting_media","total":deduped_posts.len()}));

    let mut referenced_media: std::collections::HashSet<String> = std::collections::HashSet::new();
    for post in &deduped_posts {
        for url in &post.media_urls {
            if let Some(relative) = url.strip_prefix("/uploads/import/") {
                referenced_media.insert(format!("{}your_facebook_activity/posts/media/{}", zip_prefix, relative));
            }
        }
    }

    if !referenced_media.is_empty() {
        let file = match std::fs::File::open(temp_path) {
            Ok(f) => f,
            Err(e) => {
                errors.push(format!("Media extraction failed: {}", e));
                return (deduped_posts, errors);
            }
        };
        let mut archive2 = match zip::ZipArchive::new(file) {
            Ok(a) => a,
            Err(e) => {
                errors.push(format!("Media extraction failed: {}", e));
                return (deduped_posts, errors);
            }
        };

        let mut media_idx = 0u64;
        for media_path in &referenced_media {
            let idx = match zip_index.get(media_path) {
                Some(&i) => i,
                None => continue,
            };

            let name = media_path.clone();
            let relative = name.strip_prefix(&format!("{}your_facebook_activity/posts/media/", zip_prefix))
                .unwrap_or(name.strip_prefix("your_facebook_activity/posts/media/").unwrap_or(&name));
            if relative.is_empty() || name.ends_with('/') { continue; }

            let dest_dir = format!("{}/{}", base_uploads, std::path::Path::new(relative).parent().unwrap_or(std::path::Path::new("")).display());
            let dest_path = format!("{}/{}", base_uploads, relative);
            let _ = std::fs::create_dir_all(&dest_dir);

            if let Ok(mut src) = archive2.by_index(idx)
                && let Ok(mut file) = std::fs::File::create(&dest_path)
                && std::io::copy(&mut src, &mut file).is_ok() {
                media_idx += 1;
                let category = if name.ends_with(".mp4") || name.ends_with(".mov") { "video" } else { "photo" };
                let filename = relative.rsplit('/').next().unwrap_or(relative);
                send(serde_json::json!({"type":"media","category":category,"filename":filename,"index":media_idx}));
            }
        }
        errors.push(format!("Extracted {} referenced media files", media_idx));
    }

    (deduped_posts, errors)
}

/// Processes the ZIP archive and sends SSE events over the provided channel.
/// Performance fixes: skips >50MB files, caps at 10K posts, skips individual MediaRow creation,
/// and skips more non-content HTML files aggressively.
pub async fn import_facebook_archive_streaming(
    state: &AppState,
    user_id: Uuid,
    temp_path: &str,
    tx: tokio::sync::mpsc::UnboundedSender<String>,
) {
    let mut errors: Vec<String> = Vec::new();

    let send = |val: serde_json::Value| {
        let _ = tx.send(val.to_string());
    };

    let base_uploads = "./uploads/import";
    let _ = std::fs::create_dir_all(base_uploads);

    // ---- Phase 1: Scan ZIP — count media, detect trackers, identify HTML/JSON files ----
    send(serde_json::json!({"type":"phase","phase":"scanning_archive","total":0}));

    let std_file = match std::fs::File::open(temp_path) {
        Ok(f) => f,
        Err(e) => {
            send(serde_json::json!({"type":"error","message":format!("Failed to open file: {}", e)}));
            send(serde_json::json!({"type":"complete","imported":0,"errors":vec![format!("Failed to open file: {}", e)]}));
            return;
        }
    };
    let mut archive = match zip::ZipArchive::new(std_file) {
        Ok(a) => a,
        Err(e) => {
            send(serde_json::json!({"type":"error","message":format!("Invalid ZIP: {}", e)}));
            send(serde_json::json!({"type":"complete","imported":0,"errors":vec![format!("Invalid ZIP: {}", e)]}));
            return;
        }
    };

    let tracker_categories: &[(&str, &[&str])] = &[
        ("ad_preferences", &["ad_preferences", "advertisers"]),
        ("off_facebook_activity", &["off_facebook_activity", "your_off_facebook_activity"]),
        ("apps_and_websites", &["apps_and_websites"]),
        ("location_history", &["location_history", "location"]),
        ("search_history", &["search_history"]),
        ("device_info", &["device_info"]),
        ("account_activity", &["account_activity"]),
    ];

    let streaming_hard_skip: &[&str] = &[
        "media_used_for", "edits_you", "content_sharing", "trash",
        "posts_on_other", "places_you_have", "visual_search", "fundraiser",
        "anonymous_posts",
        "profile_information", "security_and_login_information",
        "contact_info", "peer_group", "friend_lists", "friends_and_followers",
        "messages", "pokes", "account_management", "preferences", "about_you",
        "your_activity_history", "your_activity_time_spent",
    ];

    let max_file_size: u64 = 50 * 1024 * 1024;
    let mut html_files: Vec<(usize, String)> = Vec::new();
    let mut json_files: Vec<usize> = Vec::new();
    let mut media_count = 0u64;
    let total_entries = archive.len();
    let mut scan_progress = 0u64;

    for i in 0..total_entries {
        scan_progress += 1;
        if scan_progress % 500 == 0 {
            send(serde_json::json!({"type":"phase","phase":"scanning_archive","total":total_entries,"progress":scan_progress}));
        }

        let (name, size) = {
            let entry = match archive.by_index(i) { Ok(e) => e, Err(_) => continue };
            (entry.name().to_string(), entry.size())
        };

        // Detect trackers
        for (category, patterns) in tracker_categories {
            if patterns.iter().any(|p| name.contains(p)) {
                send(serde_json::json!({"type":"tracker","category":category,"filename":name.clone(),"count":1}));
                break;
            }
        }

        // Count media files
        if name.contains("/media/") && !name.ends_with('/') && !name.contains("stickers_used/") {
            media_count += 1;
        }

        // Collect HTML files for parsing
        if name.ends_with(".html") && size <= max_file_size && !streaming_hard_skip.iter().any(|p| name.contains(p)) {
            html_files.push((i, name.clone()));
        }

        // Collect JSON post files
        if name.contains("posts") && name.ends_with(".json") && !name.contains("comments") && size <= max_file_size {
            json_files.push(i);
        }
    }

    send(serde_json::json!({"type":"phase","phase":"archive_scanned","media_count":media_count,"html_files":html_files.len(),"json_files":json_files.len()}));

    // ---- Phase 2: Parse posts from HTML/JSON ----
    send(serde_json::json!({"type":"phase","phase":"parsing_posts","total":html_files.len() + json_files.len()}));

    let mut parsed_posts: Vec<ParsedPost> = Vec::new();
    let max_posts = 10000usize;

    // JSON files first
    for &i in &json_files {
        if parsed_posts.len() >= max_posts { break; }
        let mut entry = match archive.by_index(i) { Ok(e) => e, Err(_) => continue };
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).ok();
        if buf.is_empty() { continue; }

        let json_val: serde_json::Value = match serde_json::from_slice(&buf) {
            Ok(v) => v,
            Err(e) => {
                errors.push(format!("JSON parse error: {}", e));
                continue;
            }
        };
        for post in extract_posts_from_json(&json_val, &mut errors) {
            if parsed_posts.len() >= max_posts { break; }
            let idx = parsed_posts.len() + 1;
            send(serde_json::json!({
                "type":"post",
                "title":post.content_text.chars().take(100).collect::<String>(),
                "timestamp":post.original_ts.to_rfc3339(),
                "media_count":post.media_urls.len(),
                "index":idx,
            }));
            parsed_posts.push(post);
        }
    }

    // HTML files
    for (i, path) in &html_files {
        if parsed_posts.len() >= max_posts { break; }

        let mut entry = match archive.by_index(*i) { Ok(e) => e, Err(_) => continue };
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).ok();
        if buf.is_empty() { continue; }
        let html = String::from_utf8_lossy(&buf);

        let new_posts: Vec<ParsedPost> = if path.contains("group_posts_and_comments") {
            extract_posts_from_html(&html, &mut errors)
        } else if path.contains("your_photos") || path.contains("uncategorized_photos") {
            extract_media_posts_from_html(&html, Some("Photos"))
        } else if path.contains("your_videos") {
            extract_media_posts_from_html(&html, Some("Videos"))
        } else if path.contains("album/") {
            let album_name = path.rsplit('/').nth(1).map(|s| s.replace("%20", " ").replace("_", " ").replace(".html", ""));
            extract_media_posts_from_html(&html, album_name.as_deref())
        } else {
            extract_posts_from_html(&html, &mut errors)
        };

        for post in new_posts {
            if parsed_posts.len() >= max_posts { break; }
            let idx = parsed_posts.len() + 1;
            send(serde_json::json!({
                "type":"post",
                "title":post.content_text.chars().take(100).collect::<String>(),
                "timestamp":post.original_ts.to_rfc3339(),
                "media_count":post.media_urls.len(),
                "index":idx,
            }));
            parsed_posts.push(post);
        }

        // No yield — the archive is not Send, so we can't yield in an async context
        // that requires Send. Processing is synchronous but fast per file.
    }

    // Archive is still open — we'll reuse it for media extraction later
    // Don't drop it yet

    // ---- Phase 2b: Deduplicate ----
    send(serde_json::json!({"type":"phase","phase":"deduplicating","total":parsed_posts.len()}));

    let mut dedup_map: std::collections::HashMap<String, ParsedPost> = std::collections::HashMap::new();
    for post in parsed_posts.iter() {
        let ts_secs = post.original_ts.timestamp();
        let fingerprint = if let Some(first_media) = post.media_urls.first() {
            let filename = first_media.rsplit('/').next().unwrap_or(first_media);
            format!("{}|{}", ts_secs, filename)
        } else {
            let text_prefix: String = post.content_text.chars().take(200).collect();
            format!("{}|{}", ts_secs, text_prefix)
        };

        if let Some(existing) = dedup_map.get(&fingerprint) {
            if post.media_urls.len() > existing.media_urls.len() {
                dedup_map.insert(fingerprint, post.clone());
            }
        } else {
            dedup_map.insert(fingerprint, post.clone());
        }
    }

    let deduped_posts: Vec<ParsedPost> = dedup_map.into_values().collect();
    let removed_count = parsed_posts.len() - deduped_posts.len();
    if removed_count > 0 {
        errors.push(format!("Dedup: removed {} duplicates ({} remaining)", removed_count, deduped_posts.len()));
    }

    // ---- Phase 2c: Extract ONLY referenced media ----
    send(serde_json::json!({"type":"phase","phase":"extracting_media","total":deduped_posts.len()}));

    let mut referenced_media: std::collections::HashSet<String> = std::collections::HashSet::new();
    for post in &deduped_posts {
        for url in &post.media_urls {
            // Convert URL back to ZIP path
            if let Some(relative) = url.strip_prefix("/uploads/import/") {
                referenced_media.insert(format!("your_facebook_activity/posts/media/{}", relative));
            }
        }
    }

    // Done with the parsing archive — drop it before re-opening for media
    drop(archive);

    if !referenced_media.is_empty() {
        let std_file = match std::fs::File::open(temp_path) {
            Ok(f) => f,
            Err(e) => {
                send(serde_json::json!({"type":"error","message":format!("Failed to re-open for media: {}", e)}));
                errors.push(format!("Media extraction failed: {}", e));
                send(serde_json::json!({"type":"complete","imported":0,"errors":errors}));
                return;
            }
        };
        let mut archive = match zip::ZipArchive::new(std_file) {
            Ok(a) => a,
            Err(e) => {
                send(serde_json::json!({"type":"error","message":format!("Failed to re-open ZIP: {}", e)}));
                errors.push(format!("Media extraction failed: {}", e));
                send(serde_json::json!({"type":"complete","imported":0,"errors":errors}));
                return;
            }
        };

        let mut media_idx = 0u64;
        for i in 0..archive.len() {
            let name = {
                let entry = match archive.by_index(i) { Ok(e) => e, Err(_) => continue };
                entry.name().to_string()
            };
            if !referenced_media.contains(&name) { continue; }

            let relative = name.strip_prefix("your_facebook_activity/posts/media/").unwrap_or(&name);
            if relative.is_empty() || name.ends_with('/') { continue; }

            let dest_dir = format!("{}/{}", base_uploads, std::path::Path::new(relative).parent().unwrap_or(std::path::Path::new("")).display());
            let dest_path = format!("{}/{}", base_uploads, relative);
            let _ = std::fs::create_dir_all(&dest_dir);

            if let Ok(mut src) = archive.by_index(i)
                && let Ok(mut file) = std::fs::File::create(&dest_path)
                && std::io::copy(&mut src, &mut file).is_ok() {
                media_idx += 1;
                let category = if name.ends_with(".mp4") || name.ends_with(".mov") { "video" } else { "photo" };
                let filename = relative.rsplit('/').next().unwrap_or(relative);
                send(serde_json::json!({"type":"media","category":category,"filename":filename,"index":media_idx}));
            }
        }
        errors.push(format!("Extracted {} referenced media files", media_idx));
    }

    // ---- Phase 3: Insert into DB ----
    send(serde_json::json!({"type":"phase","phase":"inserting","total":deduped_posts.len()}));

    let session = match db::imports::ImportRow::create(&state.db, user_id, "facebook").await {
        Ok(s) => s,
        Err(e) => {
            send(serde_json::json!({"type":"error","message":format!("Failed to create import session: {}", e)}));
            send(serde_json::json!({"type":"complete","imported":0,"errors":errors}));
            return;
        }
    };

    db::imports::ImportRow::start(&state.db, session.id).await.ok();

    let mut imported = 0usize;
    for post in &deduped_posts {
        let content_obj = serde_json::json!({
            "text": post.content_text,
            "display_name": post.display_name,
            "action_text": post.action_text,
            "group_name": post.group_name,
            "link_url": post.link_url,
            "link_title": post.link_title,
            "media_urls": post.media_urls,
        });

        match db::posts::PostRow::create(
            &state.db, user_id, "facebook", None, None, &content_obj, "short",
            None, None, post.original_ts, true, Some(session.id), "public",
        ).await {
            Ok(_) => imported += 1,
            Err(e) => {
                let msg = format!("DB insert error: {}", e);
                errors.push(msg.clone());
                if errors.len() < 10 {
                    send(serde_json::json!({"type":"error","message":msg}));
                }
            }
        }
    }

    if imported > 0 {
        db::imports::ImportRow::complete(&state.db, session.id, imported as i32, 0).await.ok();
    } else {
        db::imports::ImportRow::fail(
            &state.db, session.id, &format!("No posts imported. Errors: {}", errors.join("; "))).await.ok();
    }

    send(serde_json::json!({"type":"complete","imported":imported,"errors":errors}));
}

async fn import_facebook_archive(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<Json<ImportResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let temp_path = format!("/tmp/bytescape_fb_{}.zip", Uuid::new_v4());
    let mut temp_file = tokio::fs::File::create(&temp_path).await
        .map_err(|e| AppError::Internal(format!("Failed to create temp file: {}", e)))?;

    let mut found_field = false;
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Multipart error: {}", e)))?
    {
        if field.name() == Some("file") {
            found_field = true;
            while let Some(chunk) = field
                .chunk()
                .await
                .map_err(|e| AppError::BadRequest(format!("Stream error: {}", e)))?
            {
                temp_file.write_all(&chunk).await
                    .map_err(|e| AppError::Internal(format!("Write error: {}", e)))?;
            }
            break;
        }
    }

    if !found_field {
        tokio::fs::remove_file(&temp_path).await.ok();
        return Err(AppError::BadRequest("No file provided".into()));
    }

    // Flush temp file to disk before handing off to sync reader
    temp_file.sync_all().await
        .map_err(|e| AppError::Internal(format!("Failed to flush temp file: {}", e)))?;

    let (imported, session_id, errors) = import_facebook_archive_from_path(&state, user_id, &temp_path).await?;

    tokio::fs::remove_file(&temp_path).await.ok();

    Ok(Json(ImportResponse { imported, session_id, errors }))
}


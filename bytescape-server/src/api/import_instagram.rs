//! Instagram GDPR archive JSON parser (FR-2).
//!
//! Instagram's "Download Your Information" export stores posts as a series of
//! `content/posts_N.json` files (plus `content/reels_N.json` and
//! `content/stories_N.json`). Each file is an array of post entries:
//!
//! ```json
//! [ {
//!     "media": [
//!         { "uri": "posts/202001/1234_5678_n.jpg", "creation_timestamp": 1578000000 }
//!     ],
//!     "title": "Caption text",
//!     "taken_at": 1578000000
//! } ]
//! ```
//!
//! Contacts live in `followers_1.json` / `following.json`:
//!
//! ```json
//! { "relationships_followers": [
//!     { "string_list_data": [ { "value": "someuser", "timestamp": 1578000000 } ] }
//! ] }
//! ```
//!
//! This module is pure JSON parsing — no I/O — so it is unit-testable without
//! a database or ZIP fixture.

use serde_json::Value;

/// A single Instagram post extracted from a `content/posts_N.json` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedInstagramPost {
    /// Unix epoch seconds when the post was originally created.
    pub timestamp: i64,
    /// Post caption (empty when the post has no caption).
    pub text: String,
    /// Media URIs referenced by the post (relative paths inside the archive).
    pub media_uris: Vec<String>,
}

/// A single contact (follower/following) extracted from the archive's
/// `followers_*.json` / `following.json` files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedInstagramContact {
    /// The platform username (e.g. `someuser`).
    pub username: String,
    /// Unix epoch seconds when the relationship was recorded, when present.
    pub timestamp: Option<i64>,
}

/// Parse one `content/posts_N.json` (or `reels_N.json` / `stories_N.json`)
/// file's contents into post entries.
///
/// Returns an empty vec for malformed input (the caller logs and continues,
/// mirroring the per-item-error contract in the import spec).
pub fn parse_posts_file(json: &str) -> Vec<ParsedInstagramPost> {
    let Ok(root) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };

    let entries = match &root {
        Value::Array(items) => items.as_slice(),
        Value::Object(map) => match map.get("data") {
            Some(Value::Array(items)) => items.as_slice(),
            _ => return Vec::new(),
        },
        _ => return Vec::new(),
    };

    let mut posts = Vec::with_capacity(entries.len());
    for entry in entries {
        let Value::Object(obj) = entry else {
            continue;
        };

        // `taken_at` is the canonical timestamp; fall back to the first
        // media item's `creation_timestamp` (older exports only carry the
        // per-media timestamp).
        let timestamp = obj
            .get("taken_at")
            .and_then(Value::as_i64)
            .or_else(|| first_media_timestamp(obj));
        let Some(timestamp) = timestamp else {
            continue;
        };

        let text = extract_caption(obj);
        let media_uris = extract_media(obj);

        if text.is_empty() && media_uris.is_empty() {
            continue;
        }

        posts.push(ParsedInstagramPost {
            timestamp,
            text,
            media_uris,
        });
    }
    posts
}

/// Extract the caption from the `title` field (Instagram's export uses
/// `title` for the post caption).
fn extract_caption(obj: &serde_json::Map<String, Value>) -> String {
    match obj.get("title") {
        Some(Value::String(s)) => s.trim().to_string(),
        _ => String::new(),
    }
}

/// Extract media URIs from the `media` array (`media[].uri`).
fn extract_media(obj: &serde_json::Map<String, Value>) -> Vec<String> {
    let Some(Value::Array(media)) = obj.get("media") else {
        return Vec::new();
    };

    let mut uris = Vec::new();
    for item in media {
        let Value::Object(inner) = item else { continue };
        if let Some(Value::String(uri)) = inner.get("uri") {
            if !uri.is_empty() {
                uris.push(uri.clone());
            }
        }
    }
    uris
}

/// First media item's `creation_timestamp` (fallback when `taken_at` is
/// absent — older Instagram exports only timestamp each media item).
fn first_media_timestamp(obj: &serde_json::Map<String, Value>) -> Option<i64> {
    let Value::Array(media) = obj.get("media")? else {
        return None;
    };
    for item in media {
        let Value::Object(inner) = item else { continue };
        if let Some(ts) = inner.get("creation_timestamp").and_then(Value::as_i64) {
            return Some(ts);
        }
    }
    None
}

/// Parse a `followers_*.json` / `following.json` file's contents into
/// contacts. The file is an object with a `relationships_followers` /
/// `relationships_following` array; each entry carries a
/// `string_list_data[].value` username.
pub fn parse_contacts_file(json: &str) -> Vec<ParsedInstagramContact> {
    let Ok(root) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let Value::Object(map) = root else {
        return Vec::new();
    };

    let mut contacts = Vec::new();
    for key in ["relationships_followers", "relationships_following"] {
        let Some(Value::Array(entries)) = map.get(key) else {
            continue;
        };
        for entry in entries {
            let Value::Object(obj) = entry else { continue };
            let Some(Value::Array(string_list)) = obj.get("string_list_data") else {
                continue;
            };
            for item in string_list {
                let Value::Object(inner) = item else { continue };
                let Some(Value::String(username)) = inner.get("value") else {
                    continue;
                };
                let username = username.trim().to_string();
                if username.is_empty() {
                    continue;
                }
                let timestamp = inner.get("timestamp").and_then(Value::as_i64);
                contacts.push(ParsedInstagramContact { username, timestamp });
            }
        }
    }
    contacts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_photo_post_with_caption() {
        let json = r#"[
            {
                "media": [
                    {"uri": "posts/202001/1234_5678_n.jpg", "creation_timestamp": 1578000000}
                ],
                "title": "Sunset over the bay",
                "taken_at": 1578000000
            }
        ]"#;
        let posts = parse_posts_file(json);
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].timestamp, 1578000000);
        assert_eq!(posts[0].text, "Sunset over the bay");
        assert_eq!(posts[0].media_uris, vec!["posts/202001/1234_5678_n.jpg".to_string()]);
    }

    #[test]
    fn parses_video_post() {
        let json = r#"[
            {
                "media": [
                    {"uri": "videos/202001/1234_5678_n.mp4", "creation_timestamp": 1578000000}
                ],
                "title": "Check this out"
            }
        ]"#;
        let posts = parse_posts_file(json);
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].media_uris, vec!["videos/202001/1234_5678_n.mp4".to_string()]);
        // No `taken_at` → falls back to the media creation timestamp.
        assert_eq!(posts[0].timestamp, 1578000000);
    }

    #[test]
    fn parses_carousel_with_multiple_media() {
        let json = r#"[
            {
                "media": [
                    {"uri": "posts/202001/a.jpg", "creation_timestamp": 1},
                    {"uri": "posts/202001/b.jpg", "creation_timestamp": 1}
                ],
                "title": "Carousel",
                "taken_at": 1
            }
        ]"#;
        let posts = parse_posts_file(json);
        assert_eq!(posts[0].media_uris.len(), 2);
    }

    #[test]
    fn skips_empty_and_timestampless_posts() {
        let json = r#"[
            {"title": "no timestamp"},
            {"media": [{"uri": "posts/x.jpg"}], "title": ""}
        ]"#;
        let posts = parse_posts_file(json);
        assert!(posts.is_empty());
    }

    #[test]
    fn tolerates_object_wrapper_and_malformed() {
        let json = r#"{"data": [{"media": [{"uri": "posts/x.jpg", "creation_timestamp": 5}], "title": "wrapped"}]}"#;
        assert_eq!(parse_posts_file(json).len(), 1);
        assert!(parse_posts_file("not json").is_empty());
        assert!(parse_posts_file("{\"nope\": true}").is_empty());
    }

    #[test]
    fn parses_followers_and_following() {
        let followers = r#"{
            "relationships_followers": [
                {"string_list_data": [{"value": "alice", "timestamp": 1578000000}]},
                {"string_list_data": [{"value": "bob"}]}
            ]
        }"#;
        let contacts = parse_contacts_file(followers);
        assert_eq!(contacts.len(), 2);
        assert_eq!(contacts[0].username, "alice");
        assert_eq!(contacts[0].timestamp, Some(1578000000));
        assert_eq!(contacts[1].username, "bob");
        assert_eq!(contacts[1].timestamp, None);

        let following = r#"{
            "relationships_following": [
                {"string_list_data": [{"value": "carol", "timestamp": 1}]}
            ]
        }"#;
        let contacts = parse_contacts_file(following);
        assert_eq!(contacts.len(), 1);
        assert_eq!(contacts[0].username, "carol");
    }

    #[test]
    fn skips_empty_contact_entries() {
        let json = r#"{
            "relationships_followers": [
                {"string_list_data": [{"value": "  "}]},
                {"string_list_data": []},
                {"string_list_data": [{"value": "dave"}]}
            ]
        }"#;
        let contacts = parse_contacts_file(json);
        assert_eq!(contacts.len(), 1);
        assert_eq!(contacts[0].username, "dave");
    }
}

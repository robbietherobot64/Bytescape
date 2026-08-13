//! Facebook GDPR archive JSON parser (FR-1).
//!
//! Facebook's "Download Your Information" export stores posts as a series of
//! `posts/your_posts_N.json` files. Each file is an object with a `data` array
//! of post entries:
//!
//! ```json
//! { "data": [ {
//!     "timestamp": 1548950400,
//!     "data": [ { "post": "Text" }, { "update_timestamp": 1548950400 } ],
//!     "attachments": [ { "data": [ { "media": { "uri": "posts/media/x.jpg" } } ] } ],
//!     "title": "Marcus posted"
//! } ] }
//! ```
//!
//! This module is pure JSON parsing — no I/O — so it is unit-testable without
//! a database or ZIP fixture.

use serde_json::Value;

/// A single Facebook post extracted from a `your_posts_N.json` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedFacebookPost {
    /// Unix epoch seconds when the post was originally created.
    pub timestamp: i64,
    /// Post body text (empty when the post has no caption).
    pub text: String,
    /// Media URIs referenced by the post (relative paths inside the archive).
    pub media_uris: Vec<String>,
    /// Original external link, when the post shared a URL.
    pub original_url: Option<String>,
}

/// Parse one `your_posts_N.json` file's contents into post entries.
///
/// Returns an empty vec for malformed input (the caller logs and continues,
/// mirroring the per-item-error contract in the import spec).
pub fn parse_posts_file(json: &str) -> Vec<ParsedFacebookPost> {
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
        // `timestamp` is required — a post without a timestamp is unplaceable.
        let Some(timestamp) = obj.get("timestamp").and_then(Value::as_i64) else {
            continue;
        };

        let text = extract_text(obj);
        let media_uris = extract_media(obj);
        let original_url = extract_url(obj);

        if text.is_empty() && media_uris.is_empty() && original_url.is_none() {
            continue;
        }

        posts.push(ParsedFacebookPost {
            timestamp,
            text,
            media_uris,
            original_url,
        });
    }
    posts
}

/// Extract the post body from the `data` array (a list of `{ "post": "..." }`
/// objects). Tolerates the legacy form where `data` is a bare string.
fn extract_text(obj: &serde_json::Map<String, Value>) -> String {
    let Some(data) = obj.get("data") else {
        return String::new();
    };

    match data {
        Value::String(s) => s.trim().to_string(),
        Value::Array(items) => {
            let mut parts = Vec::new();
            for item in items {
                if let Value::Object(inner) = item {
                    if let Some(Value::String(post)) = inner.get("post") {
                        let trimmed = post.trim();
                        if !trimmed.is_empty() {
                            parts.push(trimmed.to_string());
                        }
                    }
                }
            }
            parts.join("\n\n")
        }
        _ => String::new(),
    }
}

/// Extract media URIs from `attachments[].data[].media.uri`.
fn extract_media(obj: &serde_json::Map<String, Value>) -> Vec<String> {
    let Some(Value::Array(attachments)) = obj.get("attachments") else {
        return Vec::new();
    };

    let mut uris = Vec::new();
    for attachment in attachments {
        let Value::Object(att) = attachment else { continue };
        let Some(Value::Array(data)) = att.get("data") else { continue };
        for item in data {
            let Value::Object(inner) = item else { continue };
            if let Some(Value::Object(media)) = inner.get("media") {
                if let Some(Value::String(uri)) = media.get("uri") {
                    if !uri.is_empty() {
                        uris.push(uri.clone());
                    }
                }
            }
        }
    }
    uris
}

/// Extract the shared external link from `attachments[].data[].external_context.url`.
fn extract_url(obj: &serde_json::Map<String, Value>) -> Option<String> {
    let Value::Array(attachments) = obj.get("attachments")? else {
        return None;
    };

    for attachment in attachments {
        let Value::Object(att) = attachment else { continue };
        let Value::Array(data) = att.get("data")? else { continue };
        for item in data {
            let Value::Object(inner) = item else { continue };
            if let Some(Value::Object(ext)) = inner.get("external_context") {
                if let Some(Value::String(url)) = ext.get("url") {
                    if !url.is_empty() {
                        return Some(url.clone());
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_text_and_media() {
        let json = r#"{
            "data": [
                {
                    "timestamp": 1548950400,
                    "data": [
                        {"post": "Hello world"},
                        {"update_timestamp": 1548950400}
                    ],
                    "attachments": [
                        {"data": [{"media": {"uri": "posts/media/a.jpg"}}]}
                    ]
                }
            ]
        }"#;
        let posts = parse_posts_file(json);
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].timestamp, 1548950400);
        assert_eq!(posts[0].text, "Hello world");
        assert_eq!(posts[0].media_uris, vec!["posts/media/a.jpg".to_string()]);
        assert_eq!(posts[0].original_url, None);
    }

    #[test]
    fn joins_multiple_text_parts() {
        let json = r#"{
            "data": [
                {"timestamp": 1, "data": [{"post": "Part one"}, {"post": "Part two"}]}
            ]
        }"#;
        let posts = parse_posts_file(json);
        assert_eq!(posts[0].text, "Part one\n\nPart two");
    }

    #[test]
    fn skips_empty_and_timestampless_posts() {
        let json = r#"{
            "data": [
                {"data": [{"post": "no timestamp"}]},
                {"timestamp": 2, "data": [{"update_timestamp": 2}]}
            ]
        }"#;
        let posts = parse_posts_file(json);
        assert!(posts.is_empty());
    }

    #[test]
    fn captures_external_url() {
        let json = r#"{
            "data": [
                {
                    "timestamp": 3,
                    "data": [{"post": "check this"}],
                    "attachments": [
                        {"data": [{"external_context": {"url": "https://example.com/x"}}]}
                    ]
                }
            ]
        }"#;
        let posts = parse_posts_file(json);
        assert_eq!(posts[0].original_url.as_deref(), Some("https://example.com/x"));
    }

    #[test]
    fn tolerates_top_level_array_and_malformed() {
        assert_eq!(parse_posts_file("[{\"timestamp\": 4, \"data\": [{\"post\": \"x\"}]}]").len(), 1);
        assert!(parse_posts_file("not json").is_empty());
        assert!(parse_posts_file("{\"nope\": true}").is_empty());
    }
}

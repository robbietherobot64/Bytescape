//! Threads GDPR archive parser (FR-3).
//!
//! Threads exports are available from the same accountscenter.facebook.com
//! portal as Facebook/Instagram. Q1 (PRD §10) asked whether Threads uses the
//! same format as FB/IG or needs a separate parser; the answer is **both
//! formats occur in the wild**:
//!
//! 1. **Facebook-style** (`your_threads_N.json`): an object with a `data`
//!    array of `{ "timestamp", "data": [{ "post": "..." }], "attachments" }`
//!    entries — identical to Facebook's `your_posts_N.json`.
//! 2. **Instagram-style** (`content/posts_N.json`): an array of
//!    `{ "media": [{ "uri", "creation_timestamp" }], "title", "taken_at" }`
//!    entries — identical to Instagram's post files.
//!
//! This module dispatches on the archive's file layout and reuses the
//! Facebook and Instagram parsers, so a single Threads import handles both
//! format cases. It is pure JSON parsing — no I/O — so it is unit-testable
//! without a database or ZIP fixture.

use super::import_facebook::{parse_posts_file as parse_fb_posts, ParsedFacebookPost};
use super::import_instagram::{parse_posts_file as parse_ig_posts, ParsedInstagramPost};

/// A single Threads post extracted from the archive, normalized to the
/// shared archive-post shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedThreadsPost {
    /// Unix epoch seconds when the post was originally created.
    pub timestamp: i64,
    /// Post body text (empty when the post has no caption).
    pub text: String,
    /// Media URIs referenced by the post (relative paths inside the archive).
    pub media_uris: Vec<String>,
    /// Original external link, when the post shared a URL.
    pub original_url: Option<String>,
}

/// Parse one `your_threads_N.json` file's contents (Facebook-style format)
/// into post entries.
pub fn parse_threads_file(json: &str) -> Vec<ParsedThreadsPost> {
    parse_fb_posts(json)
        .into_iter()
        .map(|p: ParsedFacebookPost| ParsedThreadsPost {
            timestamp: p.timestamp,
            text: p.text,
            media_uris: p.media_uris,
            original_url: p.original_url,
        })
        .collect()
}

/// Parse one `content/posts_N.json` file's contents (Instagram-style format)
/// into post entries.
pub fn parse_instagram_style_file(json: &str) -> Vec<ParsedThreadsPost> {
    parse_ig_posts(json)
        .into_iter()
        .map(|p: ParsedInstagramPost| ParsedThreadsPost {
            timestamp: p.timestamp,
            text: p.text,
            media_uris: p.media_uris,
            original_url: None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_facebook_style_threads_file() {
        let json = r#"{
            "data": [
                {
                    "timestamp": 1700000000,
                    "data": [{"post": "Threads post"}],
                    "attachments": [
                        {"data": [{"media": {"uri": "your_threads/media/a.jpg"}}]}
                    ]
                }
            ]
        }"#;
        let posts = parse_threads_file(json);
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].timestamp, 1700000000);
        assert_eq!(posts[0].text, "Threads post");
        assert_eq!(posts[0].media_uris, vec!["your_threads/media/a.jpg".to_string()]);
        assert_eq!(posts[0].original_url, None);
    }

    #[test]
    fn parses_instagram_style_threads_file() {
        let json = r#"[
            {
                "media": [
                    {"uri": "posts/202401/1234_5678_n.jpg", "creation_timestamp": 1700000000}
                ],
                "title": "Threads photo",
                "taken_at": 1700000000
            }
        ]"#;
        let posts = parse_instagram_style_file(json);
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].timestamp, 1700000000);
        assert_eq!(posts[0].text, "Threads photo");
        assert_eq!(posts[0].media_uris, vec!["posts/202401/1234_5678_n.jpg".to_string()]);
    }

    #[test]
    fn tolerates_malformed() {
        assert!(parse_threads_file("not json").is_empty());
        assert!(parse_instagram_style_file("not json").is_empty());
    }
}

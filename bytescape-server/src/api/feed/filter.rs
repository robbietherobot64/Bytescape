//! Uniform filtering pipeline for all feed posts.
//!
//! Applied uniformly to ALL posts regardless of source or sort mode.

use std::collections::HashSet;

use axum::http::HeaderMap;
use uuid::Uuid;

use super::FeedPost;
use crate::auth;

/// NSFW label values (from self-labels in appview_posts.labels JSON array).
const NSFW_LABELS: &[&str] = &[
    "nsfw",
    "porn",
    "sexual",
    "nudity",
    "graphic-media",
    "adult",
    "!warn",
    "!hide",
    "!no-unspecified",
];

/// NSFW hashtag patterns (checked against post text).
pub const NSFW_TAGS: &[&str] = &[
    "#nsfw", "#porn", "#adultcontent", "#sexual", "#nude", "#lewd", "#18plus", "#xxx",
    "#boobs", "#nipples", "#pussy", "#dick", "#anal", "#cum", "#gayporn", "#furrynsfw",
    "#rule34", "#onlyfans",
    "#gay", "#sex", "#erotica", "#mature", "#explicit", "#horny", "#fetish", "#kink",
    "#nsfwcontent", "#adult", "#xxxcontent", "#hardcore", "#nsfwart", "#bdsm",
    "#sexy", "#nsfwpost", "#nsfwpic", "#afterdark", "#pornhub",
    "#naked", "#nudist",
];

pub struct FeedFilters {
    pub muted_dids: HashSet<String>,
    pub muted_handles: HashSet<String>,
}

impl FeedFilters {
    /// Build filters from the authenticated user's mute list.
    pub async fn from_user(
        db: &sqlx::PgPool,
        headers: &HeaderMap,
        secret: &str,
    ) -> Result<Self, crate::error::AppError> {
        let mut muted_dids = HashSet::new();
        let mut muted_handles = HashSet::new();

        if let Ok(user_id) = extract_user_id(headers, secret) {
            // Load muted DIDs
            let dids: Vec<String> =
                sqlx::query_scalar("SELECT muted_did FROM muted_accounts WHERE user_id = $1 AND muted_did IS NOT NULL")
                    .bind(user_id)
                    .fetch_all(db)
                    .await
                    .unwrap_or_default();
            muted_dids.extend(dids);

            // Load muted handles
            let handles: Vec<String> =
                sqlx::query_scalar("SELECT muted_handle FROM muted_accounts WHERE user_id = $1 AND muted_handle IS NOT NULL")
                    .bind(user_id)
                    .fetch_all(db)
                    .await
                    .unwrap_or_default();
            muted_handles.extend(handles.into_iter().map(|h| h.to_lowercase()));
        }

        Ok(FeedFilters {
            muted_dids,
            muted_handles,
        })
    }

    /// Check if a post should be NSFW-filtered (labels + text hashtags).
    pub fn is_nsfw(text: &Option<String>, labels: &Option<serde_json::Value>) -> bool {
        // Check labels JSON array: ["nsfw", "porn", ...]
        if let Some(lbl) = labels {
            if let Some(arr) = lbl.as_array() {
                if arr
                    .iter()
                    .filter_map(|v| v.as_str())
                    .any(|l| NSFW_LABELS.contains(&l))
                {
                    return true;
                }
            }
        }
        // Check text for NSFW hashtags (case-insensitive substring match)
        if let Some(t) = text {
            let lower = t.to_lowercase();
            if NSFW_TAGS.iter().any(|tag| lower.contains(tag)) {
                return true;
            }
        }
        false
    }

    /// Apply ALL filters uniformly to a post.
    /// Returns false if the post should be filtered out.
    pub fn should_keep(&self, post: &FeedPost) -> bool {
        // 1. NULL handles — skip, don't show @unknown
        let handle_clean = post.author.handle.trim_start_matches('@').to_lowercase();
        if handle_clean.is_empty() || handle_clean == "unknown" {
            return false;
        }

        // 2. Muted accounts (by DID)
        if let Some(ref ext_id) = post.author_external_id {
            if self.muted_dids.contains(ext_id) {
                return false;
            }
        }

        // 3. Muted accounts (by handle)
        if self.muted_handles.contains(&handle_clean) {
            return false;
        }
        // Also check raw muted_dids against handle (the old code stored handles in muted_dids)
        if self
            .muted_dids
            .iter()
            .any(|m| m.to_lowercase() == handle_clean)
        {
            return false;
        }

        // 4. Suspended/deleted accounts (did:web with no valid handle)
        if let Some(ref ext_id) = post.author_external_id {
            if ext_id.starts_with("did:web:") && (handle_clean.is_empty() || handle_clean == "unknown")
            {
                return false;
            }
        }

        // 5. Future-dated posts
        if !post.created_at.is_empty() {
            if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&post.created_at) {
                if dt.with_timezone(&chrono::Utc) > chrono::Utc::now() {
                    return false;
                }
            }
        }

        true
    }
}

/// Extract user ID from Authorization header.
fn extract_user_id(headers: &HeaderMap, secret: &str) -> Result<Uuid, crate::error::AppError> {
    let auth_header = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| {
            crate::error::AppError::Auth("Missing or invalid Authorization header".into())
        })?;

    let claims = auth::validate_token(auth_header, secret)?;
    Uuid::parse_str(&claims.sub)
        .map_err(|_| crate::error::AppError::Auth("Invalid user ID in token".into()))
}

/// Get the user's interest tags for popular feed filtering.
/// Returns lowercased hashtags and search terms.
pub async fn get_interest_tags(
    db: &sqlx::PgPool,
    headers: &HeaderMap,
    secret: &str,
) -> Vec<String> {
    // Subscription rows are the truth: interests expand into hashtag
    // subscriptions at bootstrap time. The old path resolved user.interests
    // through a hand-maintained side map — the "picked interests get ignored"
    // bug.
    let mut tags = Vec::new();
    if let Ok(user_id) = extract_user_id(headers, secret) {
        if let Ok(rows) =
            crate::db::subscriptions::SubscriptionRow::find_by_user(db, user_id).await
        {
            for row in rows.iter().filter(|r| r.enabled && r.category == "hashtags") {
                let tag = row
                    .source_id
                    .trim_start_matches("mastodon:")
                    .trim_start_matches('#')
                    .to_lowercase();
                if !tag.is_empty() && !tags.contains(&tag) {
                    tags.push(tag);
                }
            }
        }
    }
    tags
}

/// NSFW policy (feed spec OQ-8 amended 2026-10-11): always mark suspect
/// content, then hide it entirely unless the viewer opted into NSFW. When
/// shown, the frontend keeps its blur + click-to-reveal layer.
pub fn apply_nsfw_policy(posts: &mut Vec<FeedPost>, viewer_show_nsfw: bool) {
    for p in posts.iter_mut() {
        if !p.nsfw && is_nsfw_content(&p.content, &p.labels) {
            p.nsfw = true;
        }
    }
    if !viewer_show_nsfw {
        posts.retain(|p| !p.nsfw);
    }
}

/// Combined NSFW check for a fully-built post: moderation/self labels first,
/// then text signals. Labels cover image-only posts that carry no text markers
/// (the gap that put explicit media in feeds).
pub fn is_nsfw_content(text: &str, labels: &[String]) -> bool {
    if labels.iter().any(|l| NSFW_LABELS.contains(&l.to_lowercase().as_str())) {
        return true;
    }
    let content_lower = text.to_lowercase();
    NSFW_TAGS.iter().any(|tag| content_lower.contains(tag))
}

/// Deduplicate posts by URI, then by (author + normalized content). Duplicate
/// copies contribute their source provenance to the kept post (feed chips).
/// Parse the `types=` query parameter into canonical filter buckets.
/// Empty/`all` selections mean no filter.
pub fn parse_types(raw: Option<&str>) -> Option<Vec<String>> {
    let v: Vec<String> = raw?
        .split(',')
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty() && s != "all")
        .collect();
    if v.is_empty() {
        None
    } else {
        Some(v)
    }
}

/// Tier-fetch multiplier when a type filter is active: sparse buckets need
/// a wider upstream net to still fill a page after filtering.
pub fn type_boost(raw: Option<&str>) -> i64 {
    if parse_types(raw).is_some() {
        3
    } else {
        1
    }
}

/// Keep only posts matching one of the selected type buckets.
pub fn filter_by_types(posts: &mut Vec<FeedPost>, types: &Option<Vec<String>>) {
    let Some(sel) = types else { return };
    posts.retain(|p| sel.iter().any(|t| bucket_matches(t, &p.content_type)));
}

/// `types=` bucket -> the concrete `content_type` values it covers.
fn bucket_matches(bucket: &str, content_type: &str) -> bool {
    match bucket {
        "text" => content_type == "short",
        "blog" => content_type == "long",
        "image" => content_type == "image",
        "video" => content_type == "video",
        "link" => content_type == "link",
        "event" => content_type == "event",
        "market" => content_type == "market",
        "live" => content_type == "live",
        "audio" => content_type == "audio",
        "poll" => content_type == "poll",
        "list" => content_type == "list",
        "other" => content_type == "other",
        _ => false,
    }
}

pub fn deduplicate(posts: Vec<FeedPost>) -> Vec<FeedPost> {
    use std::collections::HashMap;
    let mut seen_ids: HashMap<String, usize> = HashMap::new();
    let mut seen_content: HashMap<(String, String), usize> = HashMap::new();
    let mut kept: Vec<FeedPost> = Vec::new();

    for mut p in posts {
        if let Some(&i) = seen_ids.get(&p.id) {
            merge_matched_sources(&mut kept[i], &mut p);
            continue;
        }
        // Content dedup key: (author_external_id + normalized content)
        let author_key = p
            .author_external_id
            .clone()
            .unwrap_or_else(|| p.author.handle.clone());
        let text_key = p.content.to_lowercase();
        let normalized = text_key
            .split_whitespace()
            .filter(|w| !w.starts_with("http"))
            .collect::<Vec<_>>()
            .join(" ");
        let key = (author_key, normalized);
        if let Some(&i) = seen_content.get(&key) {
            merge_matched_sources(&mut kept[i], &mut p);
            continue;
        }
        seen_ids.insert(p.id.clone(), kept.len());
        seen_content.insert(key, kept.len());
        kept.push(p);
    }
    kept
}

/// Tag posts with the interest tags they contain — without reordering. Used on
/// full-phase batches where a later sort reorders anyway but matching must be
/// reflected as chips.
pub fn tag_matches(posts: &mut [FeedPost], interest_tags: &[String]) {
    for p in posts.iter_mut() {
        let content_lower = p.content.to_lowercase();
        let words: Vec<&str> = content_lower
            .split(|c: char| !c.is_alphanumeric())
            .collect();
        for tag in interest_tags {
            let tag_lower = tag.to_lowercase();
            if words.iter().any(|w| **w == tag_lower)
                && !p
                    .matched_sources
                    .iter()
                    .any(|m| m.kind == "hashtag" && m.label == *tag)
            {
                p.matched_sources.push(super::SourceMatch {
                    label: tag.clone(),
                    kind: "hashtag".to_string(),
                    rank: 1,
                });
            }
        }
        p.matched_sources.sort_by_key(|m| m.rank);
    }
}

fn merge_matched_sources(into: &mut FeedPost, from: &mut FeedPost) {
    for m in from.matched_sources.drain(..) {
        if !into
            .matched_sources
            .iter()
            .any(|x| x.kind == m.kind && x.label == m.label)
        {
            into.matched_sources.push(m);
        }
    }
    into.matched_sources.sort_by_key(|m| m.rank);
    // Counts too: the local index under-counts (incremental counters only
    // see events since indexing), so a stale copy must not clobber an
    // authoritative one during dedup.
    into.likes_count = into.likes_count.max(from.likes_count);
    into.shares_count = into.shares_count.max(from.shares_count);
    into.replies_count = into.replies_count.max(from.replies_count);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::feed::AuthorInfo;

    #[test]
    fn nsfw_labels_mark_content() {
        let porn = vec!["porn".to_string()];
        assert!(is_nsfw_content("just text", &porn));
        let warn = vec!["!warn".to_string()];
        assert!(is_nsfw_content("just text", &warn));
        let mixed = vec!["cooking".to_string(), "Nudity".to_string()];
        assert!(is_nsfw_content("just text", &mixed));
    }

    #[test]
    fn nsfw_text_hashtags_mark_content() {
        assert!(is_nsfw_content("check this #nsfw drop", &[]));
        assert!(is_nsfw_content("NEW #OnlyFans link in bio", &[]));
    }

    #[test]
    fn clean_content_is_not_marked() {
        assert!(!is_nsfw_content("my cat is adorable #cats", &[]));
        assert!(!is_nsfw_content(
            "the word snafu contains no tag markers",
            &["cooking".to_string()]
        ));
    }

    #[test]
    fn policy_hides_by_default_and_keeps_when_opted_in() {
        let post = FeedPost {
            id: "at://did:plc:x/app.bsky.feed.post/1".to_string(),
            source: "bluesky".to_string(),
            author: AuthorInfo {
                handle: "@smoke.bsky.social".to_string(),
                display_name: None,
                avatar: None,
            },
            content: "#nsfw drop".to_string(),
            content_type: "short".to_string(),
            media: vec![],
            embeds: vec![],
            likes_count: 0,
            shares_count: 0,
            replies_count: 0,
            created_at: String::new(),
            url: None,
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
            author_url: None,
            reposted_by: None,
            boosted_by: None,
            quoted_post_uri: None,
            is_reshare: None,
            original_post: None,
            is_own: None,
            is_following: None,
            follow_pending: None,
            cross_posts: vec![],
            matched_sources: vec![],
            labels: vec![],
            nsfw: false,
            author_external_id: None,
        };
        let mut kept = vec![post.clone()];
        apply_nsfw_policy(&mut kept, true);
        assert_eq!(kept.len(), 1, "opted-in viewers keep the post");
        assert!(kept[0].nsfw, "kept post is marked for blur");

        let mut hidden = vec![post];
        apply_nsfw_policy(&mut hidden, false);
        assert!(hidden.is_empty(), "default policy hides NSFW entirely");
    }
}

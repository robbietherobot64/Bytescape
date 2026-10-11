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
    let mut tags = Vec::new();
    if let Ok(user_id) = extract_user_id(headers, secret) {
        if let Ok(Some(user)) = crate::db::users::UserRow::find_by_id(db, user_id).await {
            let interest_ids: Vec<String> = user
                .interests
                .iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if !interest_ids.is_empty() {
                let sources =
                    crate::api::interest_sources::get_all_sources_for_interests(&interest_ids);
                for (_, source) in &sources {
                    for hashtag in &source.mastodon_hashtags {
                        let tag = hashtag.trim_start_matches('#').to_lowercase();
                        if !tags.contains(&tag) {
                            tags.push(tag);
                        }
                    }
                    if let Some(search_term) = &source.bluesky_search {
                        for word in search_term.split_whitespace() {
                            let w = word.to_lowercase();
                            if !tags.contains(&w) {
                                tags.push(w);
                            }
                        }
                    }
                }
            }
        }
        // Subscribed hashtags are first-class feed sources (not just saved
        // interest ids): the user's 33-hashtag list must drive the feed.
        if let Ok(subs) =
            crate::db::subscriptions::SubscriptionRow::find_by_user(db, user_id).await
        {
            for s in subs {
                if s.category != "hashtags" {
                    continue;
                }
                let tag = s
                    .source_id
                    .trim_start_matches('#')
                    .trim_start_matches("mastodon:")
                    .trim_start_matches("bluesky:")
                    .to_lowercase();
                if !tag.is_empty() && !tags.contains(&tag) {
                    tags.push(tag);
                }
            }
        }
    }
    tags
}

/// Prioritize posts by interest tags with word-boundary-safe matching.
/// Matched posts come first and carry their matching tags as provenance chips;
/// unmatched posts fill out the page after them — blend-by-default: the feed is
/// narrowed only by explicit filters, never by this priority pass.
/// (Note: matching is word-equality at boundaries — the recorded facets-only
/// decision (2026-08-14 OQ-3) is stricter; see the feed-refocus notes.)
pub fn prioritize_by_interests(posts: Vec<FeedPost>, interest_tags: &[String]) -> Vec<FeedPost> {
    if interest_tags.is_empty() {
        return posts;
    }
    let mut matched: Vec<FeedPost> = Vec::new();
    let mut unmatched: Vec<FeedPost> = Vec::new();
    for mut p in posts {
        let content_lower = p.content.to_lowercase();
        let words: Vec<&str> = content_lower
            .split(|c: char| !c.is_alphanumeric())
            .collect();
        let mut matched_any = false;
        for tag in interest_tags {
            let tag_lower = tag.to_lowercase();
            if words.iter().any(|w| **w == tag_lower) {
                matched_any = true;
                if !p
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
        }
        if matched_any {
            p.matched_sources.sort_by_key(|m| m.rank);
            matched.push(p);
        } else {
            unmatched.push(p);
        }
    }
    matched.extend(unmatched);
    matched
}

/// Combined NSFW check for a fully-built post: moderation/self labels first,
/// then text signals. Labels cover image-only posts that carry no text markers
/// (the gap that put explicit media in feeds). Policy (feed spec OQ-8): NSFW is
/// blurred by default in the UI — the flag marks, it does not drop.
pub fn is_nsfw_content(text: &str, labels: &[String]) -> bool {
    if labels.iter().any(|l| NSFW_LABELS.contains(&l.to_lowercase().as_str())) {
        return true;
    }
    let content_lower = text.to_lowercase();
    NSFW_TAGS.iter().any(|tag| content_lower.contains(tag))
}

/// Deduplicate posts by URI, then by (author + normalized content). Duplicate
/// copies contribute their source provenance to the kept post (feed chips).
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
}

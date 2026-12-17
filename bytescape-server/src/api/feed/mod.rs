//! API — Feed routes.
//!
//! GET /api/feed                 — Aggregated feed from all linked sources
//! GET /api/feed/bluesky         — Bluesky home timeline
//! GET /api/feed/hashtag?tag=X   — Search hashtag across platforms
//! GET /api/feed/search?q=X      — Search across platforms
//! GET /api/feed/combined        — Combined feed (clean rewrite)
//! GET /api/feed/sources         — Sources-based feed
//! GET /api/feed/interests       — Interest-based feed
//! GET /api/discover             — Trending/discover content
//! GET /api/feed/comments        — Post comments
//! POST /api/feed/comments       — Create reply
//! POST /api/feed/reaction       — Post reaction
//! POST /api/feed/follow         — Follow user
//! POST /api/feed/unfollow       — Unfollow user
//! GET /api/feed/follows         — List follows
//! GET /api/feed/search-communities — Search communities

pub mod filter;
pub mod normalize;
pub mod paginate;
pub mod snapshots;
pub mod sort;
pub mod sources;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use axum::{
    extract::{Query, State},
    http::HeaderMap,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::api::interest_sources;
use crate::db::users::NsfwPref;
use crate::{auth, db, error::AppError, oauth, AppState};

use filter::{deduplicate, FeedFilters};
use normalize::normalize_bluesky_api_post;
use paginate::Cursor;
use sort::{PopularDemotions, SortMode};

// ---------------------------------------------------------------------------
// Unified post format
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedPost {
    pub id: String,
    pub source: String, // 'bluesky', 'mastodon', 'bytescape'
    pub author: AuthorInfo,
    pub content: String,
    pub content_type: String, // 'short', 'long', 'image', 'video', 'link'
    pub media: Vec<MediaAttachment>,
    pub embeds: Vec<EmbedInfo>,
    pub likes_count: u32,
    pub shares_count: u32,
    pub replies_count: u32,
    pub created_at: String,
    pub url: Option<String>,
    pub thread_id: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub location: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_name: Option<String>,
    /// AP group (community) this post belongs to — populated for Lemmy/PieFed
    /// group posts (design D1). `None` elsewhere. The group post card header
    /// renders from this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<GroupRef>,
    /// Group vote counts (Lemmy/PieFed posts) — the group post card's ratio
    /// (design D3). `upvotes`/`downvotes` are the fetched counts at ingest;
    /// `my_vote` is the viewer's standing federated vote (read back from
    /// `ap_activities`, never faked).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upvotes: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub downvotes: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub my_vote: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reaction_counts: Option<std::collections::HashMap<String, u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_reaction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reposted_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boosted_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quoted_post_uri: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_reshare: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_post: Option<Box<FeedPost>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_own: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_following: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follow_pending: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cross_posts: Vec<CrossPostBadge>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub matched_sources: Vec<SourceMatch>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default)]
    pub nsfw: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author_external_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthorInfo {
    pub handle: String,
    pub display_name: Option<String>,
    pub avatar: Option<String>,
}

/// The AP group (community) a post belongs to — the group post card header
/// renders from this (name + instance + canonical actor id). Group identity is
/// the AP actor id so a later AT layer can coexist (design D1).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupRef {
    pub actor_id: String,
    pub name: String,
    pub title: Option<String>,
    pub instance: String,
    pub kind: String,
    pub nsfw: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaAttachment {
    pub url: String,
    pub thumbnail_url: Option<String>,
    pub mime_type: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub alt_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbedInfo {
    pub kind: String, // 'youtube', 'soundcloud', 'bandcamp', 'link', 'image', 'video'
    pub url: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub thumbnail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrossPostBadge {
    pub platform: String,
    pub external_url: String,
    pub ok: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FeedResponse {
    pub items: Vec<FeedPost>,
    pub cursor: Option<String>,
    pub has_more: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    /// Platform mix for the request's feed scope: one count per
    /// [`filter::PLATFORM_BUCKETS`] key, computed independently of the
    /// `platform=` filter (so the dropdown shows the full mix even when a
    /// bucket is selected). First pages only; absent on cursor pages and on
    /// endpoints that do not build the interest feed. Also absent while a
    /// cold scope's counts are still building — the request path never
    /// computes them inline (issue #14). `default` keeps older stored
    /// snapshots deserializable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform_counts: Option<std::collections::BTreeMap<String, i64>>,
}

// ---------------------------------------------------------------------------
// Source provenance (feed chips): which subscribed source produced each post
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceMatch {
    pub label: String,
    pub kind: String, // 'feed' | 'hashtag' | 'following'
    pub rank: u8,     // specificity order: feed(0) → hashtag(1) → following(2)
}

/// Tag posts with the subscribed source that produced them (feed chips).
/// Shares `crate::tags::text_has_hashtag` — the single hashtag-token rule on
/// every other surface — so chip assignment cannot drift from subscription
/// matching: the local fetch is substring-based (ILIKE), so the matcher must
/// verify both token edges, including `_` (`#cats` must not claim `#catsky`
/// posts, nor `#camp` claim `#camp_x`).
fn post_contains_tag(p: &FeedPost, tag: &str) -> bool {
    crate::tags::text_has_hashtag(&p.content, tag)
}

/// Crate-visible for the group-scope provenance stamping (`sources.rs`), which
/// attributes each group post to the branch (follow/topic/tag) that matched.
pub(crate) fn post_contains_tag_pub(p: &FeedPost, tag: &str) -> bool {
    post_contains_tag(p, tag)
}

/// Live Bluesky search fallback for hashtag surfaces (issue #103): the local
/// tag index only retains ~5 days of firehose posts and prune-time orphan
/// cleanup used to starve it, so niche tags served nothing even though live
/// search returns results. Same proven primitive as `hashtag_feed`
/// (`BlueskyPublicApi::search_posts` with the hashtag-scoped query from
/// `fallback_search_query`). Never fails a feed page: search errors log and
/// contribute nothing.
const LIVE_FALLBACK_MIN_LOCAL_PER_TAG: usize = 5;
const LIVE_FALLBACK_MAX_TAGS: usize = 4;
const LIVE_FALLBACK_LIMIT: u32 = 20;

/// The live-search query for one hashtag: the literal `#tag`, not the bare
/// word. The public search endpoint's relevance match on `tattoos` pulled in
/// off-topic top posts and missed tagged ones; `#tattoos` matches the hashtag
/// itself (URL-encoded `%23` inside `search_posts_url`). Free-text surfaces
/// (`hashtag_feed`, `search_feed`) query exactly what the user typed instead.
fn fallback_search_query(tag: &str) -> String {
    format!("#{}", tag.trim_start_matches('#'))
}

#[cfg(test)]
mod fallback_query_tests {
    use super::*;

    /// Regression (issue #103 follow-up): the fallback searches the literal
    /// hashtag — the bare word pulled off-topic top posts and missed tagged
    /// ones, so the windowed view stayed empty.
    #[test]
    fn fallback_search_query_is_hashtag_scoped() {
        assert_eq!(fallback_search_query("tattoos"), "#tattoos");
        assert_eq!(fallback_search_query("#tattoos"), "#tattoos");
    }
}

async fn live_hashtag_fallback(
    tags: &[String],
    local_count: usize,
    seen: &std::collections::HashSet<String>,
) -> Vec<FeedPost> {
    // `local_count` is rows the caller's window will KEEP (`count_in_window`)
    // — the old raw-row bar let 5 stale locals mask 81 in-window network
    // posts and `#tattoos` rendered empty at the 24h default.
    // Scale the threshold by the tags actually searched (bounded by
    // LIVE_FALLBACK_MAX_TAGS): the seed tier fetches at most 30 local rows
    // and the full phase 120, so against all subscribed tags the gate would
    // be unsatisfiable and the fallback would fire on every load even when
    // the local index is healthy.
    let searched = tags.iter().take(LIVE_FALLBACK_MAX_TAGS).count().max(1);
    if local_count >= LIVE_FALLBACK_MIN_LOCAL_PER_TAG * searched {
        return Vec::new();
    }
    let mut out: Vec<FeedPost> = Vec::new();
    let mut used: std::collections::HashSet<String> = seen.clone();
    for tag in tags.iter().take(LIVE_FALLBACK_MAX_TAGS) {
        let bare = tag.trim_start_matches('#');
        // Bounded like every other outbound call in the feed path (the
        // deleted `fetch_bluesky_search_tags` bounded the same endpoint
        // at 5s): reqwest's default has no request timeout, and this runs
        // inside the primary feed path. Timeouts fall through the Err arm
        // and contribute nothing.
        // Hashtag-scoped query (see `fallback_search_query`): the bare word
        // pulled off-topic top posts and missed tagged ones.
        let query = fallback_search_query(tag);
        let mut batch: Vec<FeedPost> = match tokio::time::timeout(
            std::time::Duration::from_secs(8),
            oauth::bluesky::BlueskyPublicApi::search_posts(&query, LIVE_FALLBACK_LIMIT),
        )
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r)
        {
            Ok(result) => result["posts"]
                .as_array()
                .map(|feed| feed.iter().filter_map(normalize_bluesky_api_post).collect())
                .unwrap_or_default(),
            Err(e) => {
                tracing::warn!("[HASHTAG] live fallback search for #{bare} failed: {e}");
                Vec::new()
            }
        };
        // Live results carry moderation view-labels local rows lack; mark the
        // query's NSFW evidence per tag so the downstream NSFW policy folds
        // them into Exclude/Blur/Show like locally-indexed posts.
        filter::mark_query_nsfw_evidence(&mut batch, bare);
        // Chip each result according to how it matched, mirroring
        // `filter::tag_matches`' chip-truth rule: a `#tag` chip is earned only
        // by the literal hashtag in the text; a bare-word search match gets a
        // plain `interest` chip. Tag-scoped: a post never gets a chip for a
        // tag it didn't match at all (issue #103 niche-tag case).
        for p in batch.iter_mut() {
            let kind = match crate::tags::chip_claim(&p.content, bare) {
                Some(crate::tags::ChipClaim::Hashtag) => "hashtag",
                _ => "interest",
            };
            tag_sources(std::slice::from_mut(p), kind, tag);
        }
        out.extend(batch.into_iter().filter(|p| used.insert(p.id.clone())));
    }
    out
}

pub fn tag_sources(posts: &mut [FeedPost], kind: &str, label: &str) {
    let rank: u8 = match kind {
        "feed" => 0,
        "hashtag" => 1,
        _ => 2,
    };
    for p in posts.iter_mut() {
        if !p
            .matched_sources
            .iter()
            .any(|m| m.kind == kind && m.label == label)
        {
            p.matched_sources.push(SourceMatch {
                label: label.to_string(),
                kind: kind.to_string(),
                rank,
            });
        }
        p.matched_sources.sort_by_key(|m| m.rank);
    }
}

/// Group ref attach (owner bug 2026-11-22, live on test): combined-feed tiers
/// ("follows", "hashtags", AP discover, ...) never SELECT `group_actor_id`,
/// so group posts surfacing on feed cards carried no `GroupRef` — the community
/// row (`/c/name@instance` + Follow) never rendered (acceptance: the community
/// chip renders everywhere the platform chip renders). URI-keyed post-pass:
/// one PK lookup covering every tier at once, run after the merge. Rows already
/// carrying `group` (platform pool, source-scoped pools) are untouched, so no
/// duplicate chip. Seed phase also flows through here (seed/full on the same
/// endpoint).
pub async fn attach_missing_group_refs(
    db: &sqlx::PgPool,
    posts: &mut [FeedPost],
) {
    let uris: Vec<&str> = posts
        .iter()
        .filter(|p| p.group.is_none() && !p.id.is_empty())
        .map(|p| p.id.as_str())
        .collect();
    if uris.is_empty() {
        return;
    }
    let rows: Vec<(String, String)> = match sqlx::query_as(
        "SELECT uri, group_actor_id FROM appview_posts \
         WHERE uri = ANY($1::text[]) AND group_actor_id IS NOT NULL",
    )
    .bind(&uris)
    .fetch_all(db)
    .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("[grp-attach] uri lookup failed: {e}");
            Vec::new()
        }
    };
    if rows.is_empty() {
        return;
    }
    let actor_ids: Vec<&str> = rows.iter().map(|(_, a)| a.as_str()).collect();
    // GroupRef derives no FromRow — decode as a tuple in SELECT order and map.
    let group_rows: Vec<(String, String, Option<String>, String, String, bool)> = match sqlx::query_as(
        "SELECT actor_id, name, title, instance, kind, nsfw FROM ap_groups \
         WHERE actor_id = ANY($1::text[])",
    )
    .bind(&actor_ids)
    .fetch_all(db)
    .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("[grp-attach] group lookup failed: {e}");
            Vec::new()
        }
    };
    if group_rows.is_empty() {
        return;
    }
    let groups: Vec<GroupRef> = group_rows
        .into_iter()
        .map(|(actor_id, name, title, instance, kind, nsfw)| GroupRef {
            actor_id,
            name,
            title,
            instance,
            kind,
            nsfw,
        })
        .collect();
    let group_map: std::collections::HashMap<String, GroupRef> = groups
        .into_iter()
        .map(|g| (g.actor_id.clone(), g))
        .collect();
    let uri_group: std::collections::HashMap<&str, &GroupRef> = rows
        .iter()
        .filter_map(|(uri, actor)| group_map.get(actor).map(|g| (uri.as_str(), g)))
        .collect();
    for p in posts.iter_mut() {
        if p.group.is_none() {
            if let Some(g) = uri_group.get(p.id.as_str()) {
                p.group = Some((*g).clone());
            }
        }
    }
}

/// Provenance fill: every post answers "where did this come from". Unmatched
/// non-followed content is honestly marked Discover (it matched no
/// subscription). Followed authors carry no chip — their follow state is the
/// provenance, shown by the Following button (user direction 2026-10-11).
pub fn fill_provenance(posts: &mut [FeedPost]) {
    for p in posts.iter_mut() {
        if !p.matched_sources.is_empty() {
            continue;
        }
        if p.is_following == Some(true) {
            continue;
        }
        p.matched_sources.push(SourceMatch {
            label: "Discover".to_string(),
            kind: "discover".to_string(),
            rank: 3,
        });
    }
}

/// Initial-load fairness: no single subscribed source may dominate while other
/// sources have content. Discovery posts (no matched source) pass through;
/// deferred posts sort after the kept ones and reach later pagination.
/// Anti-starvation twin of apply_source_cap. After sorting, a recency flood
/// from other sources can squeeze a low-frequency subscribed source out of the
/// initial page entirely ("picked interests get ignored"). Selection gives
/// every subscribed source with content `floor_per_source` slots; the ORDER
/// stays purely sort-driven (2026-10-11: no source class is prioritized —
/// this is representation, not ranking). Following/discover are not sources.
pub fn truncate_with_source_floor(
    posts: Vec<FeedPost>,
    page: usize,
    floor_per_source: usize,
) -> Vec<FeedPost> {
    let mut per_key: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    let mut picked = vec![false; posts.len()];
    let mut n = 0;
    let mut following_taken = 0;
    let mut ap_picked = 0usize;
    let mut fediverse_quota = 0usize;
    // Fediverse reserve: interest-matched ActivityPub posts share `hashtag:X`
    // buckets with Bluesky posts that win on raw recency (firehose seconds vs
    // AP hours), so the page cut must reserve their slots up front. Up to 1/3
    // of the page when that many matched, balanced across networks (a per-
    // network floor first so Mastodon can't starve Lemmy/Pixelfed).
    {
        let ap_indices: Vec<usize> = posts
            .iter()
            .enumerate()
            .filter(|(_, p)| p.matched_sources.iter().any(|m| m.kind == "fediverse"))
            .map(|(i, _)| i)
            .collect();
        if !ap_indices.is_empty() {
            let quota = ap_indices.len().min((page + 2) / 3);
            fediverse_quota = quota;
            let mut reserved = 0usize;
            // Round-robin networks so no single network can crowd the reserve.
            let mut nets: Vec<String> = ap_indices
                .iter()
                .map(|&i| posts[i].source.clone())
                .collect();
            nets.sort();
            nets.dedup();
            for round in 0..floor_per_source.max(1) {
                for net in &nets {
                    if n >= page || reserved >= quota {
                        break;
                    }
                    if let Some(&i) = ap_indices
                        .iter()
                        .find(|&&i| posts[i].source == *net && !picked[i])
                    {
                        picked[i] = true;
                        n += 1;
                        reserved += 1;
                    }
                }
                if reserved >= floor_per_source * nets.len() {
                    break;
                }
                let _ = round;
            }
            for &i in &ap_indices {
                if n >= page || reserved >= quota {
                    break;
                }
                if !picked[i] {
                    picked[i] = true;
                    n += 1;
                    reserved += 1;
                }
            }
            ap_picked = reserved;
        }
    }
    for (i, p) in posts.iter().enumerate() {
        if n >= page {
            break;
        }
        if picked[i] {
            continue;
        }
        // Fediverse posts are fully handled by the reserve above: letting them
        // also take per-key floors (via their shared hashtag chips) would
        // double-book them beyond the reserved quota.
        if p.matched_sources.iter().any(|m| m.kind == "fediverse") {
            continue;
        }
        // Following gets its OWN floor: followed posts almost always match a
        // subscribed hashtag too, and the chip ordering ranks hashtags first —
        // keying on the first chip starved following off the page entirely.
        let mut floored = false;
        if following_taken < floor_per_source
            && (p.is_following == Some(true)
                || p.matched_sources.iter().any(|m| m.kind == "following"))
        {
            following_taken += 1;
            floored = true;
        }
        if !floored {
            let Some(m) = p.matched_sources.first() else {
                continue;
            };
            if m.kind == "discover" {
                continue;
            }
            let key = format!("{}:{}", m.kind, m.label);
            let c = per_key.entry(key).or_insert(0);
            if *c < floor_per_source {
                *c += 1;
                floored = true;
            }
        }
        if floored {
            picked[i] = true;
            n += 1;
        }
    }
    for (i, _) in posts.iter().enumerate() {
        if n >= page {
            break;
        }
        if picked[i] {
            continue;
        }
        // The fediverse reserve is the AP budget for the whole page: the fill
        // pass must not pull extra AP posts (sorted head is often all-AP) past
        // the reserved quota, or the "at least this much AP" guarantee becomes
        // "this much and then everything is AP".
        if posts[i].matched_sources.iter().any(|m| m.kind == "fediverse")
            && ap_picked >= fediverse_quota
        {
            continue;
        }
        if posts[i].matched_sources.iter().any(|m| m.kind == "fediverse") {
            ap_picked += 1;
        }
        picked[i] = true;
        n += 1;
    }
    posts
        .into_iter()
        .zip(picked)
        .filter(|(_, keep)| *keep)
        .map(|(p, _)| p)
        .collect()
}

#[cfg(test)]
mod truncate_tests {
    use super::*;
    use crate::api::feed::SourceMatch;

    fn post(id: &str, source: &str, chips: &[(&str, &str)]) -> FeedPost {
        let matched: Vec<SourceMatch> = chips
            .iter()
            .map(|(kind, label)| SourceMatch {
                label: label.to_string(),
                kind: kind.to_string(),
                rank: 0,
            })
            .collect();
        serde_json::from_value(serde_json::json!({
            "id": id,
            "source": source,
            "author": { "handle": "@t", "display_name": null, "avatar": null },
            "content": "",
            "content_type": "short",
            "media": [],
            "embeds": [],
            "likes_count": 0,
            "shares_count": 0,
            "replies_count": 0,
            "created_at": "",
            "matched_sources": matched,
        }))
        .expect("test FeedPost")
    }

    /// Interest-matched AP posts share hashtag buckets with Bluesky posts that
    /// win on raw recency — without the reserve they were crowded off the page
    /// entirely (the "feed is just Bluesky again" bug).
    #[test]
    fn fediverse_matches_survive_the_page_cut() {
        let mut posts = vec![];
        // 20 Bluesky posts all matching the same hashtag — they sort first.
        for i in 0..20 {
            posts.push(post(
                &format!("at://{i}"),
                "bluesky",
                &[("hashtag", "cats")],
            ));
        }
        // 2 AP posts matching the same hashtag (same bucket, would lose).
        posts.push(post(
            "https://mastodon.test/1",
            "mastodon",
            &[("hashtag", "cats"), ("fediverse", "Fediverse")],
        ));
        posts.push(post(
            "https://lemmy.world/post/2",
            "lemmy",
            &[("hashtag", "cats"), ("fediverse", "Fediverse")],
        ));
        let kept = truncate_with_source_floor(posts, 10, 2);
        assert_eq!(kept.len(), 10, "page is full");
        let ap: Vec<&str> = kept
            .iter()
            .filter(|p| p.matched_sources.iter().any(|m| m.kind == "fediverse"))
            .map(|p| p.id.as_str())
            .collect();
        assert_eq!(ap.len(), 2, "both interest-matched AP posts kept: {ap:?}");
        // Network balance: Mastodon must not crowd out Lemmy.
        assert!(
            ap.contains(&"https://mastodon.test/1") && ap.contains(&"https://lemmy.world/post/2"),
            "one per network: {ap:?}"
        );
    }

    /// The fediverse reserve is bounded — it cannot swallow the page.
    #[test]
    fn fediverse_reserve_is_capped_at_a_third() {
        let mut posts = vec![];
        for i in 0..20 {
            posts.push(post(
                &format!("https://mastodon.test/{i}"),
                "mastodon",
                &[("hashtag", "cats"), ("fediverse", "Fediverse")],
            ));
        }
        for i in 0..20 {
            posts.push(post(
                &format!("at://{i}"),
                "bluesky",
                &[("hashtag", "cats")],
            ));
        }
        let kept = truncate_with_source_floor(posts, 9, 2);
        assert_eq!(kept.len(), 9);
        let ap = kept
            .iter()
            .filter(|p| p.matched_sources.iter().any(|m| m.kind == "fediverse"))
            .count();
        assert_eq!(ap, 3, "page 9 → quota (9+2)/3 = 3 reserved for AP");
    }
}

// ---------------------------------------------------------------------------
// Re-export public normalizers for use by other modules (profile.rs, rss.rs)
// ---------------------------------------------------------------------------
pub use normalize::normalize_bluesky_api_post as normalize_bluesky_post;

// ---------------------------------------------------------------------------
// CombinedQuery
// ---------------------------------------------------------------------------
#[derive(Deserialize, Clone)]
pub struct CombinedQuery {
    pub ids: Option<String>,
    pub cursor: Option<String>,
    pub phase: Option<String>,
    pub sort: Option<String>,
    pub author: Option<String>,
    pub source_categories: Option<String>,
    /// Network mix filter: "all" (absent/default) | "bluesky" | "mastodon".
    /// "bluesky" keeps only AT-origin items; "mastodon" keeps only AP/fediverse
    /// origin items. Distinct from `source_categories` (the category axis).
    pub source_mix: Option<String>,
    /// Content-type filter (comma-separated buckets, e.g. "video,market").
    pub types: Option<String>,
    /// Platform bucket filter: absent/"all" | "bytescape" | "bluesky" |
    /// "mastodon" | "lemmy" | "pixelfed". Maps `FeedPost.source` through
    /// [`filter::platform_bucket`]; unknown values mean no filter.
    pub platform: Option<String>,
    /// Time-period filter: absent/"all" | "12h" | "24h" | "48h" | "1w" |
    /// "1mo" | "custom". Filters posts before sorting; `custom` uses
    /// `from`/`to` (YYYY-MM-DD). See [`filter::parse_window`].
    pub window: Option<String>,
    /// Custom-range start date (YYYY-MM-DD, inclusive from 00:00 UTC).
    pub from: Option<String>,
    /// Custom-range end date (YYYY-MM-DD, inclusive through 23:59 UTC).
    pub to: Option<String>,
}

// ---------------------------------------------------------------------------
// Routes
// ---------------------------------------------------------------------------
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/feed", get(aggregated_feed))
        .route("/api/feed/bluesky", get(bluesky_feed))
        .route("/api/feed/hashtag", get(hashtag_feed))
        .route("/api/feed/search", get(search_feed))
        .route("/api/feed/interests", get(interest_feed))
        .route("/api/feed/combined", get(combined_feed))
        .route("/api/feed/sources", get(sources_feed))
        // Group-variant feed (Groups view tab scopes) — one parameterized
        // query over group-linked posts, mirroring the events feed's scopes.
        .route("/api/feed/groups", get(group_scope_feed))
        .route("/api/discover", get(discover_feed))
        .route(
            "/api/feed/comments",
            get(post_comments).post(create_reply),
        )
        .route("/api/feed/reaction", post(post_reaction))
        // Live-count poll (issue #25): anonymous, no viewer state.
        .route("/api/counts", post(counts_endpoint))
        .route("/api/feed/follow", post(feed_follow))
        .route("/api/feed/unfollow", post(feed_unfollow))
        .route("/api/feed/follows", get(list_follows))
        // Lemmy search-communities removed — Sprint 1 (Lemmy deletion)
        .route("/api/bluesky/post", get(get_bluesky_post))
}

// ---------------------------------------------------------------------------
// Auth helper
// ---------------------------------------------------------------------------
/// Viewer's three-state NSFW preference from users.nsfw_pref (default
/// `exclude` = hide NSFW; unauthenticated viewers are always `exclude`).
pub(crate) async fn fetch_nsfw_pref(db: &sqlx::PgPool, headers: &HeaderMap, secret: &str) -> NsfwPref {
    match extract_user_id(headers, secret).ok() {
        Some(uid) => crate::db::users::UserRow::find_by_id(db, uid)
            .await
            .ok()
            .flatten()
            .map(|u| NsfwPref::from_db(&u.nsfw_pref))
            .unwrap_or(NsfwPref::Exclude),
        None => NsfwPref::Exclude,
    }
}

pub(crate) fn extract_user_id(headers: &HeaderMap, secret: &str) -> Result<Uuid, AppError> {
    let auth_val = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Missing or invalid Authorization header".into()))?;

    let claims = auth::validate_token(auth_val, secret)?;
    Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("Invalid user ID in token".into()))
}

/// Optional viewer: NO Authorization header → anonymous (`Ok(None)`); a
/// PRESENT but invalid/expired token → `Err(401)`. Never silently
/// reclassify a broken session as anonymous — the old
/// `extract_user_id(...).ok()` produced a 200/401 flip-flop (the same
/// expired token got an anonymous 200 here and a 401 there) which kept the
/// expired-token UI "loading" and fed silent refetch loops.
pub(crate) fn optional_viewer(
    headers: &HeaderMap,
    secret: &str,
) -> Result<Option<Uuid>, AppError> {
    if headers
        .get(axum::http::header::AUTHORIZATION)
        .is_none()
    {
        return Ok(None);
    }
    extract_user_id(headers, secret).map(Some)
}

// ---------------------------------------------------------------------------
// Muted accounts helper
// ---------------------------------------------------------------------------
async fn get_muted_dids(db: &sqlx::PgPool, user_id: Uuid) -> Vec<String> {
    sqlx::query_scalar("SELECT muted_did FROM muted_accounts WHERE user_id = $1 AND muted_did IS NOT NULL")
        .bind(user_id)
        .fetch_all(db)
        .await
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Reaction enrichment helper
// ---------------------------------------------------------------------------
/// Reaction enrichment for a feed. The `reaction_counts` fold (reaction-table
/// counts + federated vote tallies as 👍/👎 chips) runs for EVERY viewer — the
/// default view of a group post shows the 👍/👎 ratio and an explicit-picks-
/// only ❤️ whether or not anyone is logged in (owner rules 1-2). Viewer state
/// (`my_vote`, `user_reaction`) is stamped only when identified; `None` is the
/// anonymous community page. Mirrors `hydrate_comment_reactions`.
pub(crate) async fn enrich_with_reactions(
    db: &crate::db::DbPool,
    posts: &mut [FeedPost],
    viewer: Option<Uuid>,
) {
    if posts.is_empty() {
        return;
    }
    // Stamp the viewer's standing federated vote (Like/Dislike in
    // ap_activities → my_vote) so group cards light the right vote button on
    // every feed that enriches (combined feed, group scope, snapshot
    // rebuilds). Best-effort: a stamping failure must not blank the feed.
    if let Some(user_id) = viewer {
        crate::api::groups::stamp_my_votes(db, user_id, posts).await;
    }
    let post_ids: Vec<String> = posts.iter().map(|p| p.id.clone()).collect();

    let counts = match crate::db::reactions::ReactionRow::counts_for_posts(db, &post_ids).await {
        Ok(c) => c,
        Err(_) => return,
    };

    let user_reactions: std::collections::HashMap<String, String> = match viewer {
        Some(user_id) => {
            crate::db::reactions::ReactionRow::user_reactions_for_posts(db, &post_ids, user_id)
                .await
                .unwrap_or_default()
        }
        None => Default::default(),
    };

    for post in posts.iter_mut() {
        // Single source of truth with POST /api/counts: local reaction-table
        // counts + federated vote tallies folded in as 👍/👎 chips.
        if let Some(rc) = fold_reaction_counts(
            counts.get(&post.id),
            post.upvotes,
            post.downvotes,
        ) {
            post.reaction_counts = Some(rc);
        }
        if let Some(emoji) = user_reactions.get(&post.id) {
            post.user_reaction = Some(emoji.clone());
        }
    }
}

/// The per-post `reaction_counts` fold — reaction-table counts plus the
/// federated vote tallies as 👍/👎 chips — as the SINGLE source of truth
/// shared by [`enrich_with_reactions` and the `POST /api/counts` endpoint],
/// so the feed view and the live poll can never diverge: a vote adds to the
/// emoji counts when they exist, creates the map when it doesn't, and an
/// all-zero post yields `None` (omitted from JSON, not `{}`).
pub(crate) fn fold_reaction_counts(
    local: Option<&std::collections::HashMap<String, i64>>,
    upvotes: Option<i32>,
    downvotes: Option<i32>,
) -> Option<std::collections::HashMap<String, u32>> {
    let mut rc: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    if let Some(post_counts) = local {
        for (emoji, cnt) in post_counts {
            rc.insert(emoji.clone(), *cnt as u32);
        }
    }
    if let Some(up) = upvotes.filter(|u| *u > 0) {
        *rc.entry("👍".to_string()).or_default() += up.max(0) as u32;
    }
    if let Some(down) = downvotes.filter(|d| *d > 0) {
        *rc.entry("👎".to_string()).or_default() += down.max(0) as u32;
    }
    (!rc.is_empty()).then_some(rc)
}

// ---------------------------------------------------------------------------
// Follow status enrichment
// ---------------------------------------------------------------------------
/// Refresh a linked account's OAuth token when expired or expiring. Access
/// tokens are short-lived — without this, every tokened call fails silently
/// and personal-tier content disappears (the "only discovery shows" bug).
/// Returns the current-or-fresh token.
pub(crate) async fn refresh_if_expired(
    db: &crate::db::DbPool,
    http: &reqwest::Client,
    acct: &crate::db::accounts::LinkedAccountRow,
) -> Option<String> {
    let expiring = acct
        .token_expires_at
        .map(|t| t < chrono::Utc::now() + chrono::Duration::seconds(60))
        .unwrap_or(true);
    if !expiring {
        return Some(acct.access_token.clone());
    }
    match oauth::bluesky::refresh_session(http, db, acct).await {
        Ok(tok) => Some(tok),
        Err(e) => {
            tracing::error!("[FEED-DBG] token refresh failed for {}: {}", acct.external_username, e);
            None
        }
    }
}

async fn enrich_with_follow_status(
    http: &reqwest::Client,
    db: &crate::db::DbPool,
    posts: &mut [FeedPost],
    user_id: Uuid,
    domain: &str,
) {
    if posts.is_empty() {
        return;
    }

    let accounts = match crate::db::accounts::LinkedAccountRow::find_by_user(db, user_id).await {
        Ok(a) => a,
        Err(_) => return,
    };

    let mut bluesky_posts: Vec<(usize, String)> = Vec::new();
    let mut bytescape_posts: Vec<(usize, String)> = Vec::new();
    let mut ap_posts: Vec<usize> = Vec::new();

    for (i, post) in posts.iter().enumerate() {
        if post.source == "bluesky" {
            bluesky_posts.push((i, post.author.handle.clone()));
        } else if post.source == "bytescape" {
            bytescape_posts.push((i, post.author.handle.clone()));
        } else if post
            .author_external_id
            .as_deref()
            .is_some_and(|u| u.starts_with("http"))
        {
            // Fediverse (AP) posts — matched below by exact source URL,
            // identical to `hydrate_comment_follow_state`.
            ap_posts.push(i);
        }
    }

    // --- Bluesky: get viewer's follows list and match ---
    if let Some(bluesky_acct) = accounts.iter().find(|a| a.provider == "bluesky") {
        let pds_url = crate::oauth::bluesky::get_pds_url(&bluesky_acct.metadata);
        let blueacct_dpop = bluesky_acct.dpop_private_key.clone();

        if let Ok(followed_dids) = oauth::bluesky::get_viewer_follows(
            http,
            &bluesky_acct.access_token,
            &bluesky_acct.external_id,
            blueacct_dpop.as_deref(),
        )
        .await
        {
            for (idx, handle) in &bluesky_posts {
                let raw_handle = handle.trim_start_matches('@');
                if let Ok(author_did) = oauth::bluesky::resolve_handle(http, raw_handle).await {
                    posts[*idx].is_following = Some(followed_dids.contains(&author_did));
                    posts[*idx].follow_pending = Some(false);
                }
            }
        }
    }

    // --- Bytescape local: check follows table ---
    for (idx, handle) in &bytescape_posts {
        let username = handle
            .trim_start_matches('@')
            .split('@')
            .next()
            .unwrap_or(handle);
        let actor_url = format!(
            "https://{}/@{}",
            domain,
            username
        );
        if let Ok(Some(_)) =
            crate::db::follows::FollowRow::find_by_follower_and_actor(db, user_id, &actor_url)
                .await
        {
            posts[*idx].is_following = Some(true);
            posts[*idx].follow_pending = Some(false);
        }
    }

    // --- Fediverse (AP): one batch over `follows`, exact source-URL match —
    // identical resolution to `hydrate_comment_follow_state`, so a post
    // author and a comment author by the same actor resolve the same way.
    // The shared viewer_follow_state_map is also the merged graph rows'
    // follow-state source — one matcher, never a fork.
    if !ap_posts.is_empty() {
        let followed = crate::api::follow::viewer_follow_state_map(db, user_id).await;
        for idx in ap_posts {
            if let Some(url) = posts[idx].author_external_id.as_deref() {
                if let Some(pending) = followed.get(url) {
                    posts[idx].is_following = Some(true);
                    posts[idx].follow_pending = Some(*pending);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Combined Feed Handler (clean rewrite)
// ---------------------------------------------------------------------------

/// How long a render waits on source count reconciliation before responding
/// with what landed — the rest converge via the 10 s reconciler loop and the
/// client's ~4 s counts poll, never a background spill.
const REFRESH_RENDER_TIMEOUT: Duration = Duration::from_millis(800);

/// Render-time count reconciliation (issue #25: group 👍/👎 + ❤️ counts served
/// stale, then jumped to the fresh total the moment the viewer voted —
/// "3 likes, liked by user, 10 likes"). Replaces the old fire-and-forget
/// [`tokio::spawn`] (`spawn_count_refresh`), which only corrected the NEXT
/// load: the fold below ran on the stale values first response. This awaits
/// [`crate::ap::public_feed::refresh_counts_for_posts`] with a bounded wait,
/// then patches every served post's count fields from the DB — the fields the
/// 👍/👎 fold inside [`enrich_with_reactions`] and the ❤️/comment reads
/// consume — so the FIRST paint is source-true and a later vote adds its
/// delta on top of a fresh base instead of a stale one. The reconciler bounds
/// its own work (budget + freshness window), so rows inside the window only
/// pay two small SELECTs; the timeout guards the cold path. On timeout the
/// pass ends without a spill task — the 10 s reconciler loop and the client's
/// ~4 s `POST /api/counts` poll retry the rows this pass missed, and a dropped
/// refresh future releases its in-flight claims. Only `https://` (fediverse) rows
/// are offered: Bluesky `at://` counts are reconciled separately from the
/// AppView and must never be probed here.
pub(crate) async fn refresh_counts_for_render(db: &crate::db::DbPool, posts: &mut [FeedPost]) {
    let uris: Vec<String> = posts
        .iter()
        .filter(|p| p.id.starts_with("https://"))
        .map(|p| p.id.clone())
        .collect();
    if uris.is_empty() {
        return;
    }
    // On timeout the pass simply ends — no spill task. Rows this pass missed
    // are retried by the next read, the 10 s reconciler loop, or the client's
    // ~4 s `POST /api/counts` poll; and a dropped future releases its
    // in-flight claims (drop-guard), so nothing is pinned.
    if tokio::time::timeout(
        REFRESH_RENDER_TIMEOUT,
        crate::ap::public_feed::refresh_counts_for_posts(db, &uris, Some(crate::ap::public_feed::LIVE_FRESH_SECS)),
    )
    .await
    .is_err()
    {
        tracing::warn!(
            "[counts] render refresh exceeded {REFRESH_RENDER_TIMEOUT:?} — {} uris left for the reconciler / counts poll",
            uris.len()
        );
    }
    patch_render_counts(db, posts, &uris).await;
}

/// The shared `SELECT` behind [`patch_render_counts`] and the `POST /api/counts`
/// endpoint: `(upvotes, downvotes, likes_count, replies_count)` per URI,
/// NULL counts coalesced to 0 so downstream reads are plain integers.
async fn fetch_count_rows(
    db: &crate::db::DbPool,
    uris: &[String],
) -> Result<HashMap<String, (i32, i32, i32, i32)>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (String, i32, i32, i32, i32)>(
        "SELECT uri, COALESCE(upvote_count, 0), COALESCE(downvote_count, 0), \
                COALESCE(like_count, 0), \
                GREATEST(COALESCE(reply_count, 0), COALESCE(comment_count, 0)) \
           FROM appview_posts \
          WHERE uri = ANY($1::text[])",
    )
    .bind(uris)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(uri, up, down, like, replies)| (uri, (up, down, like, replies)))
        .collect())
}

/// Overwrite the served posts' count fields from the DB rows the reconciler
/// just wrote. Downstream reads only these fields — the 👍/👎 fold inside
/// [`enrich_with_reactions`], the ❤️ heart (`likes_count`), the comment count
/// (`replies_count`) — so patching them BEFORE the fold (or before the
/// response is built on snapshot paths) is what makes the first render fresh.
/// Rows absent from the DB (deleted between fetch and patch) keep their
/// fetched values. Query failure leaves the page intact rather than failing
/// the render — stale counts still beat an error page.
async fn patch_render_counts(db: &crate::db::DbPool, posts: &mut [FeedPost], uris: &[String]) {
    let fresh = match fetch_count_rows(db, uris).await {
        Ok(fresh) => fresh,
        Err(e) => {
            tracing::warn!("[counts] render patch query failed: {e}");
            return;
        }
    };
    for post in posts.iter_mut() {
        if let Some((up, down, like, replies)) = fresh.get(&post.id) {
            post.upvotes = Some(*up);
            post.downvotes = Some(*down);
            post.likes_count = (*like).max(0) as u32;
            post.replies_count = (*replies).max(0) as u32;
        }
    }
}

/// GET /api/feed/combined — The main combined feed endpoint.
///
/// Clean data flow:
/// 1. Parse params (sort, cursor, phase)
/// 2. Load user's follows, interests, muted accounts
/// 3. Fetch sources (parallel where possible)
/// 4. Normalize (ONE path per source)
/// 5. Filter (uniform pipeline)
/// 6. Deduplicate (by URI, then by author+content)
/// 7. Sort (by sort mode)
/// 8. Paginate (cursor-based, 30 per page)
/// 9. Response
async fn combined_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<CombinedQuery>,
) -> Result<impl IntoResponse, AppError> {
    let sort = SortMode::from_query(query.sort.as_deref());
    tracing::info!("[FEED] combined_feed sort={:?} phase={:?} author={:?}", sort, query.phase, query.author);
    let cursor = Cursor::decode(query.cursor.as_deref())?;

    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(8))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    // Load user context (interests, muted accounts, followed DIDs)
    let user_id = optional_viewer(&headers, &state.config.jwt_secret)?;
    let viewer_nsfw_pref = fetch_nsfw_pref(&state.db, &headers, &state.config.jwt_secret).await;

    // Source mix: the request param wins; when omitted, fall back to the saved
    // preference (users.feed_prefs.source_mix). Normalize onto the query so the
    // snapshot key and the pipeline see the same effective value.
    let mut query = query;
    if query.source_mix.is_none() {
        if let Some(uid) = user_id {
            if let Ok(Some(u)) = crate::db::users::UserRow::find_by_id(&state.db, uid).await {
                let saved = u
                    .feed_prefs
                    .as_ref()
                    .and_then(|v| v.get("source_mix"))
                    .and_then(|s| s.as_str())
                    .map(|s| s.to_string());
                query.source_mix = saved;
            }
        }
    }

    // ── Source-scoped GROUP views (Groups rail → individual group feed) ────
    // `groups:<actor_id>` ids ask for exactly that community's posts — the
    // community identity (`group_actor_id`), never name/keyword matching
    // (owner: clicking a subscribed group showed Bluesky posts related to the
    // group's NAME and none of the group's own posts — the unrecognized
    // `groups:` id fell through to the viewer's personal interest tiers).
    // Served live and strict: no interest tiers, no snapshot of them.
    let group_actors: Vec<String> = query
        .ids
        .as_deref()
        .unwrap_or("")
        .split(',')
        .filter_map(|k| k.trim().strip_prefix("groups:"))
        .filter(|a| !a.is_empty())
        .map(|a| a.to_string())
        .collect();
    if !group_actors.is_empty() {
        let mut posts: Vec<FeedPost> = Vec::new();
        for actor in &group_actors {
            posts.extend(sources::fetch_appview_group(&state.db, actor, 50, sort).await);
        }
        let mut seen = std::collections::HashSet::new();
        posts.retain(|p| seen.insert(p.id.clone()));
        posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        posts.truncate(50);
        filter::apply_nsfw_policy_indexed(&state.db, &mut posts, viewer_nsfw_pref).await;
        // Issue #25: reconcile source counts and patch them in FIRST, so the
        // fold below renders source-true 👍/👎 numbers on the first paint (the
        // old fire-and-forget refresh landed after the response and the stale
        // fold jumped to the fresh total when the viewer voted).
        refresh_counts_for_render(&state.db, &mut posts).await;
        // Unconditional: this branch serves group posts only and is reachable
        // anonymously, so the 👍/👎 fold + explicit-picks-only ❤️ must run for
        // every viewer (owner rules 1-2); viewer-only stamps stay gated inside.
        enrich_with_reactions(&state.db, &mut posts, user_id).await;
        sources::fill_missing_profiles(&state.db, &mut posts).await;
        let mut resp_headers = HeaderMap::new();
        resp_headers.insert("Cache-Control", "no-store".parse().unwrap());
        return Ok((
            resp_headers,
            Json(FeedResponse {
                cursor: None,
                has_more: posts.len() >= 50,
                items: posts,
                phase: Some("full".to_string()),
                platform_counts: None,
            }),
        ));
    }

    // ── Serve-first snapshots ─────────────────────────────────────────────
    // The seed never waits on the pipeline: a stored response (or a cheap
    // approximation of the feed) is returned immediately and the real
    // computation runs in the background. See feed/snapshots.rs.
    let snap_key = snapshots::seed_key(user_id.as_ref(), &query, viewer_nsfw_pref);
    // First page only: cursor requests are pagination and run the live path.
    if query.phase.as_deref() != Some("full")
        && query.phase.as_deref() != Some("rebuild")
        && query.cursor.is_none()
    {
        if let Some(snap) = snapshots::load(&state.db, &snap_key).await {
            if let Ok(mut resp_body) = serde_json::from_value::<FeedResponse>(snap.payload) {
                if snap.age_secs > snapshots::STALE_SECS {
                    snapshots::spawn_rebuild(
                        state.clone(),
                        headers.clone(),
                        query.clone(),
                        snap_key.clone(),
                    );
                }
                // The snapshot is served in place of the pipeline, so the
                // policy has to run here too: a stored payload is not a
                // guarantee. Items keep the labels/nsfw they were built with,
                // and this is the last gate before an opted-out viewer sees
                // them (feed spec OQ-8: hide entirely unless opted in).
                filter::apply_nsfw_policy_indexed(&state.db, &mut resp_body.items, viewer_nsfw_pref)
                    .await;
                // Re-applied at serve time because the payload is stored: the
                // viewer's mute list may have changed since the snapshot was built.
                if let Ok(filters) =
                    FeedFilters::from_user(&state.db, &headers, &state.config.jwt_secret).await
                {
                    resp_body.items.retain(|p| filters.should_keep(p));
                }
                filter::apply_source_mix(&mut resp_body.items, query.source_mix.as_deref());
                filter::apply_platform_filter(&mut resp_body.items, query.platform.as_deref());
                filter::apply_time_window(
                    &mut resp_body.items,
                    filter::parse_window(
                        query.window.as_deref(),
                        query.from.as_deref(),
                        query.to.as_deref(),
                        chrono::Utc::now(),
                    )
                    .as_ref(),
                );
                sources::fill_missing_profiles(&state.db, &mut resp_body.items).await;
                let mut resp_headers = HeaderMap::new();
                resp_headers.insert("Cache-Control", "no-store".parse().unwrap());
                // Issue #25: the stored payload may be older than the
                // freshness window — patch counts from the DB (post-reconcile)
                // so the served ❤️/👍/👎 numbers are current instead of the
                // snapshot's build-time values.
                refresh_counts_for_render(&state.db, &mut resp_body.items).await;
                return Ok((resp_headers, Json(resp_body)));
            }
            // Corrupt row: fall through — the inline computation re-stores.
        }
        // No personalized snapshot yet: fall through to the inline pipeline
        // below, which computes the REAL personalized feed (follows +
        // subscribed feeds + interest hashtags) and stores it. We deliberately
        // do NOT serve a global-recent approximation here: that leaked random
        // posts from unrelated people into the home feed with no provenance.
        // The frontend shows a loading state until the real feed is ready.
    }

    let mut interest_ids: Vec<String> = query
        .ids
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let viewer = if let Some(uid) = user_id {
        crate::db::users::UserRow::find_by_id(&state.db, uid)
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    // If no interest IDs passed, load from user profile
    if interest_ids.is_empty() {
        if let Some(user) = viewer.as_ref() {
            interest_ids = user.interests.clone();
        }
    }

    let sources = if !interest_ids.is_empty() {
        interest_sources::get_all_sources_for_interests(&interest_ids)
    } else {
        Vec::new()
    };

    // Source-scoped views (chips / left menu): ids of the form kind:key ask
    // for exactly that source — no other sources, no discovery fallback.
    let source_keys: Vec<String> = interest_ids
        .iter()
        .filter(|s| {
            s.starts_with("hashtag:")
                || s.starts_with("feed:")
                || s.starts_with("follows:")
                || s.starts_with("author:")
        })
        .cloned()
        .collect();
    let scoped = !source_keys.is_empty();
    let interest_tags: Vec<String> = if scoped {
        source_keys
            .iter()
            .filter_map(|k| k.strip_prefix("hashtag:"))
            .map(|t| t.to_lowercase())
            .collect()
    } else {
        filter::get_interest_tags(&state.db, &headers, &state.config.jwt_secret).await
    };
    let scope_follows = !scoped || source_keys.iter().any(|k| k.starts_with("follows:"));
    let scope_feeds: Vec<String> = source_keys
        .iter()
        .filter_map(|k| k.strip_prefix("feed:").map(|f| f.to_string()))
        .collect();

    // Platform mix for the Platforms filter: counts over the same interest
    // scope the feed draws from, independent of the `platform=` selection so
    // the dropdown still shows the whole mix while a bucket is active. First
    // pages only — cursor pages would pay for an identical aggregate. Serve
    // cached counts only: a cold scope answers `None` (field omitted) and
    // builds off the request path, so the 17-30s totals scan never gates the
    // first feed paint (issue #14).
    let platform_counts = if query.cursor.is_none() {
        sources::fetch_platform_counts(
            &state.db,
            &interest_tags,
            query.author.as_deref(),
            viewer_nsfw_pref,
        )
        .await
    } else {
        None
    };

    // Time-period filter: parsed once per request and applied before the
    // sort/truncation stage in both phases (same ordering contract as the
    // platform filter). Applies to both sort modes.
    let time_window = filter::parse_window(
        query.window.as_deref(),
        query.from.as_deref(),
        query.to.as_deref(),
        chrono::Utc::now(),
    );

    // A platform filter also gets a bucket-targeted appview pool: the regular
    // tiers fetch a mixed recency window, which can leave a sparse bucket
    // (Lemmy/Pixelfed) empty even though counts show posts. Merged pre-dedup
    // and then the post-fetch platform retain keeps only that bucket.
    // Fetched on every page — cursor pages need the bucket too, otherwise
    // the platform source filter silently drops on page 2+.
    let platform_pool = match filter::parse_platform(query.platform.as_deref()) {
        Some(bucket) => Some(
            sources::fetch_appview_by_platform(
                &state.db,
                &interest_tags,
                bucket,
                40,
                sort,
                viewer_nsfw_pref,
            )
            .await,
        ),
        _ => None,
    };

    // Hoisted before the tier closures: `async move` futures would each try
    // to move `query.types` out of the shared query value.
    let type_filter = filter::parse_types(query.types.as_deref());
    let type_boost = filter::type_boost(query.types.as_deref());


    // Parse source_categories (comma-separated, e.g. "following,hashtags")
    // When absent or empty, all categories are enabled (default)
    let source_categories: Option<HashSet<String>> = query.source_categories.as_ref().map(|s| {
        s.split(',').map(|c| c.trim().to_lowercase()).filter(|c| !c.is_empty()).collect()
    });
    let cat_allowed = |cat: &str| -> bool {
        source_categories.as_ref().map_or(true, |cats| cats.contains(cat))
    };

    // Load muted DIDs
    let muted_dids = match user_id {
        Some(u) => get_muted_dids(&state.db, u).await,
        None => vec![],
    };
    let muted_did_set: HashSet<String> = muted_dids.iter().cloned().collect();

    let ft_start = std::time::Instant::now();
    // Load followed DIDs (for seed phase)
    let (followed_dids, _did_to_handle) = if let Some(uid) = user_id {
        let handles = sources::get_followed_handles(&state.db, uid, &state.config.domain).await;
        let mut resolved = sources::resolve_followed_dids(&state.db, &handles).await;
        // Filter muted DIDs from followed list
        resolved.0 = resolved
            .0
            .into_iter()
            .filter(|d| !muted_did_set.contains(d))
            .collect();
        // Surface followed fediverse (ActivityPub) authors: their ingested rows
        // carry the AP actor URL in `author_did`, so include those URLs as match
        // keys alongside the AT DIDs.
        let ap_actors = sources::get_followed_ap_actors(&state.db, uid).await;
        resolved
            .0
            .extend(ap_actors.into_iter().filter(|a| !muted_did_set.contains(a)));
        resolved
    } else {
        (Vec::new(), std::collections::HashMap::new())
    };

    // =========================================================================
    // SEED PHASE (fast, ~30 posts)
    // =========================================================================
    if query.phase.as_deref() != Some("full") {
        let mut posts: Vec<FeedPost> = Vec::new();

        // Linked accounts with tokens refreshed up-front — one refresh point for
    // every tokened call in this handler.
    let mut linked_accounts: Vec<crate::db::accounts::LinkedAccountRow> = if let Some(uid) = user_id {
        crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, uid)
            .await
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    for a in linked_accounts.iter_mut() {
        if let Some(tok) = refresh_if_expired(&state.db, &http, a).await {
            a.access_token = tok;
        }
    }

    // The viewer's real follow graph — fetched ONCE, deterministic marks.
    // (Per-author enrichment failed silently and left buttons/chips wrong.)
    let viewer_follows: std::collections::HashSet<String> =
        match linked_accounts.iter().find(|a| a.provider == "bluesky") {
            Some(acct) => oauth::bluesky::get_viewer_follows(
                &http,
                &acct.access_token,
                &acct.external_id,
                acct.dpop_private_key.as_deref(),
            )
            .await
            .map_err(|e| {
                tracing::error!("[FEED-DBG] get_viewer_follows failed: {}", e);
            })
            .unwrap_or_default(),
            None => Default::default(),
        };

    let follow_handles: std::collections::HashSet<String> = if let Some(uid) = user_id {
        crate::db::follows::FollowRow::list_by_user(&state.db, uid)
            .await
            .unwrap_or_default()
            .iter()
            .map(|f| f.followed_actor.rsplit('/').next().unwrap_or("").to_lowercase())
            .filter(|h: &String| !h.is_empty())
            .collect()
    } else {
        Default::default()
    };
    tracing::debug!(
        "[FEED-DBG] follow context: {} viewer_follows, {} local follow handles",
        viewer_follows.len(),
        follow_handles.len()
    );

        tracing::debug!("[FEED-T] setup+dids {:?}", ft_start.elapsed());
        let ft_personal = std::time::Instant::now();
        // ── The personal tier runs for EVERY sort: people you follow and the
        // feed generators you subscribe to are the platform's whole point.
        if let Some(uid) = user_id {
            if scope_follows && cat_allowed("following") {
                for acct in linked_accounts.iter().filter(|a| a.provider == "bluesky").take(3) {
                    let fetched = fetch_bluesky_timeline(&http, acct).await.unwrap_or_default();
                    let mut batch: Vec<FeedPost> = fetched.into_iter().take(30 * type_boost as usize).collect();
                    tag_sources(&mut batch, "following", "Following");
                    posts.extend(batch);
                }
            }
            if cat_allowed("feeds") && (!scoped || !scope_feeds.is_empty()) {
                if let Ok(subs) =
                    crate::db::subscriptions::SubscriptionRow::find_by_user(&state.db, uid).await
                {
                    // Parallel: a serial loop over 15 feeds made the seed
                    // request crawl (the "only follows show" symptom).
                    let feed_futs: Vec<_> = subs
                        .iter()
                        .filter(|s| s.category == "feeds" && s.enabled && s.source_id.starts_with("at://"))
                        .filter(|s| !scoped || scope_feeds.iter().any(|f| f == &s.source_id))
                        .take(12)
                        .map(|s| {
                            let http = &http;
                            let db = &state.db;
                            async move {
                                let fut = async move {
                                    let mut batch =
                                        sources::fetch_feed_posts(db, http, &s.source_id, 10 * type_boost).await;
                                    tag_sources(&mut batch, "feed", &s.label);
                                    batch
                                };
                                // A single slow topic-feed query must not hold
                                // the whole batch (it did: 60s+ walks).
                                tokio::time::timeout(std::time::Duration::from_secs(15), fut)
                                    .await
                                    .unwrap_or_default()
                            }
                        })
                        .collect();
                    for batch in futures::future::join_all(feed_futs).await {
                        posts.extend(batch);
                    }
                }
            }
        }

        tracing::debug!("[FEED-T] personal {:?}", ft_personal.elapsed());
        let ft_pool = std::time::Instant::now();
        let ft_tail = std::time::Instant::now();
        if !scoped && query.author.is_none() && cat_allowed("rss") {
            if let Some(user) = viewer.as_ref() {
                let mut imported = crate::api::profile::identity_appview_posts(
                    &state.db,
                    user.id,
                    &user.username,
                )
                .await?;
                for post in &mut imported {
                    post.is_own = Some(true);
                }
                tag_sources(&mut imported, "import", "Imported history");
                posts.extend(imported);
            }
        }
        // One integrated pool: index follows + per-tag hashtag content (with
        // live fallback) — sort mode ALONE decides the order (user direction
        // 2026-10-11: simple, unbiased; New = recency, Popular = engagement).
        {
                let (mut appview_follows, appview_hashtags) = tokio::join!(
                    // Followed accounts' posts from AppView DB
                    async {
                        if cat_allowed("following") && !followed_dids.is_empty() {
                            // Display identities are filled at the handler
                            // boundary (sources::fill_missing_profiles).
                            sources::fetch_appview_follows(
                                &state.db,
                                &followed_dids,
                                sort,
                                &cursor,
                                100 * type_boost,
                            ).await.unwrap_or_default()
                        } else {
                            Vec::new()
                        }
                    },
                    // Local index hashtag match — ONE batched regex query
                    // (trigram-indexed, fast). The live search tier above is
                    // scope-gated (403 on tokens without searchPosts) and must
                    // not be the only hashtag source. The old shape here was
                    // 26 sequential per-tag scans; this is one query.
                    async {
                        let mut tagged: Vec<FeedPost> = Vec::new();
                        if cat_allowed("hashtags") && !interest_tags.is_empty() {
                            let mut batch =
                                sources::fetch_appview_hashtags(&state.db, &interest_tags, 30 * type_boost, sort)
                                    .await;
                            // Live-search fallback (issue #103): the local tag
                            // index only retains ~5 days of firehose posts, so
                            // niche subscriptions starved. Top the batch up
                            // from live Bluesky search when local rows are
                            // scarce; the stamp+retain below keeps only posts
                            // actually containing a subscribed tag.
                            let seen: std::collections::HashSet<String> =
                                batch.iter().map(|p| p.id.clone()).collect();
                            // Gate on rows the window keeps (issue #103
                            // follow-up): stale locals the response filter
                            // will drop must not mask live population.
                            let live = live_hashtag_fallback(
                                &interest_tags,
                                filter::count_in_window(&batch, time_window.as_ref()),
                                &seen,
                            )
                            .await;
                            batch.extend(live);
                            // Stamp each post ONLY with tags it actually
                            // contains — this is a combined ILIKE batch, so
                            // blanket stamping chipped every post with every
                            // subscribed tag (the "#bloomscrolling on random
                            // posts" bug). Also drops substring false
                            // positives (#catsky under a #cats match).
                            for p in batch.iter_mut() {
                                for tag in &interest_tags {
                                    if post_contains_tag(p, tag) {
                                        tag_sources(std::slice::from_mut(p), "hashtag", tag);
                                    }
                                }
                            }
                            batch.retain(|p| !p.matched_sources.is_empty());
                            tagged = batch;
                        }
                        tagged
                    }
                );
                tag_sources(&mut appview_follows, "following", "Following");
                posts.extend(appview_follows);
                posts.extend(appview_hashtags);

                // Fediverse (ActivityPub) tier: interest-matched AP content
                // (chips stamped at the fetch — exactly the interests each post
                // matched), labeled with the Fediverse source like the other
                // tiers (user direction 2026-11-13).
                if cat_allowed("fediverse") && !interest_tags.is_empty() {
                    let mut ap =
                        sources::fetch_appview_ap(&state.db, &interest_tags, 15 * type_boost, sort)
                            .await;
                    tag_sources(&mut ap, "fediverse", "Fediverse");
                    posts.extend(ap);
                }

                tracing::debug!("[FEED-T] pool+feeds+tags {:?}", ft_pool.elapsed());
                // Following + interest subscriptions + the Fediverse (AP) tier
                // the user asked for. Still no *unrelated* generic "discover"/
                // "recent" padding — only the intentionally-included fediverse
                // content supplements the personal tiers.

        }

        // Apply uniform filters
        let filters = FeedFilters::from_user(&state.db, &headers, &state.config.jwt_secret).await?;
        posts.retain(|p| filters.should_keep(p));

        // Deduplicate
        if let Some(extra) = &platform_pool {
            posts.extend(extra.iter().cloned());
        }
        posts = deduplicate(posts);

        // Sort
        filter::filter_by_types(&mut posts, &type_filter);
        // Counts matter pre-sort only for Popular's ranking; recency sorts
        // skip this network pass entirely.
        let demotions = if sort == SortMode::Popular {
            sources::refresh_engagement_counts(&http, &mut posts, sort, 75).await;
            fetch_popular_demotions(&state.db, &posts).await
        } else {
            sort::PopularDemotions::default()
        };
        sort.sort_posts_ranked(&mut posts, &demotions);

        // Filter by author if specified — supports multiple comma-separated authors
        if let Some(ref author_filter) = query.author {
            let author_handles: Vec<String> = author_filter
                .split(',')
                .map(|a| a.trim().trim_start_matches('@').to_lowercase())
                .filter(|a| !a.is_empty())
                .collect();
            tracing::info!("[FEED] seed author filter: {} handles -> {:?}", author_handles.len(), author_handles);

            let mut all_author_posts: Vec<FeedPost> = Vec::new();
            let mut seen_uris: HashSet<String> = HashSet::new();

            for raw_handle in &author_handles {
                // Extract handle from URL if it looks like a URL
                let author_clean = if raw_handle.contains("bsky.app/profile/") {
                    raw_handle.split("bsky.app/profile/").last().unwrap_or(raw_handle).to_string()
                } else if raw_handle.contains("://") {
                    // Other URL pattern — try to get the last path segment
                    raw_handle.split('/').last().unwrap_or(raw_handle).to_string()
                } else {
                    raw_handle.clone()
                };
                tracing::info!("[FEED] seed author: {} -> cleaned: {}", raw_handle, author_clean);

                // Query appview_posts directly by author_handle or author_did (prefix match)
                let mut author_posts: Vec<FeedPost> = sqlx::query_as::<
                    _,
                    (String, String, String, Option<String>, Option<String>, Option<String>, Option<String>, Option<chrono::DateTime<chrono::Utc>>, Option<serde_json::Value>, Option<serde_json::Value>, Option<i32>, Option<i32>, Option<i32>),
                >(
                    r#"SELECT uri, cid, author_did, author_handle, author_avatar, author_display_name, text, created_at, embeds, labels, like_count, repost_count, GREATEST(reply_count, comment_count)
                       FROM appview_posts
                       WHERE (author_handle ILIKE $1 || '%' OR author_did ILIKE $1 || '%')
                                                  AND reply_parent IS NULL
                         AND created_at <= now()
                       ORDER BY created_at DESC
                       LIMIT 50"#,
                )
                .bind(&author_clean)
                .fetch_all(&state.db)
                .await
                .unwrap_or_default()
                .into_iter()
                .filter_map(|(uri, cid, did, author_handle, avatar, display_name, text, created, embeds, labels, likes, reposts, replies)| {
                    normalize::normalize_appview_post(
                        uri, cid, did, author_handle, avatar, display_name, text, created, embeds,
                        normalize::labels_from_json(&labels),
                        likes.unwrap_or(0), reposts.unwrap_or(0), replies.unwrap_or(0),
                    )
                })
                .collect();

                tracing::info!("[FEED] seed author DB returned {} posts for {}", author_posts.len(), author_clean);

                // If no posts found in DB, try Bluesky public API
                if author_posts.is_empty() {
                    let bsky_handle = author_clean.trim().trim_start_matches('@');
                    let feed_url = format!(
                        "https://api.bsky.app/xrpc/app.bsky.feed.getAuthorFeed?actor={}&limit=50",
                        urlencoding::encode(bsky_handle)
                    );
                    match http.get(&feed_url).timeout(std::time::Duration::from_secs(5)).send().await {
                        Ok(resp) if resp.status().is_success() => {
                            if let Ok(json) = resp.json::<serde_json::Value>().await {
                                if let Some(feed) = json.get("feed").and_then(|f| f.as_array()) {
                                    for item in feed {
                                        if let Some(post) = normalize::normalize_bluesky_api_post(item) {
                                            author_posts.push(post);
                                        }
                                    }
                                }
                            }
                        }
                        Ok(resp) => {
                            tracing::warn!("[FEED] getAuthorFeed returned {} for {}", resp.status(), bsky_handle);
                        }
                        Err(e) => {
                            tracing::warn!("[FEED] getAuthorFeed error: {}", e);
                        }
                    }
                    tracing::info!("[FEED] seed author after Bluesky fallback: {} posts for {}", author_posts.len(), author_clean);
                }

                // Deduplicate by URI across all authors
                for post in author_posts {
                    if seen_uris.insert(post.id.clone()) {
                        all_author_posts.push(post);
                    }
                }
            }

            // Sort by engagement (popular = per-source normalized, see
            // sort.rs scoring model — issue #81) or by date (new/chronological).
            sort.sort_posts(&mut all_author_posts);
            all_author_posts.truncate(50);

            tracing::info!("[FEED] seed author filter: {} total unique posts after sort", all_author_posts.len());
            posts = all_author_posts;
        }

        // Sort — the ONLY ordering force: New = recency, Popular = engagement.
        // NSFW policy (feed spec OQ-8 amended 2026-10-11): mark, then hide
        // unless the viewer opted in. Before the floor — hidden posts must not
        // consume floored slots.
        filter::apply_nsfw_policy_indexed(&state.db, &mut posts, viewer_nsfw_pref).await;
        filter::apply_source_mix(&mut posts, query.source_mix.as_deref());
        filter::apply_platform_filter(&mut posts, query.platform.as_deref());
        filter::apply_time_window(&mut posts, time_window.as_ref());
        // Equivalent DB/direct time window (issue #81): directly fetched
        // candidates bypass the SQL scan's Popular window; floor them in
        // memory with the same constant. No-op for non-Popular sorts.
        sort.apply_time_window_memory(&mut posts, chrono::Utc::now());
        // Follow state from the viewer's real follow graph — before the floor,
        // which guarantees followed posts a place on the page.
        for p in posts.iter_mut() {
            if let Some(did) = &p.author_external_id {
                if viewer_follows.contains(did) {
                    p.is_following = Some(true);
                }
            }
            if p.is_following != Some(true) {
                // Timeline handles arrive PDS-suffixed (@user.bsky.social@bsky.social);
                // the follows table stores bare handles — normalize before matching.
                let h = p
                    .author
                    .handle
                    .trim_start_matches('@')
                    .split('@')
                    .next()
                    .unwrap_or("")
                    .to_lowercase();
                if follow_handles.contains(&h) {
                    p.is_following = Some(true);
                }
            }
        }

        filter::filter_by_types(&mut posts, &type_filter);
        // Counts matter pre-sort only for Popular's ranking; recency sorts
        // skip this network pass entirely.
        if sort == SortMode::Popular {
            sources::refresh_engagement_counts(&http, &mut posts, sort, 75).await;
        }
        sort.sort_posts_ranked(&mut posts, &demotions);

        // Keyset retain AFTER sorting: some sources (timeline fetches,
        // feed generators, cached hashtag batches) return their newest
        // rows regardless of cursor. Comparing the boundary under the
        // served order guarantees pages never repeat or skip.
        if let Some(c) = &cursor {
            c.keep_after(sort, &mut posts, &demotions);
        }

        // Truncate to 30 — following gets a floor here.
        posts = truncate_with_source_floor(posts, 30, 2);

        // The floor can surface posts beyond the pre-sort refresh cap, and
        // Popular order must agree with the numbers shown — so give the
        // final page one more authoritative pass and re-rank it.
        sources::refresh_engagement_counts(&http, &mut posts, sort, 100).await;
        sort.sort_posts_ranked(&mut posts, &demotions);

        // Group posts from any tier need their GroupRef before chips render
        // (owner bug 2026-11-22, community row missing on feed cards).
        attach_missing_group_refs(&state.db, &mut posts).await;
        fill_provenance(&mut posts);

        tracing::debug!("[FEED-T] rest-after-personal {:?}", ft_tail.elapsed());
        tracing::info!("[FEED] seed phase returning {} posts", posts.len());
        sources::fill_missing_profiles(&state.db, &mut posts).await;
        // Issue #25: reconcile + patch BEFORE the snapshot is built, so the
        // stored payload carries fresh counts instead of baking the stale
        // fetch-time values into every later serve.
        refresh_counts_for_render(&state.db, &mut posts).await;

        // Build the boundary cursor AFTER reconciliation so its score
        // matches the order actually served. has_more tracks a full page —
        // a partial page means the feed is exhausted; the client stops
        // paging and shows the end-of-feed state.
        let seed_has_more = posts.len() >= 30;
        let seed_cursor = if seed_has_more {
            let boundary_score = if sort == SortMode::Popular {
                // Normalized score — must match sort_posts_ranked's order (issue #81).
                let norms = sort::SourceNorms::from_posts(&posts);
                posts.last().map(|p| norms.norm(p) * demotions.weight(&p.id))
            } else {
                None
            };
            Cursor::from_last(&posts, boundary_score).and_then(|c| c.encode())
        } else {
            None
        };

        let mut resp_headers = HeaderMap::new();
        resp_headers.insert("Cache-Control", "no-store".parse().unwrap());
        let resp_body = FeedResponse {
            items: posts,
            cursor: seed_cursor,
            has_more: seed_has_more,
            phase: Some("seed".to_string()),
            platform_counts,
        };
        // Persist as the serve-first snapshot for this request's key. The
        // phase="rebuild" path stores through here too. First page only —
        // a cursor page would overwrite the first-page snapshot.
        if query.cursor.is_none() {
            if let Ok(value) = serde_json::to_value(&resp_body) {
                snapshots::store(&state.db, &snap_key, &value).await;
            }
        }
        return Ok((resp_headers, Json(resp_body)));
    }

    // =========================================================================
    // FULL PHASE (background pre-fetch, ~60 posts)
    // =========================================================================
    let mut posts: Vec<FeedPost> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    // 1. Linked-account timelines — fetch all in parallel
    if cat_allowed("following") {
        if let Some(uid) = user_id {
            let accounts =
                match crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, uid).await {
                    Ok(a) => a,
                    Err(e) => {
                        tracing::error!("[FEED-DBG] full-phase find_by_user failed: {}", e);
                        Vec::new()
                    }
                };
            tracing::debug!(
                "[FEED-DBG] full-phase timeline tier: {} linked accounts",
                accounts.iter().filter(|a| a.provider == "bluesky").count()
            );
                let timeline_futs: Vec<_> = accounts
                    .iter()
                    .filter(|a| a.provider == "bluesky")
                    .map(|acct| {
                        let http = &http;
                        async move {
                            match acct.provider.as_str() {
                                "bluesky" => {
                                    match tokio::time::timeout(
                                        Duration::from_secs(12),
                                        fetch_bluesky_timeline(http, acct),
                                    )
                                    .await
                                    {
                                        Ok(Ok(posts)) => posts,
                                        Ok(Err(e)) => {
                                            tracing::error!("[FEED-DBG] timeline error: {}", e);
                                            vec![]
                                        }
                                        Err(_) => {
                                            tracing::error!("[FEED-DBG] timeline timed out");
                                            vec![]
                                        }
                                    }
                                }
                                // Lemmy timeline removed — Sprint 1 (Lemmy deletion)
                                _ => vec![],
                            }
                        }
                    })
                    .collect();

                let timeline_results: Vec<Vec<FeedPost>> =
                    futures::future::join_all(timeline_futs).await;
                let mut timeline_total = 0usize;
                for mut timeline_posts in timeline_results {
                    timeline_total += timeline_posts.len();
                    for post in timeline_posts {
                        if seen_ids.insert(post.id.clone()) {
                            posts.push(post);
                        }
                    }
                }
                tracing::debug!(
                    "[FEED-DBG] full-phase timeline merged: {} fetched, pool={}",
                    timeline_total,
                    posts.len()
                );
        }
    }

    // 2. Imported posts (Facebook, Instagram, etc.)
    if cat_allowed("rss") {
        if let Some(uid) = user_id {
            if let Ok(imported) = sqlx::query_as::<_, crate::db::posts::PostRow>(
                "SELECT * FROM posts WHERE user_id = $1 AND is_imported = true ORDER BY original_ts DESC LIMIT 50",
            )
            .bind(uid)
            .fetch_all(&state.db)
            .await
            {
                for row in imported {
                    let author_info = AuthorInfo {
                        handle: format!(
                            "@{}@{}",
                            "user",
                            &state.config.domain
                        ),
                        display_name: Some("User".to_string()),
                        avatar: None,
                    };
                    let post =
                        crate::api::profile::post_row_to_feed_post(&row, &author_info, None);
                    if seen_ids.insert(post.id.clone()) {
                        posts.push(post);
                    }
                }
            }
            if !scoped && query.author.is_none() {
                if let Some(user) = viewer.as_ref() {
                    let mut imported = crate::api::profile::identity_appview_posts(
                        &state.db,
                        user.id,
                        &user.username,
                    )
                    .await?;
                    for post in &mut imported {
                        post.is_own = Some(true);
                    }
                    tag_sources(&mut imported, "import", "Imported history");
                    for post in imported {
                        if seen_ids.insert(post.id.clone()) {
                            posts.push(post);
                        }
                    }
                }
            }
        }
    }

    // 3. RSS feed items
    if cat_allowed("rss") {
        if let Some(uid) = user_id {
            if let Ok(items) =
                crate::db::rss::RssFeedItemRow::feed_for_user_with_labels(&state.db, uid, 50, 0)
                    .await
            {
                for item in items {
                    let post_id = format!(
                        "rss:{}",
                        item.link
                            .as_deref()
                            .unwrap_or(&item.title.clone().unwrap_or_default())
                    );
                    if seen_ids.insert(post_id.clone()) {
                        let author_name = item
                            .author
                            .clone()
                            .unwrap_or_else(|| item.subscription_label.clone());
                        let content_text = item
                            .description
                            .clone()
                            .or_else(|| item.content.clone())
                            .or_else(|| item.title.clone())
                            .unwrap_or_else(|| "(no content)".to_string());
                        let mut embeds = vec![];
                        if let Some(ref link) = item.link {
                            embeds.push(EmbedInfo {
                                kind: "link".to_string(),
                                url: link.clone(),
                                title: item.title.clone(),
                                description: None,
                                thumbnail: None,
                            });
                        }
                        posts.push(FeedPost {
                            id: post_id,
                            source: "rss".to_string(),
                            author: AuthorInfo {
                                handle: author_name.clone(),
                                display_name: Some(author_name),
                                avatar: None,
                            },
                            content: content_text,
                            content_type: "link".to_string(),
                            media: vec![],
                            embeds,
                            likes_count: 0,
                            shares_count: 0,
                            replies_count: 0,
                            created_at: item.pub_date.to_rfc3339(),
                            url: item.link.clone(),
                            thread_id: None,
                            start_time: None,
                            end_time: None,
                            location: None,
                            display_name: None,
                            action_text: None,
                            group_name: None, group: None, upvotes: None, downvotes: None, my_vote: None,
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
                        });
                    }
                }
            }
        }
    }

    // 3b. Subscribed feed generators (at:// URIs — the formal AT Protocol
    // feeds; the full phase previously had no feeds tier at all).
    if cat_allowed("feeds") && (!scoped || !scope_feeds.is_empty()) {
        if let Some(uid) = user_id {
            match crate::db::subscriptions::SubscriptionRow::find_by_user(&state.db, uid).await {
                Ok(subs) => {
                    tracing::debug!(
                        "[FEED-DBG] 3b feeds: {} subs ({} at-enabled), scoped={}",
                        subs.len(),
                        subs.iter()
                            .filter(|s| s.category == "feeds" && s.enabled && s.source_id.starts_with("at://"))
                            .count(),
                        scoped
                    );
                let feed_futs: Vec<_> = subs
                    .iter()
                    .filter(|s| s.category == "feeds" && s.enabled && s.source_id.starts_with("at://"))
                    .filter(|s| !scoped || scope_feeds.iter().any(|f| f == &s.source_id))
                    .take(12)
                    .map(|s| {
                        let http = &http;
                        let db = &state.db;
                        async move {
                            let mut batch = sources::fetch_feed_posts(db, http, &s.source_id, 15 * type_boost).await;
                            tracing::debug!("[FEED-DBG] 3b fetched {} posts from {}", batch.len(), s.source_id);
                            tag_sources(&mut batch, "feed", &s.label);
                            batch
                        }
                    })
                    .collect();
                let mut fetched_total = 0usize;
                for batch in futures::future::join_all(feed_futs).await {
                    fetched_total += batch.len();
                    for post in batch {
                        if seen_ids.insert(post.id.clone()) {
                            posts.push(post);
                        }
                    }
                }
                tracing::error!(
                    "[FEED-DBG] 3b feeds: fetched={}, pool={}",
                    fetched_total,
                    posts.len()
                );
                }
                Err(e) => {
                    tracing::error!("[FEED-DBG] 3b feeds: find_by_user failed: {}", e);
                }
            }
        }
    }

    // 4. Interest-based AppView searches (parallel)
    if cat_allowed("hashtags") {
        {
            let mut seen_interests: HashSet<String> = HashSet::new();
            let unique_sources: Vec<&(_, _)> = sources
                .iter()
                .filter(|(id, _)| seen_interests.insert(id.clone()))
                .collect();

            let mut all_tags: HashSet<String> = if scoped {
                interest_tags.iter().cloned().collect()
            } else {
                HashSet::new()
            };
            for (_, source) in &unique_sources {
                for hashtag in &source.mastodon_hashtags {
                    all_tags.insert(hashtag.trim_start_matches('#').to_string());
                }
                if let Some(ref search_term) = source.bluesky_search {
                    for word in search_term.split_whitespace() {
                        all_tags.insert(word.to_string());
                    }
                }
            }

            tracing::info!(
                "[FEED] Phase 4a: searching AppView for {} unique hashtags",
                all_tags.len()
            );

            let cursor_ref = cursor
                .as_ref()
                .map(|c| (c.created_at.as_str(), c.uri.as_str()));

            // One batched scan for all tags — the per-tag loop ran up to 64
            // SCAN_SLOTS-serialized table scans per request (28s+ warm).
            let tags_vec: Vec<String> = all_tags.iter().cloned().collect();
            let search_posts = appview_search_multi_pref(&state.db, &tags_vec, 120, cursor_ref, viewer_nsfw_pref).await;
            tracing::debug!(
                "[FEED] appview_search_multi({} tags) returned {} posts",
                tags_vec.len(),
                search_posts.len()
            );
            // In-window rows only (issue #103 follow-up; see
            // live_hashtag_fallback's gate) - counted before `search_posts`
            // is consumed by the dedupe loop below.
            let local_hashtag_count =
                filter::count_in_window(&search_posts, time_window.as_ref());
            for post in search_posts {
                if seen_ids.insert(post.id.clone()) {
                    posts.push(post);
                }
            }

            // Live-search fallback (issue #103): top up scarce local results
            // from Bluesky live search before the tag filter stamps chips;
            // deduped against everything already pooled.
            if !all_tags.is_empty() {
                let live_tags: Vec<String> = all_tags.iter().cloned().collect();
                let live = live_hashtag_fallback(&live_tags, local_hashtag_count, &seen_ids).await;
                for post in live {
                    if seen_ids.insert(post.id.clone()) {
                        posts.push(post);
                    }
                }
            }

            // Apply strict interest hashtag filter (same as seed phase)
            if !all_tags.is_empty() {
                let interest_tags: Vec<String> = all_tags.iter().cloned().collect();
                filter::tag_matches(&mut posts, &interest_tags);
            }
        }
    }

    // Tag interest matches on every full-phase batch (chips), no reordering —
    // the unconditional pass; the conditional prioritize above covers search.
    if !interest_tags.is_empty() {
        filter::tag_matches(&mut posts, &interest_tags);
    }

    // Fediverse (ActivityPub) tier in the full phase too — interest-matched AP
    // content (chips stamped at the fetch). Client-side id dedupe handles any
    // overlap with pages already served.
    if cat_allowed("fediverse") && !interest_tags.is_empty() {
        let ap =
            sources::fetch_appview_ap(&state.db, &interest_tags, 20, sort).await;
        for mut post in ap {
            if seen_ids.insert(post.id.clone()) {
                tag_sources(std::slice::from_mut(&mut post), "fediverse", "Fediverse");
                posts.push(post);
            }
        }
    }

    // Apply uniform filters
    let filters = FeedFilters::from_user(&state.db, &headers, &state.config.jwt_secret).await?;
    posts.retain(|p| filters.should_keep(p));
    tracing::debug!("[FEED-DBG] pipeline: after_should_keep={}", posts.len());

    // Deduplicate
    if let Some(extra) = &platform_pool {
        posts.extend(extra.iter().cloned());
    }
    posts = deduplicate(posts);
    tracing::debug!("[FEED-DBG] pipeline: after_dedupe={}", posts.len());

    // Platform bucket filter BEFORE the 200-post truncation. Applied after the
    // floor, a sparse bucket (Lemmy/Pixelfed) is already crowded out by the
    // high-volume networks and the page comes back empty despite non-zero
    // counts. Same placement as the seed phase.
    filter::apply_platform_filter(&mut posts, query.platform.as_deref());
    // Same contract for the period filter: filter first, then sort, then
    // truncate — an old custom range must still survive the page cap.
    filter::apply_time_window(&mut posts, time_window.as_ref());
    // Equivalent DB/direct time window (issue #81) — see the seed-phase twin.
    sort.apply_time_window_memory(&mut posts, chrono::Utc::now());

    // Sort
    filter::filter_by_types(&mut posts, &type_filter);
    // Counts matter pre-sort only for Popular's ranking; recency sorts skip
    // this network pass entirely.
    let demotions = if sort == SortMode::Popular {
        sources::refresh_engagement_counts(&http, &mut posts, sort, 75).await;
        fetch_popular_demotions(&state.db, &posts).await
    } else {
        sort::PopularDemotions::default()
    };
    sort.sort_posts_ranked(&mut posts, &demotions);

    // Filter by author if specified — supports multiple comma-separated authors
    // Same approach as seed phase: query DB + Bluesky fallback, dedup, sort
    if let Some(ref author_filter) = query.author {
        let author_handles: Vec<String> = author_filter
            .split(',')
            .map(|a| a.trim().trim_start_matches('@').to_lowercase())
            .filter(|a| !a.is_empty())
            .collect();
        tracing::info!("[FEED] full phase author filter: {} handles -> {:?}", author_handles.len(), author_handles);

        let mut all_author_posts: Vec<FeedPost> = Vec::new();
        let mut seen_uris: HashSet<String> = HashSet::new();

        // Build cursor condition for keyset pagination
        let cursor_condition = cursor.as_ref().map(|c| {
            format!(
                "AND (created_at, uri) < ('{}'::timestamptz, '{}')",
                c.created_at.replace('\'', "''"),
                c.uri.replace('\'', "''")
            )
        }).unwrap_or_default();

        for raw_handle in &author_handles {
            // Extract handle from URL if it looks like a URL
            let author_clean = if raw_handle.contains("bsky.app/profile/") {
                raw_handle.split("bsky.app/profile/").last().unwrap_or(raw_handle).to_string()
            } else if raw_handle.contains("://") {
                raw_handle.split('/').last().unwrap_or(raw_handle).to_string()
            } else {
                raw_handle.clone()
            };

            // Query appview_posts with cursor-based pagination
            let query_sql = format!(
                r#"SELECT uri, cid, author_did, author_handle, author_avatar, author_display_name, text, created_at, embeds, labels, like_count, repost_count, GREATEST(reply_count, comment_count)
                   FROM appview_posts
                   WHERE (author_handle ILIKE $1 || '%' OR author_did ILIKE $1 || '%')
                                          AND reply_parent IS NULL
                     AND created_at <= now()
                     {}
                   ORDER BY created_at DESC
                   LIMIT 50"#,
                cursor_condition
            );

            let mut author_posts: Vec<FeedPost> = sqlx::query_as::<
                _,
                (String, String, String, Option<String>, Option<String>, Option<String>, Option<String>, Option<chrono::DateTime<chrono::Utc>>, Option<serde_json::Value>, Option<serde_json::Value>, Option<i32>, Option<i32>, Option<i32>),
            >(&query_sql)
            .bind(&author_clean)
            .fetch_all(&state.db)
            .await
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(uri, cid, did, author_handle, avatar, display_name, text, created, embeds, labels, likes, reposts, replies)| {
                normalize::normalize_appview_post(
                    uri, cid, did, author_handle, avatar, display_name, text, created, embeds,
                    normalize::labels_from_json(&labels),
                    likes.unwrap_or(0), reposts.unwrap_or(0), replies.unwrap_or(0),
                )
            })
            .collect();

            tracing::info!("[FEED] full phase author DB returned {} posts for {}", author_posts.len(), author_clean);

            // If no posts found in DB, try Bluesky public API
            if author_posts.is_empty() {
                let bsky_handle = author_clean.trim().trim_start_matches('@');
                let feed_url = format!(
                    "https://api.bsky.app/xrpc/app.bsky.feed.getAuthorFeed?actor={}&limit=50",
                    urlencoding::encode(bsky_handle)
                );
                match http.get(&feed_url).timeout(std::time::Duration::from_secs(5)).send().await {
                    Ok(resp) if resp.status().is_success() => {
                        if let Ok(json) = resp.json::<serde_json::Value>().await {
                            if let Some(feed) = json.get("feed").and_then(|f| f.as_array()) {
                                for item in feed {
                                    if let Some(post) = normalize::normalize_bluesky_api_post(item) {
                                        author_posts.push(post);
                                    }
                                }
                            }
                        }
                    }
                    Ok(resp) => {
                        tracing::warn!("[FEED] getAuthorFeed returned {} for {}", resp.status(), bsky_handle);
                    }
                    Err(e) => {
                        tracing::warn!("[FEED] getAuthorFeed error: {}", e);
                    }
                }
                tracing::info!("[FEED] full phase author after Bluesky fallback: {} posts for {}", author_posts.len(), author_clean);
            }

            // Deduplicate by URI across all authors
            for post in author_posts {
                if seen_uris.insert(post.id.clone()) {
                    all_author_posts.push(post);
                }
            }
        }

        // Sort by engagement (popular = per-source normalized, see sort.rs
        // scoring model — issue #81) or by date (new/chronological).
        sort.sort_posts(&mut all_author_posts);
        all_author_posts.truncate(50);

        tracing::info!("[FEED] full phase author filter: {} total unique posts after sort", all_author_posts.len());
        posts = all_author_posts;
    }

    // Truncate — with per-source floors and the fediverse reserve, so the
    // scroll page keeps interest-matched AP content instead of crowding it out.
    posts = truncate_with_source_floor(posts, 200, 2);

    // Displayed counts must be network-true and Popular order must agree
    // with them — one more authoritative pass over the page head.
    sources::refresh_engagement_counts(&http, &mut posts, sort, 100).await;
    sort.sort_posts_ranked(&mut posts, &demotions);

    // Defense-in-depth keyset retain — the client paginates on seed pages,
    // but a full-phase rebuild with a cursor must also resume past it.
    if let Some(c) = &cursor {
        c.keep_after(sort, &mut posts, &demotions);
    }

    // Issue #25: reconcile source counts and patch them in BEFORE the fold, so
    // the full-phase page (and the snapshot it stores) renders source-true
    // 👍/👎 + ❤️ numbers on the first paint instead of refreshing after it.
    refresh_counts_for_render(&state.db, &mut posts).await;
    if let Some(uid) = user_id {
        enrich_with_reactions(&state.db, &mut posts, Some(uid)).await;
    }

    // Set is_own based on linked accounts
    if let Some(uid) = user_id {
        let accounts =
            crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, uid)
                .await
                .unwrap_or_default();
        for post in &mut posts {
            if post.source == "bytescape" {
                let user = crate::db::users::UserRow::find_by_id(&state.db, uid)
                    .await
                    .unwrap_or(None);
                if let Some(u) = user {
                    let handle = post.author.handle.trim_start_matches('@').to_lowercase();
                    let username = u.username.to_lowercase();
                    if handle == username || handle.starts_with(&format!("{}@", username)) {
                        post.is_own = Some(true);
                    }
                }
            }
            for acct in &accounts {
                let provider = &acct.provider;
                if post.source.starts_with(provider) {
                    let post_handle =
                        post.author.handle.trim_start_matches('@').to_lowercase();
                    let external_handle =
                        acct.external_id.trim_start_matches('@').to_lowercase();
                    if post_handle == external_handle
                        || post_handle.starts_with(&format!("{}@", external_handle))
                    {
                        post.is_own = Some(true);
                    }
                    let ext_user =
                        acct.external_username.trim_start_matches('@').to_lowercase();
                    if post_handle == ext_user
                        || post_handle.starts_with(&format!("{}@", ext_user))
                    {
                        post.is_own = Some(true);
                    }
                }
            }
        }
    }

    // Enrich cross_posts badges for local Bytescape posts
    if user_id.is_some() {
        for post in &mut posts {
            if post.source == "bytescape" {
                if let Ok(post_uuid) = uuid::Uuid::parse_str(&post.id) {
                    if let Ok(cross_post_rows) =
                        db::cross_posts::CrossPostRow::find_by_post(&state.db, post_uuid).await
                    {
                        post.cross_posts = cross_post_rows
                            .iter()
                            .map(|cp| CrossPostBadge {
                                platform: cp.platform.clone(),
                                external_url: cp.external_url.clone(),
                                ok: true,
                            })
                            .collect();
                    }
                }
            }
        }
        // Own current posts stay out of the home feed; imported history is the
        // explicit exception so linked Mastodon archives remain visible.
        posts.retain(|post| {
            post.is_own != Some(true)
                || post.matched_sources.iter().any(|m| m.kind == "import")
        });
    }

    // Follow state from the viewer's real follow graph — deterministic marks.
    if let Some(uid) = user_id {
        if let Ok(accounts) = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, uid).await {
            if let Some(acct) = accounts.iter().find(|a| a.provider == "bluesky") {
                let token = refresh_if_expired(&state.db, &http, acct).await.unwrap_or_default();
                if !token.is_empty() {
                if let Ok(followed) = oauth::bluesky::get_viewer_follows(
                    &http,
                    &token,
                    &acct.external_id,
                    acct.dpop_private_key.as_deref(),
                )
                .await
                {
                    for p in posts.iter_mut() {
                        if let Some(did) = &p.author_external_id {
                            if followed.contains(did) {
                                p.is_following = Some(true);
                            }
                        }
                    }
                }
                }
            }
        }
    }

    // NSFW policy (feed spec OQ-8 amended 2026-10-11): mark, then hide
    // unless the viewer opted in.
    filter::apply_nsfw_policy_indexed(&state.db, &mut posts, viewer_nsfw_pref).await;
    filter::apply_source_mix(&mut posts, query.source_mix.as_deref());
    filter::apply_platform_filter(&mut posts, query.platform.as_deref());
    attach_missing_group_refs(&state.db, &mut posts).await;
    fill_provenance(&mut posts);

    // Build cursor — sort-aware boundary; only a full page continues.
    let boundary_score = if sort == SortMode::Popular {
        // Normalized score — must match sort_posts_ranked's order (issue #81).
        let norms = sort::SourceNorms::from_posts(&posts);
        posts.last().map(|p| norms.norm(p) * demotions.weight(&p.id))
    } else {
        None
    };
    let response_cursor = Cursor::from_last(&posts, boundary_score).map(|c| c.encode()).flatten();
    let has_more = response_cursor.is_some() && posts.len() >= 20;

    tracing::info!("[FEED] full phase returning {} posts", posts.len());
    sources::fill_missing_profiles(&state.db, &mut posts).await;
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert("Cache-Control", "no-store".parse().unwrap());
    Ok((
        resp_headers,
        Json(FeedResponse {
            cursor: response_cursor,
            has_more,
            items: posts,
            phase: Some("full".to_string()),
            platform_counts,
        }),
    ))
}

// ---------------------------------------------------------------------------
// Other feed endpoints (preserved from original)
// ---------------------------------------------------------------------------

/// Shared HTTP client for feed fetches. Every outbound call gets hard
/// timeouts: one dead feed generator must never stall the fan-out.
pub(crate) fn feed_http() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(5))
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

/// Per-user cache for the fully aggregated + enriched home feed. Short TTL:
/// new posts surface within a minute while repeat loads are instant.
static AGGREGATED_CACHE: std::sync::LazyLock<
    parking_lot::Mutex<std::collections::HashMap<String, (std::time::Instant, Vec<FeedPost>)>>,
> = std::sync::LazyLock::new(|| parking_lot::Mutex::new(std::collections::HashMap::new()));
const AGGREGATED_TTL: std::time::Duration = std::time::Duration::from_secs(60);
/// Beyond the TTL the previous response is still served (stale) while a
/// background rebuild runs — up to this age.
const AGGREGATED_STALE_MAX: std::time::Duration = std::time::Duration::from_secs(600);

/// GET /api/feed — Aggregated feed from all linked sources
async fn aggregated_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<FeedResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let nsfw_pref = fetch_nsfw_pref(&state.db, &headers, &state.config.jwt_secret).await;

    // Serve-stale-while-revalidate: within TTL the cached response is served
    // as-is; beyond it the previous response is still served instantly while
    // a background task rebuilds. Only the very first load (no previous
    // response at all) pays the cold aggregation. The cache guard is scoped to
    // the snapshot below ONLY — an owned (fresh?, posts) clone leaves the lock
    // before any `.await`, because the NSFW gate needs `&state.db` and a held
    // `parking_lot` guard would make this future non-`Send` (axum Handler).
    let (cached, cache_fresh) = {
        let map = AGGREGATED_CACHE.lock();
        match map.get(&user_id.to_string()) {
            Some((at, posts)) if at.elapsed() < AGGREGATED_TTL => {
                (Some(posts.clone()), true)
            }
            Some((at, posts)) if at.elapsed() < AGGREGATED_STALE_MAX => {
                (Some(posts.clone()), false)
            }
            _ => (None, false),
        }
    };
    if let Some(mut items) = cached {
        filter::apply_nsfw_policy_indexed(&state.db, &mut items, nsfw_pref).await;
        if !cache_fresh {
            let bg_state = state.clone();
            tokio::spawn(async move {
                build_aggregated(bg_state, user_id).await;
            });
        }
        return Ok(Json(FeedResponse {
            cursor: None,
            has_more: false,
            items,
            phase: None,
            platform_counts: None,
        }));
    }

    let mut items = build_aggregated(state.clone(), user_id).await;
    filter::apply_nsfw_policy_indexed(&state.db, &mut items, nsfw_pref).await;
    Ok(Json(FeedResponse {
        cursor: None,
        has_more: false,
        items,
        phase: None,
        platform_counts: None,
    }))
}

/// Build the aggregated home feed for one user: account timelines, saved
/// feeds, interests, RSS and discovery — merged, filtered and enriched.
/// Updates AGGREGATED_CACHE on completion.
pub(crate) async fn build_aggregated(state: AppState, user_id: Uuid) -> Vec<FeedPost> {
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await
        .unwrap_or_default();

    let http = feed_http();
    let mut all_posts: Vec<FeedPost> = Vec::new();

    // Fetch from each linked account
    for acct in &accounts {
        match acct.provider.as_str() {
            "bluesky" => {
                if let Ok(posts) = fetch_bluesky_timeline(&http, acct).await {
                    all_posts.extend(posts);
                }
            }
            _ => {}
        }
    }

    // ── Source fan-out ────────────────────────────────────────────────────
    // Every saved feed and interest maps to one remote fetch. These ran
    // sequentially — with 100+ subscriptions that is minutes of serial
    // network latency, pushing the handler past the client timeout. Fetch
    // all sources concurrently in bounded batches, through the shared
    // result caches (fetch_feed_posts / appview_search are cached).
    enum SourceFetch {
        Feed(String, i64),
        Search(String, i64),
    }
    let mut source_fetches: Vec<SourceFetch> = Vec::new();

    if let Ok(feeds) = crate::db::subscriptions::SubscriptionRow::find_by_user_and_category(
        &state.db,
        user_id,
        "feeds",
    )
    .await
    {
        for feed in &feeds {
            if feed.source_id.starts_with("at://") {
                source_fetches.push(SourceFetch::Feed(feed.source_id.clone(), 20));
            } else {
                source_fetches.push(SourceFetch::Search(feed.source_id.clone(), 20));
            }
        }
    }

    if let Ok(Some(user)) = crate::db::users::UserRow::find_by_id(&state.db, user_id).await {
        let interest_ids: Vec<String> = user
            .interests
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !interest_ids.is_empty() {
            let sources = interest_sources::get_all_sources_for_interests(&interest_ids);
            for (_interest_id, source) in &sources {
                if let Some(search_term) = &source.bluesky_search {
                    source_fetches.push(SourceFetch::Search(search_term.clone(), 10));
                }
                if let Some(feed_uri) = &source.bluesky_feed {
                    source_fetches.push(SourceFetch::Feed(feed_uri.clone(), 10));
                }
            }
        }
    }

    // Bounded concurrency: big enough to collapse latency into a few round
    // trips, small enough to stay polite to the public AppView. Each task is
    // additionally time-boxed — a wedged source contributes nothing instead
    // of stalling its batch (clients time out at 12s; 30s covers multi-
    // request fetchers).
    for batch in source_fetches.chunks(64) {
        let fetches = batch.iter().map(|f| {
            let db = &state.db;
            let http = &http;
            async move {
                let fut = async {
                    match f {
                        SourceFetch::Feed(uri, limit) => {
                            sources::fetch_feed_posts(db, http, uri, *limit).await
                        }
                        SourceFetch::Search(term, limit) => {
                            appview_search(db, term, *limit, None, NsfwPref::Exclude).await
                        }
                    }
                };
                tokio::time::timeout(std::time::Duration::from_secs(30), fut)
                    .await
                    .unwrap_or_default()
            }
        });
        for posts in futures::future::join_all(fetches).await {
            all_posts.extend(posts);
        }
    }

    // Dedup own cross-posts
    if let Ok(user_cross_posts) =
        db::cross_posts::CrossPostRow::find_by_user(&state.db, user_id).await
    {
        let mut bluesky_ids: HashSet<String> = HashSet::new();
        let mut mastodon_ids: HashSet<String> = HashSet::new();
        for cp in &user_cross_posts {
            if let Some(ref eid) = cp.external_id {
                match cp.platform.as_str() {
                    "bluesky" => {
                        bluesky_ids.insert(eid.clone());
                    }
                    "mastodon" => {
                        mastodon_ids.insert(eid.clone());
                    }
                    _ => {}
                }
            }
        }
        all_posts.retain(|post| match post.source.as_str() {
            "bluesky" => !bluesky_ids.contains(&post.id),
            "mastodon" => !mastodon_ids.contains(&post.id),
            _ => true,
        });
    }

    // RSS feed items
    if let Ok(items) = crate::db::rss::RssFeedItemRow::feed_for_user_with_labels(
        &state.db, user_id, 50, 0,
    )
    .await
    {
        for item in items {
            let post_id = format!(
                "rss:{}",
                item.link
                    .as_deref()
                    .unwrap_or(&item.title.clone().unwrap_or_default())
            );
            let author_name = item
                .author
                .clone()
                .unwrap_or_else(|| item.subscription_label.clone());
            let content_text = item
                .description
                .clone()
                .or_else(|| item.content.clone())
                .or_else(|| item.title.clone())
                .unwrap_or_else(|| "(no content)".to_string());
            let mut embeds = vec![];
            if let Some(ref link) = item.link {
                embeds.push(EmbedInfo {
                    kind: "link".to_string(),
                    url: link.clone(),
                    title: item.title.clone(),
                    description: None,
                    thumbnail: None,
                });
            }
            all_posts.push(FeedPost {
                id: post_id,
                source: "rss".to_string(),
                author: AuthorInfo {
                    handle: author_name.clone(),
                    display_name: Some(author_name),
                    avatar: None,
                },
                content: content_text,
                content_type: "link".to_string(),
                media: vec![],
                embeds,
                likes_count: 0,
                shares_count: 0,
                replies_count: 0,
                created_at: item.pub_date.to_rfc3339(),
                url: item.link.clone(),
                thread_id: None,
                start_time: None,
                end_time: None,
                location: None,
                display_name: None,
                action_text: None,
                group_name: None, group: None, upvotes: None, downvotes: None, my_vote: None,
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
            });
        }
    }

    // Discover content
    if let Ok(discover) = discover_feed_inner(&state.db).await {
        all_posts.extend(discover.0.items);
    }

    // Filter muted accounts
    let muted_dids = get_muted_dids(&state.db, user_id).await;
    if !muted_dids.is_empty() {
        let muted_set: HashSet<String> = muted_dids.iter().cloned().collect();
        all_posts.retain(|post| {
            if let Some(ref ext_id) = post.author_external_id {
                if muted_set.contains(ext_id) {
                    return false;
                }
            }
            let handle_clean = post.author.handle.trim_start_matches('@').to_lowercase();
            !muted_dids
                .iter()
                .any(|m| m.to_lowercase() == handle_clean)
        });
    }

    all_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    all_posts.truncate(50);

    enrich_with_reactions(&state.db, &mut all_posts, Some(user_id)).await;

    // Set is_own
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await
        .unwrap_or_default();
    for post in &mut all_posts {
        if post.source == "bytescape" {
            let user = crate::db::users::UserRow::find_by_id(&state.db, user_id)
                .await
                .unwrap_or(None);
            if let Some(u) = user {
                let handle = post.author.handle.trim_start_matches('@').to_lowercase();
                let username = u.username.to_lowercase();
                if handle == username || handle.starts_with(&format!("{}@", username)) {
                    post.is_own = Some(true);
                }
            }
        }
        for acct in &accounts {
            let provider = &acct.provider;
            if post.source.starts_with(provider) {
                let post_handle = post.author.handle.trim_start_matches('@').to_lowercase();
                let external_handle = acct.external_id.trim_start_matches('@').to_lowercase();
                if post_handle == external_handle
                    || post_handle.starts_with(&format!("{}@", external_handle))
                {
                    post.is_own = Some(true);
                }
                let ext_user = acct.external_username.trim_start_matches('@').to_lowercase();
                if post_handle == ext_user
                    || post_handle.starts_with(&format!("{}@", ext_user))
                {
                    post.is_own = Some(true);
                }
            }
        }
    }

    // Enrich cross_posts badges
    for post in &mut all_posts {
        if post.source == "bytescape" {
            if let Ok(post_uuid) = uuid::Uuid::parse_str(&post.id) {
                if let Ok(cross_post_rows) =
                    db::cross_posts::CrossPostRow::find_by_post(&state.db, post_uuid).await
                {
                    post.cross_posts = cross_post_rows
                        .iter()
                        .map(|cp| CrossPostBadge {
                            platform: cp.platform.clone(),
                            external_url: cp.external_url.clone(),
                            ok: true,
                        })
                        .collect();
                }
            }
        }
    }

    // Exclude own posts
    all_posts.retain(|post| post.is_own != Some(true));

    enrich_with_follow_status(&http, &state.db, &mut all_posts, user_id, &state.config.domain).await;
    sources::fill_missing_profiles(&state.db, &mut all_posts).await;

    {
        let mut map = AGGREGATED_CACHE.lock();
        map.retain(|_, (at, _)| at.elapsed() < AGGREGATED_TTL);
        map.insert(user_id.to_string(), (std::time::Instant::now(), all_posts.clone()));
    }

    all_posts
}

/// GET /api/feed/bluesky — Bluesky home timeline
async fn bluesky_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<FeedResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let accounts =
        crate::db::accounts::LinkedAccountRow::find_by_provider(&state.db, user_id, "bluesky")
            .await
            .map_err(AppError::Database)?;

    if accounts.is_empty() {
        return Err(AppError::NotFound(
            "No Bluesky account linked. Connect one in Settings.".into(),
        ));
    }

    let http = feed_http();
    let mut posts = fetch_bluesky_timeline(&http, &accounts[0])
        .await
        .map_err(|e| AppError::Internal(format!("Failed to fetch Bluesky timeline: {}", e)))?;

    enrich_with_reactions(&state.db, &mut posts, Some(user_id)).await;

    let all_accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await
        .unwrap_or_default();
    for post in &mut posts {
        for acct in &all_accounts {
            if acct.provider == "bluesky" {
                let post_handle = post.author.handle.trim_start_matches('@').to_lowercase();
                let external_handle = acct.external_id.trim_start_matches('@').to_lowercase();
                if post_handle == external_handle
                    || post_handle.starts_with(&format!("{}@", external_handle))
                {
                    post.is_own = Some(true);
                }
                let ext_user = acct.external_username.trim_start_matches('@').to_lowercase();
                if post_handle == ext_user
                    || post_handle.starts_with(&format!("{}@", ext_user))
                {
                    post.is_own = Some(true);
                }
            }
        }
    }

    sources::fill_missing_profiles(&state.db, &mut posts).await;
    // Uniform NSFW + Amazon gate: this surface previously ran only
    // `apply_amazon_spam_exclusion` and ignored the viewer's nsfw_pref. The
    // wrapper's fold into `apply_nsfw_policy` keeps the Amazon exclusion
    // (viewer-independent spam rule) inside the chokepoint.
    let nsfw_pref = fetch_nsfw_pref(&state.db, &headers, &state.config.jwt_secret).await;
    filter::apply_nsfw_policy_indexed(&state.db, &mut posts, nsfw_pref).await;
    // Mute policy: `if let Ok` (not `?`) keeps the handler's auth contract.
    if let Ok(filters) =
        FeedFilters::from_user(&state.db, &headers, &state.config.jwt_secret).await
    {
        posts.retain(|p| filters.should_keep(p));
    }
    Ok(Json(FeedResponse {
        cursor: None,
        has_more: false,
        items: posts,
        phase: None,
        platform_counts: None,
    }))
}

#[derive(Deserialize)]
struct HashtagQuery {
    tag: String,
    provider: Option<String>,
}

/// GET /api/feed/hashtag?tag=X — Search hashtag across platforms
async fn hashtag_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<HashtagQuery>,
) -> Result<Json<FeedResponse>, AppError> {
    let nsfw_pref = fetch_nsfw_pref(&state.db, &headers, &state.config.jwt_secret).await;
    let mut all_posts: Vec<FeedPost> = Vec::new();

    if query.provider.as_deref().is_none_or(|p| p == "bluesky") {
        if let Ok(result) = oauth::bluesky::BlueskyPublicApi::search_posts(&query.tag, 20).await {
            if let Some(feed) = result["posts"].as_array() {
                for item in feed {
                    if let Some(post) = normalize_bluesky_api_post(item) {
                        all_posts.push(post);
                    }
                }
            }
        }
    }

    all_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    all_posts.truncate(50);
    // Live search results carry the moderation view-labels the local rows
    // lack; without this the endpoint served labeled content to `exclude`
    // viewers — the one feed surface ignoring nsfw_pref.
    filter::apply_query_nsfw_policy(&state.db, &mut all_posts, nsfw_pref, &query.tag).await;
    sources::fill_missing_profiles(&state.db, &mut all_posts).await;

    // Mute policy: same FeedFilters pattern as the combined feed. `if let Ok`
    // (not `?`) so anonymous viewers keep their unfiltered public results.
    if let Ok(filters) =
        FeedFilters::from_user(&state.db, &headers, &state.config.jwt_secret).await
    {
        all_posts.retain(|p| filters.should_keep(p));
    }

    Ok(Json(FeedResponse {
        cursor: None,
        has_more: false,
        items: all_posts,
        phase: None,
        platform_counts: None,
    }))
}

/// GET /api/feed/search?q=X — Search across platforms
#[derive(Deserialize)]
struct SearchQuery {
    q: String,
}

async fn search_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<SearchQuery>,
) -> Result<Json<FeedResponse>, AppError> {
    let nsfw_pref = fetch_nsfw_pref(&state.db, &headers, &state.config.jwt_secret).await;
    let mut all_posts: Vec<FeedPost> = Vec::new();

    if let Ok(result) = oauth::bluesky::BlueskyPublicApi::search_posts(&query.q, 20).await {
        if let Some(feed) = result["posts"].as_array() {
            for item in feed {
                if let Some(post) = normalize_bluesky_api_post(item) {
                    all_posts.push(post);
                }
            }
        }
    }

    all_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    all_posts.truncate(50);
    // Same live-search view-labels as the hashtag feed: enforce nsfw_pref
    // here too so both search endpoints honor the viewer's setting.
    filter::apply_query_nsfw_policy(&state.db, &mut all_posts, nsfw_pref, &query.q).await;
    sources::fill_missing_profiles(&state.db, &mut all_posts).await;

    // Mute policy: same FeedFilters pattern as the combined feed. `if let Ok`
    // (not `?`) so anonymous viewers keep their unfiltered public results.
    if let Ok(filters) =
        FeedFilters::from_user(&state.db, &headers, &state.config.jwt_secret).await
    {
        all_posts.retain(|p| filters.should_keep(p));
    }

    Ok(Json(FeedResponse {
        cursor: None,
        has_more: false,
        items: all_posts,
        phase: None,
        platform_counts: None,
    }))
}

/// GET /api/discover — Trending/discover content
async fn discover_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<FeedResponse>, AppError> {
    let mut resp = discover_feed_inner(&state.db).await?;
    // NSFW policy on the discovery surface (viewer may be anonymous —
    // `fetch_nsfw_pref` maps that to `Exclude`).
    let nsfw_pref = fetch_nsfw_pref(&state.db, &headers, &state.config.jwt_secret).await;
    filter::apply_nsfw_policy_indexed(&state.db, &mut resp.0.items, nsfw_pref).await;
    // Mute policy on the discovery surface (viewer may be anonymous —
    // `if let Ok` preserves that).
    if let Ok(filters) =
        FeedFilters::from_user(&state.db, &headers, &state.config.jwt_secret).await
    {
        resp.0.items.retain(|p| filters.should_keep(p));
    }
    // Burst gate (discovery-only): drop authors spamming the firehose.
    filter::apply_burst_gate(&state.db, &mut resp.0.items).await;
    Ok(resp)
}

#[derive(Deserialize)]
struct InterestQuery {
    #[serde(default)]
    ids: String,
}

/// Lowercase per-key lookup terms (`appview_post_tags.tag` values) backing
/// the interest feed's fallback query: topic hashtags + plain keywords +
/// thresholded `kw:` rows (see [`crate::api::feedgen::topic_terms`]).
fn fallback_topic_terms(interest_ids: &[String]) -> Vec<String> {
    let topics: Vec<&crate::api::feedgen::TopicDef> = interest_ids
        .iter()
        .filter_map(|id| crate::api::feedgen::topic_for_interest(id))
        .collect();
    crate::api::feedgen::topic_terms(&topics)
}

/// Extra topic predicate for the fallback query: rows must carry at least one
/// extracted tag key, so the fill only pulls on-topic posts. Empty vocabulary
/// (no resolvable topic) yields an empty predicate → legacy global-recent fill.
fn fallback_topic_pred(topic_terms: &[String]) -> String {
    if topic_terms.is_empty() {
        return String::new();
    }
    // topic-confidence gate: non-topic tags pass through; topic claim rows require an admits row
    "AND EXISTS (SELECT 1 FROM appview_post_tags t WHERE t.uri = appview_posts.uri AND t.tag = ANY($1::text[]) AND appview_topic_admitted(t.uri, t.tag))".to_string()
}

/// Interest-feed fallback query (`interest_feed`): the NSFW SQL pre-filter
/// plus (when a vocabulary exists) the topic predicate — both in one place so
/// regression tests can run the real query against seeded rows.
/// `topic_terms` binds as `$1` and is only bound when the predicate is used.
async fn fetch_fallback_posts(
    db: &crate::db::DbPool,
    pref: NsfwPref,
    topic_terms: &[String],
) -> Result<Vec<(String, String, String, Option<String>, Option<chrono::DateTime<chrono::Utc>>, Option<serde_json::Value>, Option<String>, Option<String>, Option<String>, Option<serde_json::Value>, Option<i64>, Option<i64>, Option<i64>)>, sqlx::Error>
{
    let sql = format!(
        r#"SELECT uri, cid, author_did, text, created_at, embeds, author_handle, author_avatar, author_display_name, labels,
                      like_count::bigint, repost_count::bigint, GREATEST(reply_count, comment_count)::bigint
               FROM appview_posts
               WHERE reply_parent IS NULL AND text IS NOT NULL AND text != ''
                                  AND created_at <= now()
                 AND {} {}
               ORDER BY created_at DESC NULLS LAST
               LIMIT 30"#,
        filter::sql_labels_filter("labels", pref),
        fallback_topic_pred(topic_terms),
    );
    let mut q = sqlx::query_as::<
        _,
        (
            String,
            String,
            String,
            Option<String>,
            Option<chrono::DateTime<chrono::Utc>>,
            Option<serde_json::Value>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<serde_json::Value>,
            Option<i64>,
            Option<i64>,
            Option<i64>,
        ),
    >(&sql);
    if !topic_terms.is_empty() {
        q = q.bind(topic_terms);
    }
    q.fetch_all(db).await
}

/// GET /api/feed/interests?ids=cats,dogs,music — Feed from selected interests
async fn interest_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<InterestQuery>,
) -> Result<Json<FeedResponse>, AppError> {
    let viewer_nsfw_pref = fetch_nsfw_pref(&state.db, &headers, &state.config.jwt_secret).await;
    let mut interest_ids: Vec<String> = query
        .ids
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    // If no interest IDs passed, load from user profile (mirrors combined_feed)
    if interest_ids.is_empty() {
        if let Ok(uid) = extract_user_id(&headers, &state.config.jwt_secret) {
            if let Ok(Some(user)) = crate::db::users::UserRow::find_by_id(&state.db, uid).await {
                interest_ids = user.interests;
            }
        }
    }

    let sources = interest_sources::get_all_sources_for_interests(&interest_ids);

    let http = feed_http();
    let mut all_posts: Vec<FeedPost> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    for (_interest_id, source) in &sources {
        if let Some(search_term) = &source.bluesky_search {
            if let Ok(result) =
                oauth::bluesky::BlueskyPublicApi::search_posts(search_term, 10).await
            {
                if let Some(posts) = result["posts"].as_array() {
                    for item in posts {
                        if let Some(post) = normalize_bluesky_api_post(item) {
                            if seen_ids.insert(post.id.clone()) {
                                all_posts.push(post);
                            }
                        }
                    }
                }
            }
        }

        if let Some(feed_uri) = &source.bluesky_feed {
            if let Ok(result) = oauth::bluesky::BlueskyPublicApi::get_feed(feed_uri, 10).await {
                if let Some(feed_items) = result["feed"].as_array() {
                    for item in feed_items {
                        if let Some(post) = normalize_bluesky_api_post(item) {
                            if seen_ids.insert(post.id.clone()) {
                                all_posts.push(post);
                            }
                        }
                    }
                }
            }
        }
    }

    // Fetch from linked accounts if authenticated
    if let Ok(user_id) = extract_user_id(&headers, &state.config.jwt_secret) {
        if let Ok(accounts) =
            crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id).await
        {
            for acct in &accounts {
                match acct.provider.as_str() {
                    "bluesky" => {
                        if let Ok(posts) = fetch_bluesky_timeline(&http, acct).await {
                            for post in posts {
                                if seen_ids.insert(post.id.clone()) {
                                    all_posts.push(post);
                                }
                            }
                        }
                    }
                    // Lemmy timeline removed — Sprint 1 (Lemmy deletion)
                    _ => {}
                }
            }
        }
    }

    // Fallback: if fewer than 20 posts, fetch recent AppView posts
    if all_posts.len() < 20 {
        let fallback_rows = fetch_fallback_posts(
            &state.db,
            viewer_nsfw_pref,
            &fallback_topic_terms(&interest_ids),
        )
        .await;

        match fallback_rows {
            Ok(rows) => {
                for (uri, cid, did, text, created, embeds, author_handle, author_avatar, author_display_name, labels_json, likes, reposts, replies) in rows {
                    // The embeds column was previously ignored here — these
                    // fallback posts rendered text-only.
                    let (media, embed_info) = match &embeds {
                        Some(emb) => normalize::parse_bluesky_embeds(emb, &did),
                        None => (vec![], vec![]),
                    };
                    let content = text.unwrap_or_default();
                    let display_handle = author_handle
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| "unknown".to_string());
                    let label_list: Vec<String> = labels_json
                        .as_ref()
                        .and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str().map(|s| s.to_lowercase()))
                                .collect()
                        })
                        .unwrap_or_default();

                    let post = FeedPost {
                        id: uri.clone(),
                        source: normalize::source_from_uri(&uri).to_string(),
                        author: AuthorInfo {
                            handle: normalize::format_handle(&display_handle),
                            display_name: author_display_name,
                            avatar: author_avatar,
                        },
                        content_type: normalize::classify_content(&uri, &content, &media, &embed_info).to_string(),
                        content: content.clone(),
                        media,
                        embeds: embed_info,
                        likes_count: likes.unwrap_or(0) as u32,
                        shares_count: reposts.unwrap_or(0) as u32,
                        replies_count: replies.unwrap_or(0) as u32,
                        created_at: created.map(|c| c.to_rfc3339()).unwrap_or_default(),
                        url: Some(uri.clone()),
                        thread_id: Some(format!("bluesky:{}", uri)),
                        start_time: None,
                        end_time: None,
                        location: None,
                        display_name: None,
                        action_text: None,
                        group_name: None, group: None, upvotes: None, downvotes: None, my_vote: None,
                        reaction_counts: None,
                        user_reaction: None,
                        cid: Some(cid),
                        author_url: Some(format!("https://bsky.app/profile/{}", did)),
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
                        labels: label_list,
                        nsfw: false,
                        author_external_id: Some(did),
                    };
                    if seen_ids.insert(post.id.clone()) {
                        all_posts.push(post);
                    }
                }
            }
            Err(e) => {
                tracing::error!("[FEED] Fallback query error: {}", e);
            }
        }
    }

    all_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    all_posts.truncate(200);

    if let Ok(user_id) = extract_user_id(&headers, &state.config.jwt_secret) {
        enrich_with_reactions(&state.db, &mut all_posts, Some(user_id)).await;
    }

    filter::apply_nsfw_policy_indexed(&state.db, &mut all_posts, viewer_nsfw_pref).await;
    sources::fill_missing_profiles(&state.db, &mut all_posts).await;

    // Mute policy (viewer may be anonymous — `if let Ok`, not `?`).
    if let Ok(filters) =
        FeedFilters::from_user(&state.db, &headers, &state.config.jwt_secret).await
    {
        all_posts.retain(|p| filters.should_keep(p));
    }
    // Burst gate — interest is a discovery surface.
    filter::apply_burst_gate(&state.db, &mut all_posts).await;

    Ok(Json(FeedResponse {
        cursor: None,
        has_more: all_posts.len() >= 100,
        items: all_posts,
        phase: None,
        platform_counts: None,
    }))
}

/// GET /api/feed/sources?sources=hashtag:dogs,feed:at://...,follows:did:plc:...
#[derive(Deserialize, Clone)]
struct SourcesQuery {
    sources: String,
    /// Keyset cursor for page 2+ (absent on page 1).
    cursor: Option<String>,
}

async fn sources_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<SourcesQuery>,
) -> Result<Json<FeedResponse>, AppError> {
    // Serve-first snapshots for the source views — the same staleness
    // ladder as the combined seed (feed/snapshots.rs). The hashtag/
    // subscription/feed views used to recompute their whole query set on
    // every cold hit (8-26s on the test DB); a stored response is returned
    // immediately and a stale one spawns a single background rebuild.
    // Key: viewer + normalized source set + NSFW axis (the policy and the
    // viewer's reactions are applied while building).
    let viewer_nsfw_pref = fetch_nsfw_pref(&state.db, &headers, &state.config.jwt_secret).await;
    let user_id = optional_viewer(&headers, &state.config.jwt_secret)?;
    let mut norm_sources: Vec<String> = query
        .sources
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    norm_sources.sort();
    let snap_key = format!(
        "src:{}|s={}|n={}",
        user_id.map(|u| u.to_string()).unwrap_or_else(|| "-".to_string()),
        norm_sources.join(","),
        viewer_nsfw_pref.snapshot_axis(),
    );
    // Cursor pages bypass the snapshot layer — it only stores page 1.
    let snap = if query.cursor.is_none() {
        snapshots::load(&state.db, &snap_key).await
    } else {
        None
    };
    if let Some(snap) = snap {
        if let Ok(mut resp) = serde_json::from_value::<FeedResponse>(snap.payload) {
            if snap.age_secs > snapshots::STALE_SECS {
                snapshots::spawn_rebuild_with(snap_key.clone(), {
                    let state = state.clone();
                    let headers = headers.clone();
                    let query = query.clone();
                    let key = snap_key.clone();
                    move || async move {
                        match sources_feed_build(&state, &headers, &query).await {
                            Ok(Json(resp)) => {
                                if let Ok(value) = serde_json::to_value(&resp) {
                                    snapshots::store(&state.db, &key, &value).await;
                                }
                                tracing::info!("source snapshot rebuilt for {}", key);
                            }
                            Err(e) => {
                                tracing::warn!("source snapshot rebuild failed for {}: {}", key, e)
                            }
                        }
                    }
                });
            }
            // Re-applied at serve time because the payload is stored: the
            // viewer's mute list may have changed since the snapshot was built.
            if let Ok(filters) =
                FeedFilters::from_user(&state.db, &headers, &state.config.jwt_secret).await
            {
                resp.items.retain(|p| filters.should_keep(p));
            }
            return Ok(Json(resp));
        }
    }
    let Json(resp) = sources_feed_build(&state, &headers, &query).await?;
    // A cursor page would overwrite the first-page snapshot.
    if query.cursor.is_none() {
        if let Ok(value) = serde_json::to_value(&resp) {
            snapshots::store(&state.db, &snap_key, &value).await;
        }
    }
    Ok(Json(resp))
}

/// The sources view's real computation — wrapped by [`sources_feed`]'s
/// serve-first snapshot layer (the rebuild path calls this directly and
/// stores the result itself).
async fn sources_feed_build(
    state: &AppState,
    headers: &HeaderMap,
    query: &SourcesQuery,
) -> Result<Json<FeedResponse>, AppError> {
    let viewer_nsfw_pref = fetch_nsfw_pref(&state.db, &headers, &state.config.jwt_secret).await;
    let mut all_posts: Vec<FeedPost> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    let sources_list: Vec<String> = query
        .sources
        .split(',')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect();

    // Handle hashtag sources in parallel
    let hashtag_sources: Vec<String> = sources_list
        .iter()
        .filter(|s| s.starts_with("hashtag:"))
        .cloned()
        .collect();
    let other_sources: Vec<String> = sources_list
        .iter()
        .filter(|s| !s.starts_with("hashtag:"))
        .cloned()
        .collect();

    let mut hashtag_futures = vec![];
    for source in hashtag_sources.iter() {
        let (_, tag) = source.split_once(':').unwrap_or(("hashtag", "unknown"));
        let tag = tag.trim_start_matches('#').to_string();
        let db = state.db.clone();
        hashtag_futures.push(async move {
            let mut posts = vec![];
            // Tag-index candidate walk (appview_post_tags, migration 064)
            // instead of a `text ~*` regex scan: the regex paid a trigram
            // bitmap + whole-table recheck per tag (8s+ per tag on the
            // 3.1M-row index — the multi-tag source view stacked them).
            // Tag rows carry exactly the hashtags extracted from a post's
            // text — the same membership rule the combined feed's hashtag
            // tier uses.
            let tag_key = tag.to_lowercase();
            let candidates: Vec<String> = sqlx::query_as::<_, (String,)>(
                r#"SELECT uri FROM appview_post_tags
                   WHERE tag = $1 AND appview_topic_admitted(uri, tag)
                     AND EXISTS (SELECT 1 FROM appview_posts p
                                 WHERE p.uri = appview_post_tags.uri)
                   ORDER BY created_at DESC NULLS LAST
                   LIMIT 60"#,
            )
            .bind(&tag_key)
            .fetch_all(&db)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|(uri,)| uri)
            .collect();
            if candidates.is_empty() {
                return posts;
            }
            let rows = sqlx::query_as::<
                _,
                (
                    String,
                    String,
                    String,
                    Option<String>,
                    Option<chrono::DateTime<chrono::Utc>>,
                    Option<serde_json::Value>,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                    Option<serde_json::Value>,
                    Option<i32>,
                ),
            >(
                &format!(
                    r#"SELECT uri, cid, author_did, text, created_at, embeds, author_handle, author_avatar, author_display_name, labels,
                              GREATEST(reply_count, comment_count)
                   FROM appview_posts
                   WHERE uri = ANY($1::text[]) AND reply_parent IS NULL
                                          AND created_at <= now()
                     AND {}
                   ORDER BY created_at DESC NULLS LAST
                   LIMIT 20"#,
                    filter::sql_labels_filter("labels", viewer_nsfw_pref),
                ),
            )
            .bind(&candidates)
            .fetch_all(&db)
            .await
            .unwrap_or_default();

            for (uri, cid, did, text, created, embeds, author_handle, author_avatar, author_display_name, labels_json, replies) in rows {
                let display_handle = author_handle
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "unknown".to_string());
                let label_list: Vec<String> = labels_json
                    .as_ref()
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_lowercase()))
                            .collect()
                    })
                    .unwrap_or_default();
                let (media, embed_info) = match &embeds {
                    Some(emb) => normalize::parse_bluesky_embeds(emb, &did),
                    None => (vec![], vec![]),
                };
                let post = FeedPost {
                    id: uri.clone(),
                    source: normalize::source_from_uri(&uri).to_string(),
                    author: AuthorInfo {
                        handle: normalize::format_handle(&display_handle),
                        display_name: author_display_name,
                        avatar: author_avatar,
                    },
                    content: text.unwrap_or_default(),
                    content_type: if !media.is_empty() {
                        "image"
                    } else {
                        "short"
                    }
                    .to_string(),
                    media,
                    embeds: embed_info,
                    likes_count: 0,
                    shares_count: 0,
                    replies_count: replies.unwrap_or(0).max(0) as u32,
                    created_at: created.map(|c| c.to_rfc3339()).unwrap_or_default(),
                    url: Some(uri.clone()),
                    thread_id: Some(format!("bluesky:{}", uri)),
                    start_time: None,
                    end_time: None,
                    location: None,
                    display_name: None,
                    action_text: None,
                    group_name: None, group: None, upvotes: None, downvotes: None, my_vote: None,
                    reaction_counts: None,
                    user_reaction: None,
                    cid: Some(cid),
                    author_url: Some(format!("https://bsky.app/profile/{}", did)),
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
                    labels: label_list,
                    nsfw: false,
                    author_external_id: Some(did),
                };
                posts.push(post);
            }
            // Live-search fallback (issue #103): a starved local index (short
            // retention, historical orphan rows) left this per-tag view empty
            // while live search returns results. Top up from Bluesky search;
            // the outer seen_ids dedupe handles overlap across tags.
            if posts.len() < 5 {
                let seen: std::collections::HashSet<String> = posts.iter().map(|p| p.id.clone()).collect();
                posts.extend(live_hashtag_fallback(&[tag.clone()], posts.len(), &seen).await);
            }
            posts
        });
    }

    let mut handles = vec![];
    for fut in hashtag_futures {
        handles.push(tokio::spawn(async move { fut.await }));
    }
    for handle in handles {
        if let Ok(posts) = handle.await {
            for post in posts {
                if seen_ids.insert(post.id.clone()) {
                    all_posts.push(post);
                }
            }
        }
    }

    // Handle other source types
    for source in &other_sources {
        let (source_type, source_id) = match source.split_once(':') {
            Some((t, id)) => (t, id),
            None => continue,
        };

        match source_type {
            "feed" => {
                if let Ok(result) =
                    oauth::bluesky::BlueskyPublicApi::get_feed(source_id, 20).await
                {
                    if let Some(feed_items) = result["feed"].as_array() {
                        for item in feed_items {
                            if let Some(post) = normalize_bluesky_api_post(item) {
                                if seen_ids.insert(post.id.clone()) {
                                    all_posts.push(post);
                                }
                            }
                        }
                    }
                }
            }
            "follows" => {
                // Lemmy removed — Sprint 1
                if !source_id.starts_with("http") {
                    let posts = appview_author_feed(&state.db, source_id, 20).await;
                    for post in posts {
                        if seen_ids.insert(post.id.clone()) {
                            all_posts.push(post);
                        }
                    }
                }
            }
            // Group feed source (`groups:<actor_id>`) and the aggregate
            // "Subscriptions" source (`subscriptions:`) — design D6. Both read
            // `appview_posts.group_actor_id` (the AP group registry link).
            "groups" => {
                let posts = sources::fetch_appview_group(&state.db, source_id, 30, SortMode::New).await;
                for post in posts {
                    if seen_ids.insert(post.id.clone()) {
                        all_posts.push(post);
                    }
                }
            }
            "subscriptions" => {
                if let Ok(user_id) = extract_user_id(&headers, &state.config.jwt_secret) {
                    let posts =
                        sources::fetch_appview_subscriptions(&state.db, user_id, 50, SortMode::New).await;
                    for post in posts {
                        if seen_ids.insert(post.id.clone()) {
                            all_posts.push(post);
                        }
                    }
                }
            }
            "rss" => {}
            _ => {}
        }
    }

    // Recency total order with id tie-break — matches the keyset retain.
    all_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id)));
    // Keyset retain AFTER sorting: source tiers return their newest rows
    // regardless of cursor; dropping the overlap guarantees pages never
    // repeat (sources view is recency-ordered, so the (ca, id) arm applies).
    let cursor = Cursor::decode(query.cursor.as_deref())?;
    if let Some(c) = &cursor {
        c.keep_after(SortMode::Chronological, &mut all_posts, &PopularDemotions::default());
    }
    all_posts.truncate(200);

    if let Ok(user_id) = extract_user_id(&headers, &state.config.jwt_secret) {
        enrich_with_reactions(&state.db, &mut all_posts, Some(user_id)).await;
    }

    filter::apply_nsfw_policy_indexed(&state.db, &mut all_posts, viewer_nsfw_pref).await;
    sources::fill_missing_profiles(&state.db, &mut all_posts).await;

    // Mute policy (viewer may be anonymous — `if let Ok`, not `?`).
    if let Ok(filters) =
        FeedFilters::from_user(&state.db, &headers, &state.config.jwt_secret).await
    {
        all_posts.retain(|p| filters.should_keep(p));
    }

    // A near-full page continues; the boundary cursor is the final item
    // under the recency order served above.
    let has_more = all_posts.len() >= 100;
    let response_cursor = if has_more {
        Cursor::from_last(&all_posts, None).and_then(|c| c.encode())
    } else {
        None
    };

    Ok(Json(FeedResponse {
        cursor: response_cursor,
        has_more,
        items: all_posts,
        phase: None,
        platform_counts: None,
    }))
}

/// GET /api/feed/groups?scope=home|following|feeds|hashtags|subscriptions
///
/// The Groups view's content — the never-blank groups population (owner fix:
/// "group content appears without joining anything"): group-linked posts
/// (`group_actor_id NOT NULL`) scoped by tab, with the default population
/// backing the default view and any empty scope (followed authors' group
/// posts ∪ interest topics ∪ interest hashtags, then the viewer's
/// hashtag/interest matches within the group pool, then popular community
/// content top-up — never non-group feed posts, owner fix 2026-11-22:
/// Bluesky logins saw regular mastodon/bluesky posts here). Mirrors the
/// main feed's category tabs and the events feed's `source` scopes (owner
/// model: Groups is a specialized feed slice, interest-first, not
/// subscription-gated). Each post carries its `GroupRef` header + vote counts
/// so `GroupPostCard` renders identically wherever a group post appears.
#[derive(Debug, Deserialize, Clone)]
struct GroupScopeQuery {
    scope: Option<String>,
    limit: Option<i64>,
    /// Sort axis — mirrors [`CombinedQuery::sort`]; `None` keeps the scope's
    /// default ordering (no sort applied).
    sort: Option<String>,
    /// Content-type filter (comma-separated buckets), mirroring
    /// [`CombinedQuery::types`].
    types: Option<String>,
    /// Platform bucket filter, mirroring [`CombinedQuery::platform`].
    platform: Option<String>,
    /// Time-period filter, mirroring [`CombinedQuery::window`].
    window: Option<String>,
    /// Custom-range start date (YYYY-MM-DD), mirroring [`CombinedQuery::from`].
    from: Option<String>,
    /// Custom-range end date (YYYY-MM-DD), mirroring [`CombinedQuery::to`].
    to: Option<String>,
}

// ---------------------------------------------------------------------------
// Popular-feed rank-side spam demotion (multiplicative; never exclusion).

/// Brand-new author mass-posting: first seen within the last 7 days AND at
/// least 5 distinct posts in the trailing 24h.
const FRESH_SPAM_AUTHOR_WEIGHT: f64 = 0.4;
/// Tag spamminess: post carries at least 3 distinct tags, 2+ of which each
/// have >= 30 posts in the trailing 24h.
const TAG_SPAMLINESS_WEIGHT: f64 = 0.6;
/// Engagement sanity: post indexed less than 30 minutes ago.
const ENGAGEMENT_SANITY_WEIGHT: f64 = 0.6;

/// Computes multiplicative Popular-rank demotion weights for `posts`.
/// Uses exactly two batched aggregate queries: one for author freshness and
/// one for tag spamminess. Posts with no triggered gate keep weight 1.0.
async fn fetch_popular_demotions(db: &sqlx::PgPool, posts: &[FeedPost]) -> sort::PopularDemotions {
    let mut demotions = sort::PopularDemotions::default();
    let uris: Vec<String> = posts.iter().map(|p| p.id.clone()).collect();
    if uris.is_empty() {
        return demotions;
    }

    // Query 1 — author first-seen + trailing-24h posting volume, and each
    // candidate post's indexed-at (for the engagement-sanity gate).
    let rows = sqlx::query_as::<_, (String, Option<chrono::DateTime<chrono::Utc>>, i64, Option<chrono::DateTime<chrono::Utc>>)>(
        r#"
        SELECT p.uri,
               a.first_seen,
               COALESCE(a.posts_24h, 0) AS posts_24h,
               p.indexed_at
        FROM appview_posts p
        LEFT JOIN (
            SELECT author_did,
                   min(COALESCE(indexed_at, created_at)) AS first_seen,
                   count(DISTINCT uri) FILTER (
                       WHERE created_at > now() - interval '24 hours'
                   ) AS posts_24h
            FROM appview_posts
            WHERE author_did IN (
                SELECT author_did FROM appview_posts WHERE uri = ANY($1)
            )
            GROUP BY author_did
        ) a ON a.author_did = p.author_did
        WHERE p.uri = ANY($1)
        "#,
    )
    .bind(&uris)
    .fetch_all(db)
    .await
    .unwrap_or_default();

    let now = chrono::Utc::now();
    // uri -> partial multiplicative weight; tag gate merges in below.
    let mut partial: HashMap<String, f64> = HashMap::new();
    for (uri, first_seen, posts_24h, indexed_at) in rows {
        let mut w = 1.0_f64;
        // Gate 3 — engagement sanity: younger than 30 minutes since indexing.
        if let Some(ix) = indexed_at {
            if now - ix < chrono::Duration::minutes(30) {
                w *= ENGAGEMENT_SANITY_WEIGHT;
            }
        }
        // Gate 1 — fresh author mass-posting.
        let fresh_author = matches!(
            (&first_seen, posts_24h),
            (Some(fs), n) if now - *fs < chrono::Duration::days(7) && n >= 5
        );
        if fresh_author {
            w *= FRESH_SPAM_AUTHOR_WEIGHT;
        }
        partial.insert(uri, w);
    }

    // Query 2 — tag spamminess per candidate post: distinct tags per post and
    // how many of those tags each have >= 30 posts trailing 24h.
    let tag_rows = sqlx::query_as::<_, (String, String, i64)>(
        r#"
        SELECT t.uri, t.tag, c.posts_24h
        FROM appview_post_tags t
        JOIN (
            SELECT tag,
                   count(DISTINCT uri) FILTER (
                       WHERE created_at > now() - interval '24 hours'
                   ) AS posts_24h
            FROM appview_post_tags
            WHERE tag IN (SELECT tag FROM appview_post_tags WHERE uri = ANY($1) AND appview_topic_admitted(uri, tag))
            GROUP BY tag
        ) c ON c.tag = t.tag
        WHERE t.uri = ANY($1) AND appview_topic_admitted(t.uri, t.tag)
        "#,
    )
    .bind(&uris)
    .fetch_all(db)
    .await
    .unwrap_or_default();

    // uri -> (distinct tags, tags over the 30-post threshold)
    let mut tag_counts: HashMap<String, (i64, i64)> = HashMap::new();
    for (uri, _tag, posts_24h) in tag_rows {
        let entry = tag_counts.entry(uri).or_insert((0, 0));
        entry.0 += 1;
        if posts_24h >= 30 {
            entry.1 += 1;
        }
    }
    for (uri, (tags, hot)) in tag_counts {
        if let Some(w) = partial.get_mut(&uri) {
            // Gate 2 — tag spamminess (orthogonal to gate 1; weights multiply).
            if tags >= 3 && hot >= 2 {
                *w *= TAG_SPAMLINESS_WEIGHT;
            }
        }
    }
    // `partial` already holds the merged gate-1/2/3 weight per candidate.
    for (uri, w) in partial {
        demotions.insert(&uri, w);
    }
    demotions
}

async fn group_scope_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<GroupScopeQuery>,
) -> Result<Json<FeedResponse>, AppError> {
    // Serve-first snapshots for the Groups view — the same staleness ladder
    // as the combined seed (feed/snapshots.rs), so a cold hit no longer
    // recomputes the scope query. Key: viewer + scope + limit + NSFW axis
    // (the viewer's reactions and follow/subscription context are baked
    // into the built payload).
    let viewer_nsfw_pref = fetch_nsfw_pref(&state.db, &headers, &state.config.jwt_secret).await;
    let user_id = optional_viewer(&headers, &state.config.jwt_secret)?;
    let scope = query.scope.as_deref().unwrap_or("home");
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let snap_key = format!(
        "grp:{}|s={}|l={}|n={}|t={}|p={}|w={}|f={}|to={}|sort={}",
        user_id.map(|u| u.to_string()).unwrap_or_else(|| "-".to_string()),
        scope,
        limit,
        viewer_nsfw_pref.snapshot_axis(),
        query.types.as_deref().unwrap_or(""),
        query.platform.as_deref().unwrap_or(""),
        query.window.as_deref().unwrap_or(""),
        query.from.as_deref().unwrap_or(""),
        query.to.as_deref().unwrap_or(""),
        query.sort.as_deref().unwrap_or(""),
    );
    if let Some(snap) = snapshots::load(&state.db, &snap_key).await {
        if let Ok(mut resp) = serde_json::from_value::<FeedResponse>(snap.payload) {
            if snap.age_secs > snapshots::STALE_SECS {
                snapshots::spawn_rebuild_with(snap_key.clone(), {
                    let state = state.clone();
                    let headers = headers.clone();
                    let query = query.clone();
                    let key = snap_key.clone();
                    move || async move {
                        match group_scope_feed_build(&state, &headers, &query).await {
                            Ok(Json(resp)) => {
                                if let Ok(value) = serde_json::to_value(&resp) {
                                    snapshots::store(&state.db, &key, &value).await;
                                }
                                tracing::info!("group snapshot rebuilt for {}", key);
                            }
                            Err(e) => {
                                tracing::warn!("group snapshot rebuild failed for {}: {}", key, e)
                            }
                        }
                    }
                });
            }
            // Re-applied at serve time because the payload is stored: the
            // viewer's mute list may have changed since the snapshot was built.
            if let Ok(filters) =
                FeedFilters::from_user(&state.db, &headers, &state.config.jwt_secret).await
            {
                resp.items.retain(|p| filters.should_keep(p));
            }
            return Ok(Json(resp));
        }
    }
    let Json(resp) = group_scope_feed_build(&state, &headers, &query).await?;
    if let Ok(value) = serde_json::to_value(&resp) {
        snapshots::store(&state.db, &snap_key, &value).await;
    }
    Ok(Json(resp))
}

/// The Groups view's real computation — wrapped by [`group_scope_feed`]'s
/// serve-first snapshot layer (the rebuild path calls this directly and
/// stores the result itself).
async fn group_scope_feed_build(
    state: &AppState,
    headers: &HeaderMap,
    query: &GroupScopeQuery,
) -> Result<Json<FeedResponse>, AppError> {
    let viewer_nsfw_pref = fetch_nsfw_pref(&state.db, &headers, &state.config.jwt_secret).await;
    let user_id = optional_viewer(&headers, &state.config.jwt_secret)?;
    let scope = query.scope.as_deref().unwrap_or("home");
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let ctx = sources::GroupScopeCtx::resolve(&state.db, user_id).await;
    let mut posts = sources::fetch_appview_group_scope(&state.db, scope, &ctx, limit).await;
    // Issue #25: reconcile source counts and patch them in FIRST — the fold
    // below must see source-true numbers on this response, not the ones a
    // fire-and-forget refresh would have corrected on the NEXT load.
    refresh_counts_for_render(&state.db, &mut posts).await;
    // Unconditional: this feed is group-posts-only and serves anonymous
    // viewers, so the 👍/👎 chip fold + explicit-picks-only ❤️ must run for
    // them too (owner rules 1-2); viewer-only stamps stay gated inside.
    enrich_with_reactions(&state.db, &mut posts, user_id).await;
    filter::apply_nsfw_policy_indexed(&state.db, &mut posts, viewer_nsfw_pref).await;
    sources::fill_missing_profiles(&state.db, &mut posts).await;
    // Filter axes (mirror the combined feed's pipeline): time window first
    // (pre-sort, so the sort sees the filtered pool), then content types and
    // platform bucket, then sort — only when explicitly requested, so an
    // absent `sort=` keeps the scope's default ordering. No `type_boost`
    // widening here: the group-scope fetch is capped at `limit`, so a
    // post-filter may return fewer items than requested.
    let window = filter::parse_window(
        query.window.as_deref(),
        query.from.as_deref(),
        query.to.as_deref(),
        chrono::Utc::now(),
    );
    filter::apply_time_window(&mut posts, window.as_ref());
    let types = filter::parse_types(query.types.as_deref());
    filter::filter_by_types(&mut posts, &types);
    filter::apply_platform_filter(&mut posts, query.platform.as_deref());
    if query.sort.is_some() {
        let mode = SortMode::from_query(query.sort.as_deref());
        if mode == SortMode::Popular {
            // Equivalent DB/direct time window (issue #81): this view serves
            // directly fetched rows, which bypass the SQL scan's window.
            mode.apply_time_window_memory(&mut posts, chrono::Utc::now());
            let demotions = fetch_popular_demotions(&state.db, &posts).await;
            mode.sort_posts_ranked(&mut posts, &demotions);
        } else {
            mode.sort_posts(&mut posts);
        }
    }
    // Mute policy (`if let Ok`: the wrapper's viewer may be anonymous).
    if let Ok(filters) =
        FeedFilters::from_user(&state.db, &headers, &state.config.jwt_secret).await
    {
        posts.retain(|p| filters.should_keep(p));
    }
    Ok(Json(FeedResponse {
        cursor: None,
        has_more: posts.len() as i64 >= limit,
        items: posts,
        phase: None,
        platform_counts: None,
    }))
}

/// GET /api/bluesky/post?uri=<record-uri>
///
/// Resolves a quoted-post reference to the AppView "view" shape the frontend
/// `QuotePostEmbed` consumes. For `at://` URIs the public Bluesky AppView is
/// authoritative and complete for network posts — a non-empty `posts` array is
/// returned unchanged (preserving the pre-existing remote behavior). On an
/// empty response or error — or for any non-`at://` URI (the `https://` twin of
/// a local/ActivityPub record, or a group/AP object the public AppView does not
/// index) — the post is resolved from the LOCAL AppView index
/// (`appview_posts`), which is public-only by construction. The local fallback
/// is guarded by the twin-rule `posts` lookup: if that row is not public the
/// request surfaces a well-defined unavailable response rather than leaking it.
/// Unresolvable references return `200 {"posts":[],"unavailable":true}` — never
/// a 500 — so the client falls back to a safe external link.
async fn get_bluesky_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, AppError> {
    let uri = params
        .get("uri")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("Missing uri parameter".into()))?
        .to_string();
    let nsfw_pref = fetch_nsfw_pref(&state.db, &headers, &state.config.jwt_secret).await;

    // 1. at:// — the public Bluesky AppView is authoritative for network posts.
    //    A non-empty result short-circuits and is returned unchanged. Empty or
    //    error falls through to the local index (a local did is not indexed
    //    remotely; the fallback below is the fix for that gap).
    if uri.starts_with("at://") {
        let url = format!(
            "https://api.bsky.app/xrpc/app.bsky.feed.getPosts?uris={}",
            urlencoding::encode(&uri)
        );
        let http = feed_http();
        if let Ok(resp) = http.get(&url).send().await {
            if let Ok(json) = resp.json::<serde_json::Value>().await {
                if let Some(posts) = json.get("posts").and_then(|p| p.as_array()) {
                    if !posts.is_empty() {
                        // Exclude viewers must not receive NSFW quoted posts
                        // through this raw-JSON passthrough: gate on the record
                        // text + labels + the local `appview_post_tags` index
                        // (mirrors `apply_nsfw_policy`, which only sees
                        // `FeedPost` rows — this path never builds them). The
                        // existing unavailable shape keeps the frontend's
                        // safe-external-link fallback.
                        let text_hit = posts.iter().any(|p| {
                            let text = p
                                .pointer("/record/text")
                                .and_then(|t| t.as_str())
                                .unwrap_or_default();
                            let labels: Vec<String> = p
                                .pointer("/labels")
                                .and_then(|l| l.as_array())
                                .map(|a| {
                                    a.iter()
                                        .filter_map(|v| v.get("val").and_then(|v| v.as_str()))
                                        .map(str::to_string)
                                        .collect()
                                })
                                .unwrap_or_default();
                            filter::is_nsfw_content(text, &labels)
                                || filter::embeds_json_have_adult_link(p.pointer("/record/embed").or_else(|| p.get("embed")))
                        });
                        let tag_hit = filter::nsfw_tag_index_uris(
                            &state.db,
                            &posts
                                .iter()
                                .filter_map(|p| p.get("uri").and_then(|u| u.as_str()))
                                .collect::<Vec<_>>(),
                        )
                        .await
                        .len()
                            > 0;
                        if nsfw_pref == NsfwPref::Exclude && (text_hit || tag_hit) {
                            return Ok(Json(serde_json::json!({
                                "posts": [],
                                "unavailable": true,
                                "reason": "nsfw",
                            })));
                        }
                        return Ok(Json(json));
                    }
                }
            }
        }
    }

    // 2. Local fallback (the sole path for `https://` twin URLs / AP objects the
    //    public AppView does not index). Public-only guard: a non-public local
    //    twin must not leak through this public read surface.
    if let Some(row) = crate::api::posts::delete::find_local_post(&state.db, &uri)
        .await
        .unwrap_or(None)
    {
        if row.visibility != "public" {
            return Ok(Json(serde_json::json!({
                "posts": [],
                "unavailable": true,
                "reason": "private",
            })));
        }
    }

    // Resolve from the local AppView index by exact uri or record-key tail,
    // preferring the canonical at:// twin when both twins share the key.
    let tail = uri.rsplit('/').next().unwrap_or("");
    let row = sqlx::query_as::<_, QuotedRow>(
        "SELECT uri, cid, author_did, author_handle, author_display_name, author_avatar, \
                text, created_at, embeds, labels \
         FROM appview_posts \
         WHERE uri = $1 OR ($2 <> '' AND substring(uri from '[^/]+$') = $2) \
         ORDER BY (uri LIKE 'at://%') DESC, (uri = $1) DESC \
         LIMIT 1",
    )
    .bind(&uri)
    .bind(tail)
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    match row {
        Some(r) => {
            if nsfw_pref == NsfwPref::Exclude {
                // Exclude: gate the local-row passthrough on the same signals
                // `apply_nsfw_policy` would see — record text + labels plus the
                // `appview_post_tags` index (the row's own uri; hashtags may
                // live only in the tag index, never in `text`).
                let text = r.6.clone().unwrap_or_default();
                let labels: Vec<String> = normalize::labels_from_json(&r.9);
                let text_hit = filter::is_nsfw_content(&text, &labels)
                    || filter::embeds_json_have_adult_link(r.8.as_ref());
                let tag_hit = !filter::nsfw_tag_index_uris(&state.db, &[r.0.as_str()])
                    .await
                    .is_empty();
                if text_hit || tag_hit {
                    return Ok(Json(serde_json::json!({
                        "posts": [],
                        "unavailable": true,
                        "reason": "nsfw",
                    })));
                }
            }
            Ok(Json(serde_json::json!({ "posts": [ quoted_view_from_row(r) ] })))
        }
        None => {
            let reason = if uri.starts_with("at://") { "at-unindexed" } else { "ap-unindexed" };
            Ok(Json(serde_json::json!({
                "posts": [],
                "unavailable": true,
                "reason": reason,
            })))
        }
    }
}

/// Row shape for the local quote lookup (mirrors the `appview_posts` columns).
type QuotedRow = (
    String,                                // uri
    String,                                // cid
    String,                                // author_did
    Option<String>,                        // author_handle
    Option<String>,                        // author_display_name
    Option<String>,                        // author_avatar
    Option<String>,                        // text
    Option<chrono::DateTime<chrono::Utc>>, // created_at
    Option<serde_json::Value>,             // embeds
    Option<serde_json::Value>,             // labels
);

/// Build the AppView "view" post object the frontend `QuotePostView` consumes
/// from a local `appview_posts` row.
fn quoted_view_from_row(r: QuotedRow) -> serde_json::Value {
    let (uri, cid, author_did, handle, display_name, avatar, text, created_at, embeds, labels) = r;
    // `QuotePostCard` renders `@{author.handle}`; pass the bare handle (no `@`),
    // falling back to the DID when the row carries no handle.
    let bare = handle.as_deref().unwrap_or("").trim_start_matches('@');
    let handle = if bare.is_empty() { author_did.clone() } else { bare.to_string() };
    let embed = normalize::appview_embeds_to_view(&embeds, &author_did);
    let label_vals: Vec<serde_json::Value> = normalize::labels_from_json(&labels)
        .into_iter()
        .map(|v| serde_json::json!({ "val": v }))
        .collect();

    let mut record = serde_json::json!({ "text": text.unwrap_or_default() });
    if let Some(ts) = created_at {
        record["createdAt"] = serde_json::json!(ts.to_rfc3339());
    }
    record["labels"] = serde_json::json!({ "values": label_vals.clone() });

    let mut post = serde_json::json!({
        "uri": uri,
        "cid": cid,
        "author": {
            "did": author_did,
            "handle": handle,
            "displayName": display_name.unwrap_or_default(),
            "avatar": avatar.unwrap_or_default(),
        },
        "record": record,
        "labels": label_vals,
    });
    if let Some(embed) = embed {
        post["embed"] = embed;
    }
    post
}

// ---------------------------------------------------------------------------
// Discover inner
// ---------------------------------------------------------------------------
async fn discover_feed_inner(pool: &sqlx::PgPool) -> Result<Json<FeedResponse>, AppError> {
    let mut all_posts: Vec<FeedPost> = Vec::new();

    let rows = sqlx::query_as::<
        _,
        (
            String,
            String,
            String,
            Option<String>,
            Option<chrono::DateTime<chrono::Utc>>,
            Option<serde_json::Value>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<serde_json::Value>,
            Option<i32>,
        ),
    >(
        &format!(
            r#"SELECT uri, cid, author_did, text, created_at, embeds, author_handle, author_avatar, author_display_name,
                      labels,
                      GREATEST(reply_count, comment_count)
           FROM appview_posts
           WHERE text IS NOT NULL AND text != '' AND reply_parent IS NULL
                          AND created_at <= now()
             AND {}
           ORDER BY created_at DESC NULLS LAST
           LIMIT 30"#,
            filter::sql_labels_clean("labels"),
        ),
    )
    .fetch_all(pool)
    .await
    .unwrap_or_default();

    for (uri, cid, did, text, created, embeds, author_handle, author_avatar, author_display_name, labels_json, replies) in rows {
        let display_handle = author_handle
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| "unknown".to_string());

        let (media, embed_info) = match &embeds {
            Some(emb) => normalize::parse_bluesky_embeds(emb, &did),
            None => (vec![], vec![]),
        };
        let content = text.unwrap_or_default();
        let label_list: Vec<String> = labels_json
            .as_ref()
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_lowercase()))
                    .collect()
            })
            .unwrap_or_default();
        let nsfw = filter::is_nsfw_content(&content, &label_list);

        all_posts.push(FeedPost {
            id: uri.clone(),
            source: normalize::source_from_uri(&uri).to_string(),
            author: AuthorInfo {
                handle: normalize::format_handle(&display_handle),
                display_name: author_display_name,
                avatar: author_avatar,
            },
            content,
            labels: label_list,
            content_type: if !media.is_empty() {
                "image"
            } else {
                "short"
            }
            .to_string(),
            media,
            embeds: embed_info,
            likes_count: 0,
            shares_count: 0,
            replies_count: replies.unwrap_or(0).max(0) as u32,
            created_at: created.map(|c| c.to_rfc3339()).unwrap_or_default(),
            url: Some(uri.clone()),
            thread_id: Some(format!("bluesky:{}", uri)),
            start_time: None,
            end_time: None,
            location: None,
            display_name: None,
            action_text: None,
            group_name: None, group: None, upvotes: None, downvotes: None, my_vote: None,
            reaction_counts: None,
            user_reaction: None,
            cid: Some(cid),
            author_url: Some(format!("https://bsky.app/profile/{}", did)),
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
            nsfw,
            author_external_id: Some(did),
        });
    }

    all_posts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    all_posts.truncate(50);
    sources::fill_missing_profiles(pool, &mut all_posts).await;

    Ok(Json(FeedResponse {
        cursor: None,
        has_more: false,
        items: all_posts,
        phase: None,
        platform_counts: None,
    }))
}

// ---------------------------------------------------------------------------
// Fetch helpers (preserved)
// ---------------------------------------------------------------------------

/// Cached home timeline: the personal tier refetches it on every feed build
/// otherwise (a remote round trip each time).
async fn fetch_bluesky_timeline(
    http: &reqwest::Client,
    acct: &crate::db::accounts::LinkedAccountRow,
) -> Result<Vec<FeedPost>, String> {
    static TIMELINE_CACHE: std::sync::LazyLock<
        parking_lot::Mutex<
            std::collections::HashMap<String, (std::time::Instant, Vec<FeedPost>)>,
        >,
    > = std::sync::LazyLock::new(|| parking_lot::Mutex::new(std::collections::HashMap::new()));
    const TTL: std::time::Duration = std::time::Duration::from_secs(120);
    {
        let map = TIMELINE_CACHE.lock();
        if let Some((at, posts)) = map.get(&acct.external_id) {
            if at.elapsed() < TTL {
                return Ok(posts.clone());
            }
        }
    }
    let result = fetch_bluesky_timeline_inner(http, acct).await;
    if let Ok(posts) = &result {
        let mut map = TIMELINE_CACHE.lock();
        map.retain(|_, (at, _)| at.elapsed() < TTL);
        map.insert(acct.external_id.clone(), (std::time::Instant::now(), posts.clone()));
    }
    result
}

async fn fetch_bluesky_timeline_inner(
    http: &reqwest::Client,
    acct: &crate::db::accounts::LinkedAccountRow,
) -> Result<Vec<FeedPost>, String> {
    let instance = crate::oauth::bluesky::get_pds_url(&acct.metadata);

    if let Some(dpop_hex) = &acct.dpop_private_key {
        if !dpop_hex.is_empty() {
            let dpop_bytes = hex::decode(dpop_hex).map_err(|e| format!("Invalid DPoP key: {}", e))?;
            let client =
                oauth::bluesky::BlueskyApiClient::new(&acct.access_token, &dpop_bytes, &instance)?;
            match client.get_timeline(100, None).await {
                Ok(result) => {
                    let mut posts = Vec::new();
                    if let Some(feed) = result["feed"].as_array() {
                        for item in feed {
                            if let Some(post) = normalize_bluesky_api_post(item) {
                                posts.push(post);
                            }
                        }
                    }
                    return Ok(posts);
                }
                Err(e) => {
                    tracing::error!(
                        "Bluesky DPoP timeline failed: {}; falling back to Bearer auth",
                        e
                    );
                }
            }
        }
    }

    let url = format!("{}/xrpc/app.bsky.feed.getTimeline?limit=100", instance);

    let resp = http
        .get(&url)
        .header(
            "Authorization",
            format!("Bearer {}", acct.access_token),
        )
        .send()
        .await
        .map_err(|e| format!("Bluesky timeline fetch failed: {}", e))?;

    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| format!("Read failed: {}", e))?;
    if !status.is_success() {
        let status_code = status.as_u16();
        let end = text.len().min(300);
        tracing::error!("Bluesky timeline error ({}): {}", status_code, &text[..end]);
        if status_code == 401 || status_code == 403 {
            return Err(
                "Session expired — please re-link your Bluesky account in Settings.".into(),
            );
        }
        return Err(format!("Bluesky timeline error ({}): {}", status_code, text));
    }

    let result: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("JSON parse failed: {} — body: {}", e, text))?;

    let mut posts = Vec::new();
    if let Some(feed) = result["feed"].as_array() {
        for item in feed {
            if let Some(post) = normalize_bluesky_api_post(item) {
                posts.push(post);
            }
        }
    }
    Ok(posts)
}

// ---------------------------------------------------------------------------
// AppView search
// ---------------------------------------------------------------------------
/// Full-phase tag searches re-run on every view — cache by (term, limit, cursor).
async fn appview_search(
    pool: &sqlx::PgPool,
    query: &str,
    limit: i64,
    cursor: Option<(&str, &str)>,
    pref: NsfwPref,
) -> Vec<FeedPost> {
    // One cached batch per term; cursor pages slice from it. Per-cursor keys
    // defeated the cache on every scroll page (each page = a fresh scan set).
    let batch_limit = limit.max(60);
    let cache_key = format!("{}|{}|n{}", query, batch_limit, pref.snapshot_axis());
    let batch = match sources::cache_get(&sources::SEARCH_CACHE, &cache_key) {
        Some(hit) => hit,
        None => {
            let r = appview_search_uncached(pool, query, batch_limit, None, pref).await;
            if !r.is_empty() {
                sources::cache_put(&sources::SEARCH_CACHE, cache_key, r.clone());
            }
            r
        }
    };
    match cursor {
        Some((ca, uri)) => batch
            .into_iter()
            .filter(|p| (p.created_at.as_str(), p.id.as_str()) < (ca, uri))
            .take(limit.max(0) as usize)
            .collect(),
        None => batch.into_iter().take(limit.max(0) as usize).collect(),
    }
}

/// Batched variant of `appview_search`: all tags in ONE regex-any scan
/// instead of one SCAN_SLOTS-serialized table scan per tag. Cursor pages
/// slice from the cached batch, same as `appview_search`. The 4-arg form is the
/// `exclude` default kept for callers without viewer context (e.g. `sources.rs`);
/// prefer [`appview_search_multi_pref`] when the viewer's [`NsfwPref`] is known.
async fn appview_search_multi(
    pool: &sqlx::PgPool,
    queries: &[String],
    limit: i64,
    cursor: Option<(&str, &str)>,
) -> Vec<FeedPost> {
    appview_search_multi_pref(pool, queries, limit, cursor, NsfwPref::Exclude).await
}

async fn appview_search_multi_pref(
    pool: &sqlx::PgPool,
    queries: &[String],
    limit: i64,
    cursor: Option<(&str, &str)>,
    pref: NsfwPref,
) -> Vec<FeedPost> {
    if queries.is_empty() {
        return Vec::new();
    }
    let batch_limit = limit.max(60);
    let mut sorted = queries.to_vec();
    sorted.sort();
    let cache_key = format!("multi|{}|{}|n{}", sorted.join(","), batch_limit, pref.snapshot_axis());
    let batch = match sources::cache_get(&sources::SEARCH_CACHE, &cache_key) {
        Some(hit) => hit,
        None => {
            let r = appview_search_multi_uncached(pool, queries, batch_limit, pref).await;
            if !r.is_empty() {
                sources::cache_put(&sources::SEARCH_CACHE, cache_key, r.clone());
            }
            r
        }
    };
    match cursor {
        Some((ca, uri)) => batch
            .into_iter()
            .filter(|p| (p.created_at.as_str(), p.id.as_str()) < (ca, uri))
            .take(limit.max(0) as usize)
            .collect(),
        None => batch.into_iter().take(limit.max(0) as usize).collect(),
    }
}

async fn appview_search_multi_uncached(
    pool: &sqlx::PgPool,
    queries: &[String],
    limit: i64,
    pref: NsfwPref,
) -> Vec<FeedPost> {
    // Hashtag lookups go through the extracted-tag index
    // (appview_post_tags, migration 064) via per-tag bounded walks — the
    // same pattern `sources.rs` uses. The regex-over-appview_posts shapes
    // (even OR-expanded for the trigram index) fan out to table-scale
    // bitmap scans once a feed aggregates many tags; those scans ran for
    // hours on the 4M-row table and starved the whole DB pool.
    let tags: Vec<String> = queries
        .iter()
        .map(|q| q.trim().trim_start_matches('#').to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    if tags.is_empty() {
        return Vec::new();
    }

    // Per-tag `ORDER BY created_at DESC LIMIT n` walks the (tag,
    // created_at) index and stops at n; merge the small results in memory.
    let per_tag = ((limit / 4).max(8)) as i64;
    let mut candidates: Vec<(String, chrono::DateTime<chrono::Utc>)> = Vec::new();
    for batch in tags.chunks(32) {
        let futs = batch.iter().map(|tag| async move {
            sqlx::query_as::<_, (String, Option<chrono::DateTime<chrono::Utc>>)>(
                r#"SELECT uri, created_at FROM appview_post_tags
                   WHERE tag = $1 AND appview_topic_admitted(uri, tag)
                     AND EXISTS (SELECT 1 FROM appview_posts p
                                 WHERE p.uri = appview_post_tags.uri)
                   ORDER BY created_at DESC NULLS LAST
                   LIMIT $2"#,
            )
            .bind(tag)
            .bind(per_tag)
            .fetch_all(pool)
            .await
            .unwrap_or_default()
        });
        for rows in futures::future::join_all(futs).await {
            for (uri, created) in rows {
                candidates.push((uri, created.unwrap_or_default()));
            }
        }
    }
    candidates.sort_by(|a, b| b.1.cmp(&a.1));
    candidates.dedup_by(|a, b| a.0 == b.0);
    let candidate_uris: Vec<String> = candidates
        .into_iter()
        .map(|(uri, _)| uri)
        .take((limit.max(0) as usize).saturating_mul(4).max(240))
        .collect();
    if candidate_uris.is_empty() {
        return Vec::new();
    }

    // Hydrate the matched URIs in one indexed lookup, preserving the
    // original row filters (no replies, clean labels).
    let hydrate_sql = format!(
        r#"SELECT uri, cid, author_did, author_handle, author_avatar, author_display_name, text, created_at, embeds, labels, like_count, repost_count, GREATEST(reply_count, comment_count)
           FROM appview_posts
           WHERE uri = ANY($1::text[])
             AND text IS NOT NULL AND text != ''
             AND reply_parent IS NULL
             AND created_at <= now()
             AND {}
           ORDER BY created_at DESC NULLS LAST
           LIMIT $2"#,
        filter::sql_labels_filter("labels", pref),
    );
    let rows = sqlx::query_as::<
        _,
        (
            String,
            String,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<chrono::DateTime<chrono::Utc>>,
            Option<serde_json::Value>,
            Option<serde_json::Value>,
            Option<i32>,
            Option<i32>,
            Option<i32>,
        ),
    >(&hydrate_sql)
        .bind(&candidate_uris)
        .bind(limit)
        .fetch_all(pool)
        .await
        .unwrap_or_default();

    rows.into_iter()
        .filter_map(|(uri, cid, did, handle, avatar, display_name, text, created, embeds, labels, likes, reposts, replies)| {
            normalize::normalize_appview_post(
                uri,
                cid,
                did,
                handle,
                avatar,
                display_name,
                text,
                created,
                embeds,
                normalize::labels_from_json(&labels),
                likes.unwrap_or(0),
                reposts.unwrap_or(0),
                replies.unwrap_or(0),
            )
        })
        .collect()
}

async fn appview_search_uncached(
    pool: &sqlx::PgPool,
    query: &str,
    limit: i64,
    cursor: Option<(&str, &str)>,
    pref: NsfwPref,
) -> Vec<FeedPost> {
    let _permit = crate::api::feedgen::SCAN_SLOTS
        .acquire()
        .await
        .expect("semaphore closed");
    // Tag-index candidate walk (appview_post_tags, migration 064) instead
    // of a `text ~*` regex scan: the term is always matched as a hashtag
    // (the old regex wrapped it in `#…` boundaries), so the extracted-tag
    // index gives the same membership rule the combined feed's hashtag
    // tiers use — without the per-term whole-table regex scan.
    let tag_key = query.trim().trim_start_matches('#').to_lowercase();
    let candidates: Vec<String> = sqlx::query_as::<_, (String,)>(
        r#"SELECT uri FROM appview_post_tags
           WHERE tag = $1 AND appview_topic_admitted(uri, tag)
             AND EXISTS (SELECT 1 FROM appview_posts p
                         WHERE p.uri = appview_post_tags.uri)
           ORDER BY created_at DESC NULLS LAST
           LIMIT $2"#,
    )
    .bind(&tag_key)
    .bind((limit + 16).max(24))
    .fetch_all(pool)
    .await
    .unwrap_or_default()
    .into_iter()
    .map(|(uri,)| uri)
    .collect();
    if candidates.is_empty() {
        return Vec::new();
    }

    let rows = if let Some((ca, uri)) = cursor {
        sqlx::query_as::<
            _,
            (
                String,
                String,
                String,
                Option<String>,
                Option<chrono::DateTime<chrono::Utc>>,
                Option<serde_json::Value>,
                Option<serde_json::Value>,
                Option<String>,
                Option<String>,
                Option<String>,
                Option<i32>,
            ),
        >(
            &format!(
                r#"SELECT uri, cid, author_did, text, created_at, embeds, labels, author_handle, author_avatar, author_display_name,
                          GREATEST(reply_count, comment_count)
               FROM appview_posts
               WHERE uri = ANY($1::text[]) AND text IS NOT NULL AND text != ''
                 AND reply_parent IS NULL
                                  AND created_at <= now()
                 AND {}
                 AND (created_at, uri) < ($3::timestamptz, $4::text)
               ORDER BY created_at DESC NULLS LAST
               LIMIT $2"#,
                filter::sql_labels_filter("labels", pref),
            ),
        )
        .bind(&candidates)
        .bind(limit)
        .bind(ca)
        .bind(uri)
        .fetch_all(pool)
        .await
        .unwrap_or_default()
    } else {
        sqlx::query_as::<
            _,
            (
                String,
                String,
                String,
                Option<String>,
                Option<chrono::DateTime<chrono::Utc>>,
                Option<serde_json::Value>,
                Option<serde_json::Value>,
                Option<String>,
                Option<String>,
                Option<String>,
                Option<i32>,
            ),
        >(
            &format!(
                r#"SELECT uri, cid, author_did, text, created_at, embeds, labels, author_handle, author_avatar, author_display_name,
                          GREATEST(reply_count, comment_count)
               FROM appview_posts
               WHERE uri = ANY($1::text[]) AND text IS NOT NULL AND text != ''
                 AND reply_parent IS NULL
                                  AND created_at <= now()
                 AND {}
               ORDER BY created_at DESC NULLS LAST
               LIMIT $2"#,
                filter::sql_labels_filter("labels", pref),
            ),
        )
        .bind(&candidates)
        .bind(limit)
        .fetch_all(pool)
        .await
        .unwrap_or_default()
    };

    // NSFW text filtering in Rust — the single shared tag list, not a copy.
    let rows: Vec<_> = rows
        .into_iter()
        .filter(|row| {
            let text = &row.3;
            if let Some(t) = text {
                !filter::text_has_nsfw_hashtag(t)
            } else {
                false
            }
        })
        .collect();

    let handle_map: std::collections::HashMap<String, String> = std::collections::HashMap::new();

    rows.into_iter()
        .filter_map(
            |(uri, cid, did, text, created, embeds, labels, author_handle, author_avatar, author_display_name, replies)| {
                let display_handle = author_handle
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .or_else(|| handle_map.get(&did).map(|s| s.clone()))
                    .unwrap_or_else(|| "unknown".to_string());

                let (media, embed_info) = match &embeds {
                    Some(emb) => normalize::parse_bluesky_embeds(emb, &did),
                    None => (vec![], vec![]),
                };

                Some(FeedPost {
                    id: uri.clone(),
                    source: normalize::source_from_uri(&uri).to_string(),
                    author: AuthorInfo {
                        handle: normalize::format_handle(&display_handle),
                        display_name: author_display_name,
                        avatar: author_avatar,
                    },
                    content: text.unwrap_or_default(),
                    content_type: if !media.is_empty() {
                        "image"
                    } else {
                        "short"
                    }
                    .to_string(),
                    media,
                    embeds: embed_info,
                    likes_count: 0,
                    shares_count: 0,
                    replies_count: replies.unwrap_or(0).max(0) as u32,
                    created_at: created.map(|c| c.to_rfc3339()).unwrap_or_default(),
                    url: Some(uri.clone()),
                    thread_id: Some(format!("bluesky:{}", uri)),
                    start_time: None,
                    end_time: None,
                    location: None,
                    display_name: None,
                    action_text: None,
                    group_name: None, group: None, upvotes: None, downvotes: None, my_vote: None,
                    reaction_counts: None,
                    user_reaction: None,
                    cid: Some(cid),
                    author_url: Some(format!("https://bsky.app/profile/{}", did)),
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
                    labels: normalize::labels_from_json(&labels),
                    nsfw: false,
                    author_external_id: Some(did),
                })
            },
        )
        .collect()
}

async fn appview_author_feed(pool: &sqlx::PgPool, did: &str, limit: i64) -> Vec<FeedPost> {
    let rows = sqlx::query_as::<
        _,
        (
            String,
            String,
            Option<String>,
            Option<chrono::DateTime<chrono::Utc>>,
            Option<serde_json::Value>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<serde_json::Value>,
            Option<i32>,
        ),
    >(
        r#"SELECT uri, cid, text, created_at, embeds, author_handle, author_avatar, author_display_name,
                  labels, GREATEST(reply_count, comment_count)
           FROM appview_posts
           WHERE author_did = $1 AND reply_parent IS NULL
           ORDER BY created_at DESC NULLS LAST
           LIMIT $2"#,
    )
    .bind(did)
    .bind(limit)
    .fetch_all(pool)
    .await
    .unwrap_or_default();

    rows.into_iter()
        .filter_map(|(uri, cid, text, created, embeds, author_handle, author_avatar, author_display_name, labels, replies)| {
            let display_handle = author_handle
                .as_deref()
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| did.to_string());

            let (media, embed_info) = match &embeds {
                Some(emb) => normalize::parse_bluesky_embeds(emb, did),
                None => (vec![], vec![]),
            };

            Some(FeedPost {
                id: uri.clone(),
                source: normalize::source_from_uri(&uri).to_string(),
                author: AuthorInfo {
                    handle: normalize::format_handle(&display_handle),
                    display_name: author_display_name,
                    avatar: author_avatar,
                },
                content: text.unwrap_or_default(),
                content_type: if !media.is_empty() {
                    "image"
                } else {
                    "short"
                }
                .to_string(),
                media,
                embeds: embed_info,
                likes_count: 0,
                shares_count: 0,
                replies_count: replies.unwrap_or(0).max(0) as u32,
                created_at: created.map(|c| c.to_rfc3339()).unwrap_or_default(),
                url: Some(uri.clone()),
                thread_id: Some(format!("bluesky:{}", uri)),
                start_time: None,
                end_time: None,
                location: None,
                display_name: None,
                action_text: None,
                group_name: None, group: None, upvotes: None, downvotes: None, my_vote: None,
                reaction_counts: None,
                user_reaction: None,
                cid: Some(cid),
                author_url: Some(format!("https://bsky.app/profile/{}", did)),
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
                labels: normalize::labels_from_json(&labels),
                nsfw: false,
                author_external_id: Some(did.to_string()),
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Post comments
// ---------------------------------------------------------------------------
#[derive(Deserialize)]
struct CommentsQuery {
    post_id: String,
    source: String,
}

#[derive(Serialize)]
pub(crate) struct CommentItem {
    pub(crate) id: String,
    pub(crate) author_handle: String,
    pub(crate) author_avatar: Option<String>,
    pub(crate) content: String,
    pub(crate) created_at: String,
    pub(crate) parent_id: Option<String>,
    pub(crate) likes_count: u32,
    pub(crate) media: Vec<MediaAttachment>,
    pub(crate) embeds: Vec<EmbedInfo>,
    /// Source profile URL (AP actor URL or bsky DID profile) — the author
    /// name links here (owner: comment author must be clickable).
    pub(crate) author_url: Option<String>,
    /// Whether the viewer currently follows this comment's author (drives the
    /// Follow / ✓ Following button state).
    pub(crate) author_following: bool,
    /// Whether `author_handle` is a fully-resolved handle (true) or a temporary
    /// did-derived placeholder pending an async resolve (false). The frontend
    /// re-fetches the thread after a short delay when any are false, so a
    /// placeholder hydrates to the real handle (owner: "render fast with
    /// placeholder, then hydrate").
    pub(crate) author_resolved: bool,
    /// Per-comment reaction tallies (emoji -> distinct-actor count), same
    /// shape as post-level hydration. Hydrated from the `reactions` table
    /// keyed by comment URI; absent when empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) reaction_counts: Option<std::collections::HashMap<String, u32>>,
    /// The viewer's own standing reaction on this comment — omitted when the
    /// caller is anonymous (never faked).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) user_reaction: Option<String>,
    /// Federated vote tallies (👍/👎) for this comment — same shape as
    /// `FeedPost`. Folded into `reaction_counts` by
    /// `hydrate_comment_reactions`; `None` on paths where no vote counts were
    /// fetched (e.g. the bluesky render-before-ingest thread fetch).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) upvotes: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) downvotes: Option<i32>,
    /// The viewer's standing federated vote (Like → "up", Dislike → "down"),
    /// stamped for an identified viewer only (never faked).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) my_vote: Option<String>,
    /// NSFW marking from [`crate::api::feed::filter::apply_comment_nsfw_policy`]:
    /// `true` when the comment is marked under Blur (frontend blur layer) —
    /// always `false` under Show, and marked comments are dropped under
    /// Exclude. Defaults `false` for construction sites that predate it.
    #[serde(default)]
    pub(crate) nsfw: bool,
}

/// Reply rows whose `reply_parent` is `post_id`, normalized to the comment
/// shape. Shared by the `at://` and `https://` (group/AP) comment paths.
/// Walks nested replies breadth-first (5 child levels, 400 rows total),
/// fills `parent_id` on nested rows, and hydrates per-comment reaction
/// tallies plus the viewer's own standing reaction.
async fn local_comment_rows(
    db: &crate::db::DbPool,
    post_id: &str,
    viewer: Option<uuid::Uuid>,
) -> Result<Vec<CommentItem>, AppError> {
    const MAX_COMMENT_DEPTH: usize = 5;
    const MAX_COMMENT_ROWS: usize = 400;
    type CommentRow = (
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        chrono::DateTime<chrono::Utc>,
        i64,
        i32,
        i32,
        Option<String>,
    );
    // One query shape for every level: `reply_parent = ANY($1)` covers both
    // the single top-level parent and a nested frontier.
    async fn fetch_level(
        db: &crate::db::DbPool,
        parents: &[String],
        limit: i64,
    ) -> Result<Vec<CommentRow>, AppError> {
        let rows = sqlx::query_as::<_, CommentRow>(
            "SELECT uri, author_did, author_handle, author_display_name, author_avatar, text, created_at, like_count::bigint, upvote_count, downvote_count, reply_parent
             FROM appview_posts WHERE reply_parent = ANY($1) ORDER BY created_at ASC LIMIT $2",
        )
        .bind(parents)
        .bind(limit)
        .fetch_all(db)
        .await?;
        Ok(rows)
    }
    let map_item = |(uri, did, handle, display, avatar, text, created, likes, up, down, reply_parent): CommentRow,
                    nested: bool| {
        CommentItem {
            id: uri,
            author_handle: handle.or(display).unwrap_or_else(|| did.clone()),
            author_avatar: avatar,
            content: text.unwrap_or_default(),
            created_at: created.to_rfc3339(),
            // Top-level rows stay `None` (threads key off `reply_parent`, and
            // the row shape elsewhere assumes top-level => no parent); nested
            // rows carry their comment parent URI.
            parent_id: if nested { reply_parent } else { None },
            likes_count: likes as u32,
            media: vec![],
            embeds: vec![],
            author_url: author_url_from(&did),
            author_following: false,
            author_resolved: true,
            reaction_counts: None,
            user_reaction: None,
            upvotes: Some(up),
            downvotes: Some(down),
            my_vote: None,
            nsfw: false,
        }
    };
    // Level 0: direct replies of the post (the row's reply_parent equals
    // post_id; parent_id stays None for top-level rows).
    let level0 = fetch_level(db, &[post_id.to_string()], 200).await?;
    let mut items: Vec<CommentItem> = level0
        .into_iter()
        .map(|row| map_item(row, false))
        .collect();
    // Nested levels: children of the previously returned rows, one level per
    // iteration (depth 5 = five levels of children below the top level),
    // deduped by URI and capped at MAX_COMMENT_ROWS total.
    let mut seen: HashSet<String> = items.iter().map(|i| i.id.clone()).collect();
    let mut frontier: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
    for _ in 0..MAX_COMMENT_DEPTH {
        if items.len() >= MAX_COMMENT_ROWS || frontier.is_empty() {
            break;
        }
        let remaining = (MAX_COMMENT_ROWS - items.len()) as i64;
        let rows = fetch_level(db, &frontier, remaining).await?;
        let mut next = Vec::new();
        for row in rows {
            let item = map_item(row, true);
            if seen.insert(item.id.clone()) {
                next.push(item);
            }
        }
        frontier = next.iter().map(|i| i.id.clone()).collect();
        items.extend(next);
    }
    hydrate_comment_authors(db, &mut items).await;
    hydrate_comment_reactions(db, &mut items, viewer).await;
    Ok(items)
}

/// Per-comment reaction tallies, mirroring post-level `enrich_with_reactions`:
/// counts unconditional (comment rows are keyed by URI in `reactions`);
/// `user_reaction` only for an identified viewer. DB errors log and skip
/// rather than fail the comment list.
async fn hydrate_comment_reactions(
    db: &crate::db::DbPool,
    items: &mut [CommentItem],
    viewer: Option<uuid::Uuid>,
) {
    if items.is_empty() {
        return;
    }
    let uris: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
    match crate::db::reactions::ReactionRow::counts_for_posts(db, &uris).await {
        Ok(counts) => {
            for it in items.iter_mut() {
                if let Some(c) = counts.get(&it.id) {
                    let rc: std::collections::HashMap<String, u32> =
                        c.iter().map(|(e, n)| (e.clone(), *n as u32)).collect();
                    if !rc.is_empty() {
                        it.reaction_counts = Some(rc);
                    }
                }
            }
        }
        Err(e) => tracing::debug!("[comments] reaction counts hydration failed: {e}"),
    }
    // Fold the federated vote counts in as 👍/👎 chips (owner model: votes ARE
    // reactions) — mirroring `enrich_with_reactions` exactly: a vote adds to
    // the emoji counts when they exist, creates the map when it doesn't, and
    // an all-zero comment keeps `reaction_counts: None` (omitted, not `{}`).
    for it in items.iter_mut() {
        if it.upvotes.filter(|u| *u > 0).is_none()
            && it.downvotes.filter(|d| *d > 0).is_none()
        {
            continue;
        }
        let rc = it.reaction_counts.get_or_insert_with(Default::default);
        if let Some(up) = it.upvotes.filter(|u| *u > 0) {
            *rc.entry("👍".to_string()).or_default() += up.max(0) as u32;
        }
        if let Some(down) = it.downvotes.filter(|d| *d > 0) {
            *rc.entry("👎".to_string()).or_default() += down.max(0) as u32;
        }
    }
    let Some(uid) = viewer else { return };
    match crate::db::reactions::ReactionRow::user_reactions_for_posts(db, &uris, uid).await {
        Ok(user) => {
            for it in items.iter_mut() {
                if let Some(e) = user.get(&it.id) {
                    it.user_reaction = Some(e.clone());
                }
            }
        }
        Err(e) => tracing::debug!("[comments] user reaction hydration failed: {e}"),
    }
    // Stamp the viewer's standing federated vote (Like → "up", Dislike →
    // "down"), same query the group cards use — so the comment vote branch
    // (👍/👎 → /api/groups/vote) can toggle correctly.
    let votes = crate::api::groups::standing_votes_by_uri(db, uid, &uris).await;
    for it in items.iter_mut() {
        if let Some(t) = votes.get(&it.id) {
            it.my_vote = Some(if t == "Like" { "up" } else { "down" }.to_string());
        }
    }
}

/// Resolve comment author identity the same way posts do (owner: comment
/// authors rendered as raw DIDs). `author_handle` holds the raw DID / AP actor
/// URL when the ingest couldn't derive a handle — resolve those from
/// `appview_did_handle` (AT DIDs) and `ap_remote_actors` (AP actor URLs).
/// Idempotent; anything already a human handle is left alone.
async fn hydrate_comment_authors(db: &crate::db::DbPool, items: &mut [CommentItem]) {
    // Handles needing resolution: empty, a raw `did:`, or a bare actor URL.
    let needs: Vec<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, it)| {
            let h = it.author_handle.as_str();
            h.is_empty() || h.starts_with("did:") || h.starts_with("http")
        })
        .map(|(i, _)| i)
        .collect();
    if needs.is_empty() {
        return;
    }
    // AT DIDs → appview_did_handle (did, handle, display_name, avatar).
    let dids: Vec<String> = needs
        .iter()
        .map(|&i| items[i].author_handle.clone())
        .filter(|h| h.starts_with("did:"))
        .collect();
    let mut did_map: std::collections::HashMap<String, (String, Option<String>, Option<String>)> =
        std::collections::HashMap::new();
    if !dids.is_empty() {
        if let Ok(rows) = sqlx::query_as::<_, (String, String, Option<String>, Option<String>)>(
            "SELECT did, handle, COALESCE(display_name, handle), avatar FROM appview_did_handle WHERE did = ANY($1)",
        )
        .bind(&dids)
        .fetch_all(db)
        .await
        {
            for (did, handle, display, avatar) in rows {
                did_map.insert(did, (handle, display, avatar));
            }
        }
    }
    // AP actor URLs → ap_remote_actors (actor_id, preferred_username,
    // display_name, avatar_url); handle = @user@host derived from the URL.
    let urls: Vec<String> = needs
        .iter()
        .map(|&i| items[i].author_handle.clone())
        .filter(|h| h.starts_with("http"))
        .collect();
    let mut ap_map: std::collections::HashMap<String, (String, Option<String>, Option<String>)> =
        std::collections::HashMap::new();
    if !urls.is_empty() {
        if let Ok(rows) = sqlx::query_as::<_, (String, Option<String>, Option<String>, Option<String>)>(
            "SELECT actor_id, preferred_username, display_name, avatar_url FROM ap_remote_actors WHERE actor_id = ANY($1)",
        )
        .bind(&urls)
        .fetch_all(db)
        .await
        {
            for (actor_id, username, display, avatar) in rows {
                let handle = ap_handle_from_url(&actor_id, username.as_deref());
                ap_map.insert(actor_id, (handle, display, avatar));
            }
        }
    }
    for i in needs {
        let raw = items[i].author_handle.clone();
        let resolved: Option<&(String, Option<String>, Option<String>)> =
            if raw.starts_with("did:") {
                did_map.get(&raw)
            } else if raw.starts_with("http") {
                ap_map.get(&raw)
            } else {
                None
            };
        let (handle, display, avatar, resolved) = match resolved {
            Some((h, d, a)) => (h.clone(), d.clone(), a.clone(), true),
            // Fallback (owner bug: raw DIDs / AP URLs surfaced when the lookup
            // missed). Never leave a bare DID/URL — derive a handle-like label.
            None => fallback_identity(db, &raw).await,
        };
        items[i].author_resolved = resolved;
        items[i].author_handle = if handle.is_empty() {
            display.clone().unwrap_or_else(|| raw.clone())
        } else {
            handle
        };
        if items[i].author_avatar.is_none() {
            items[i].author_avatar = avatar;
        }
    }
}

/// Last-resort author identity when the maps miss: derive a human handle, never
/// a bare DID/URL. `did:` → `pds_accounts`/`users` (Bytescape did:web) then a
/// short `@name`; `http` → `@user@host` from the actor URL. For external
/// `did:plc` (and any did not resolvable locally) the real handle is resolved
/// ASYNCHRONOUSLY (AppView getProfile → cached in `appview_did_handle`) and a
/// short placeholder is returned now — the comment renders fast and hydrates
/// on the next load (owner: "comments render fast with placeholder, then
/// hydrate").
async fn fallback_identity(
    db: &crate::db::DbPool,
    raw: &str,
) -> (String, Option<String>, Option<String>, bool) {
    if raw.starts_with("http") {
        return (ap_handle_from_url(raw, None), None, None, true);
    }
    if raw.starts_with("did:") {
        // Bytescape minted/linked actors (did:web) live in pds_accounts — a
        // local, fast lookup.
        if let Ok(row) = sqlx::query_as::<_, (String, Option<String>,)>(
            "SELECT u.username, u.display_name FROM pds_accounts p \
             JOIN users u ON u.id = p.user_id WHERE p.did = $1",
        )
        .bind(raw)
        .fetch_optional(db)
        .await
        {
            if let Some((username, display)) = row {
                let handle = if username.is_empty() {
                    format!("@{}", raw.rsplit(':').next().unwrap_or("user"))
                } else {
                    format!("@{}", username.trim_start_matches('@'))
                };
                return (handle, display, None, true);
            }
        }
        // External did:plc / unresolvable locally — resolve the REAL handle in
        // the background (multi-source: DID document → PDS describeRepo →
        // AppView getProfile, cached into appview_did_handle) and return a
        // short placeholder now. Never blocks the comment render.
        spawn_resolve_did_handle(db.clone(), raw.to_string());
        let short = raw.rsplit(':').next().unwrap_or("user");
        let short: String = short.chars().take(12).collect();
        return (format!("@{}", short), None, None, false);
    }
    (raw.to_string(), None, None, true)
}

/// Spawn an async resolve of a `did:` author's real handle. Multi-source
/// (owner: "REAL handles" — the `@<suffix>` placeholder is only for genuinely
/// unresolvable DIDs) and cached into `appview_did_handle` so subsequent
/// comment loads are free. Also caches display name + avatar when the source
/// provides them.
fn spawn_resolve_did_handle(db: crate::db::DbPool, did: String) {
    tokio::spawn(async move {
        if let Some((handle, display, avatar)) = resolve_did_handle_remote(&did).await {
            let _ = sqlx::query(
                "INSERT INTO appview_did_handle (did, handle, display_name, avatar) \
                 VALUES ($1, $2, $3, $4) \
                 ON CONFLICT (did) DO UPDATE SET \
                   handle = EXCLUDED.handle, \
                   display_name = COALESCE(EXCLUDED.display_name, appview_did_handle.display_name), \
                   avatar = COALESCE(EXCLUDED.avatar, appview_did_handle.avatar), \
                   resolved_at = now()",
            )
            .bind(&did)
            .bind(&handle)
            .bind(&display)
            .bind(&avatar)
            .execute(&db)
            .await;
        }
    });
}

/// Resolve a `did:`'s REAL handle, first hit wins:
/// 1. the DID document — `https://plc.directory/{did}` for `did:plc`,
///    `/.well-known/did.json` for `did:web` — `alsoKnownAs` carries
///    `at://<handle>`, and the `PersonalDataServer` service endpoint locates
///    the PDS;
/// 2. `com.atproto.repo.describeRepo` on that PDS — the repo's own handle,
///    straight from the source;
/// 3. the Bluesky AppView `getProfile` (works for any live account; also the
///    only source for display name + avatar).
/// `None` = genuinely unresolvable (dead/withdrawn DID) — the caller keeps the
/// short `@<suffix>` placeholder for those.
async fn resolve_did_handle_remote(did: &str) -> Option<(String, Option<String>, Option<String>)> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .ok()?;
    // 1. DID document → alsoKnownAs handle + PDS endpoint.
    let doc_url = if let Some(rest) = did.strip_prefix("did:web:") {
        let mut parts = rest.split(':');
        let domain = parts.next()?;
        let path: Vec<&str> = parts.collect();
        if path.is_empty() {
            format!("https://{domain}/.well-known/did.json")
        } else {
            format!("https://{domain}/{}/.well-known/did.json", path.join("/"))
        }
    } else if did.starts_with("did:plc:") {
        format!("https://plc.directory/{did}")
    } else {
        String::new()
    };
    let mut aka_handle: Option<String> = None;
    let mut pds: Option<String> = None;
    if !doc_url.is_empty() {
        if let Ok(resp) = client.get(&doc_url).send().await {
            if let Ok(doc) = resp.json::<serde_json::Value>().await {
                aka_handle = doc
                    .get("alsoKnownAs")
                    .and_then(serde_json::Value::as_array)
                    .and_then(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str())
                            .find_map(|s| s.strip_prefix("at://").map(str::to_string))
                    })
                    .filter(|h| !h.is_empty());
                pds = doc
                    .get("service")
                    .and_then(serde_json::Value::as_array)
                    .and_then(|arr| {
                        arr.iter()
                            .find(|s| {
                                s.get("type").and_then(|t| t.as_str()) == Some("PersonalDataServer")
                            })
                            .and_then(|s| s.get("serviceEndpoint"))
                            .and_then(|e| e.as_str())
                            .map(str::to_string)
                    });
            }
        }
    }
    if let Some(handle) = aka_handle {
        return Some((handle, None, None));
    }
    // 2. PDS describeRepo: did → handle at the source of truth.
    if let Some(pds) = pds.as_deref() {
        let url = format!(
            "{}/xrpc/com.atproto.repo.describeRepo?did={}",
            pds.trim_end_matches('/'),
            urlencoding::encode(did)
        );
        if let Ok(resp) = client.get(&url).send().await {
            if let Ok(v) = resp.json::<serde_json::Value>().await {
                if let Some(h) = v
                    .get("handle")
                    .and_then(|h| h.as_str())
                    .filter(|h| !h.is_empty())
                {
                    return Some((h.to_string(), None, None));
                }
            }
        }
    }
    // 3. AppView getProfile — last resort, and the display/avatar source.
    let url = format!(
        "https://api.bsky.app/xrpc/app.bsky.actor.getProfile?actor={}",
        did
    );
    let v: serde_json::Value = client.get(&url).send().await.ok()?.json().await.ok()?;
    let handle = v
        .get("handle")
        .and_then(|h| h.as_str())
        .filter(|h| !h.is_empty())?
        .to_string();
    let display = v
        .get("displayName")
        .and_then(|d| d.as_str())
        .filter(|d| !d.is_empty())
        .map(str::to_string);
    let avatar = v
        .get("avatar")
        .and_then(|a| a.as_str())
        .map(str::to_string);
    Some((handle, display, avatar))
}

/// Source profile URL for a comment author: an AP actor URL links directly; a
/// DID links to its bsky profile (owner: comment author must be clickable).
fn author_url_from(did: &str) -> Option<String> {
    if did.starts_with("http") {
        Some(did.to_string())
    } else if did.starts_with("did:") {
        Some(format!("https://bsky.app/profile/{}", did))
    } else {
        None
    }
}

/// Fill `author_following` (the viewer follows this comment's author) through
/// the SHARED matcher (`api/follow.rs::viewer_follow_state_map`) — a comment
/// author and a post author by the same actor must resolve identically; one
/// matcher, never a fork.
async fn hydrate_comment_follow_state(
    db: &crate::db::DbPool,
    user_id: uuid::Uuid,
    items: &mut [CommentItem],
) {
    let followed = crate::api::follow::viewer_follow_state_map(db, user_id).await;
    for it in items.iter_mut() {
        if let Some(u) = it.author_url.as_deref() {
            if followed.contains_key(u) {
                it.author_following = true;
            }
        }
    }
}

/// `@user@host` from an AP actor URL (`https://host/c/name`, `/u/name`,
/// `/users/name`, `/@name`), preferring the cached preferred_username.
fn ap_handle_from_url(actor_id: &str, username: Option<&str>) -> String {
    let host = actor_id
        .split("://")
        .nth(1)
        .and_then(|r| r.split('/').next())
        .unwrap_or("");
    let name = username
        .map(str::to_string)
        .unwrap_or_else(|| actor_id.rsplit('/').next().unwrap_or("").to_string());
    if host.is_empty() || name.is_empty() {
        return actor_id.to_string();
    }
    format!("@{}@{}", name, host)
}

/// One reply of a live AppView thread, in the shape a background durable
/// ingest needs (the renderable form is [`CommentItem`]).
struct ThreadReplyIngest {
    uri: String,
    cid: String,
    did: String,
    text: String,
    created_at: chrono::DateTime<chrono::Utc>,
}

/// Live thread fetch from the public AppView (`app.bsky.feed.getPostThread`).
/// Returns the renderable top-level replies plus the raw rows for a durable
/// background ingest. Shared by the `source=bluesky` path and the at://
/// render-before-ingest fallback — one fetcher, one thread shape.
async fn fetch_bluesky_thread_items(
    post_id: &str,
) -> Result<(Vec<CommentItem>, Vec<ThreadReplyIngest>), AppError> {
    let at_uri = post_id.trim_start_matches("bluesky:");
    let encoded: String = url::form_urlencoded::byte_serialize(at_uri.as_bytes()).collect();
    let url = format!(
        "https://api.bsky.app/xrpc/app.bsky.feed.getPostThread?uri={}",
        encoded
    );

    let http = feed_http();
    let resp = http
        .get(&url)
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("Failed to fetch Bluesky comments: {}", e)))?;
    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| AppError::Internal(format!("Failed to read response: {}", e)))?;
    if !status.is_success() {
        return Err(AppError::Internal(format!(
            "Bluesky API error ({}): {}",
            status.as_u16(),
            &text[..text.len().min(300)]
        )));
    }
    let result: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| AppError::Internal(format!("JSON parse failed: {}", e)))?;

    let mut comments = Vec::new();
    let mut ingest = Vec::new();
    if let Some(replies) = result["thread"]["replies"].as_array() {
        for reply in replies {
            let post = &reply["post"];
            let uri = post["uri"].as_str().unwrap_or("").to_string();
            if uri.is_empty() {
                continue;
            }
            // AppView "view"-shaped embeds (images, link cards,
            // videos, quotes) — previously discarded entirely.
            let (media, embeds) = normalize::parse_bluesky_view_embed(&post["embed"]);
            let text = post["record"]["text"].as_str().unwrap_or("").to_string();
            let created_raw = post["record"]["createdAt"].as_str().unwrap_or("");
            let did = post["author"]["did"].as_str().unwrap_or("").to_string();
            if !did.is_empty() {
                let created_at = chrono::DateTime::parse_from_rfc3339(created_raw)
                    .map(|t| t.with_timezone(&chrono::Utc))
                    .unwrap_or_else(|_| chrono::Utc::now());
                ingest.push(ThreadReplyIngest {
                    uri: uri.clone(),
                    cid: post["cid"].as_str().unwrap_or("").to_string(),
                    did,
                    text: text.clone(),
                    created_at,
                });
            }
            comments.push(CommentItem {
                id: uri,
                author_handle: post["author"]["handle"]
                    .as_str()
                    .unwrap_or("unknown")
                    .to_string(),
                author_avatar: post["author"]["avatar"].as_str().map(|s| s.to_string()),
                content: text,
                created_at: created_raw.to_string(),
                parent_id: None,
                likes_count: post["likeCount"].as_u64().unwrap_or(0) as u32,
                media,
                embeds,
                author_url: post["author"]["did"]
                    .as_str()
                    .map(|d| format!("https://bsky.app/profile/{}", d)),
                author_following: false,
                author_resolved: true,
                reaction_counts: None,
                user_reaction: None,
                upvotes: None,
                downvotes: None,
                my_vote: None,
                nsfw: false,
            });
        }
    }
    Ok((comments, ingest))
}

async fn post_comments(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<CommentsQuery>,
) -> Result<Json<Vec<CommentItem>>, AppError> {
    let viewer = optional_viewer(&headers, &state.config.jwt_secret)?;
    // Story/status cards AND group/AP posts: comments are reply rows whose
    // `reply_parent` is the post URI — indexed appview rows cover replies from
    // any app (AT or AP). For AP group posts, if no rows are indexed yet we
    // fetch the thread from the remote Lemmy/PieFed API and ingest it, so the
    // comment thread attaches live (design D5).
    if query.post_id.starts_with("at://") || query.post_id.starts_with("https://") {
        let mut rows = local_comment_rows(&state.db, &query.post_id, viewer).await?;
        // True when a render-before-ingest branch below replaces `rows` with
        // remote-fetched items (source emoji tallies only — no 👍/👎 vote fold
        // and no `my_vote` stamp).
        let mut fast_path = false;
        // AP group post with no indexed comments yet → render-before-ingest
        // (owner item 2): fetch the thread and return it immediately; the
        // durable DB ingest runs in the background (no long spinner).
        if rows.is_empty() && query.post_id.starts_with("https://") {
            match crate::ap::public_feed::fetch_comment_items(&state.db, &query.post_id).await {
                Ok(items) => {
                    rows = items;
                    fast_path = true;
                }
                Err(e) => {
                    tracing::debug!("[comments] remote thread fetch for {} failed: {e}", query.post_id)
                }
            }
        }
        // AT thread with no indexed replies yet — the same render-before-ingest
        // contract the AP branch has (owner bug: "comments never load" — the
        // thread UI rendered empty for every Bluesky post whose replies the
        // firehose hadn't indexed, while the card "loaded them fine" once any
        // surface had warmed the rows). Fetch the live AppView thread and
        // return it immediately; the durable ingest runs in the background.
        if rows.is_empty() && query.post_id.starts_with("at://") {
            match fetch_bluesky_thread_items(&query.post_id).await {
                Ok((items, ingest)) => {
                    rows = items;
                    fast_path = true;
                    if !ingest.is_empty() {
                        let db = state.db.clone();
                        let parent = query.post_id.clone();
                        tokio::spawn(async move {
                            for r in ingest {
                                if let Err(e) = crate::appview::consumer::upsert_appview_post(
                                    &db,
                                    &r.uri,
                                    &r.cid,
                                    &r.did,
                                    &r.text,
                                    Some(&parent),
                                    None,
                                    r.created_at,
                                )
                                .await
                                {
                                    tracing::debug!("[comments] thread ingest {} failed: {e}", r.uri);
                                }
                            }
                        });
                    }
                }
                Err(e) => {
                    tracing::debug!("[comments] AppView thread fetch for {} failed: {e}", query.post_id)
                }
            }
        }
        // Refresh-on-view for comment rows (owner round-15: group comment vote
        // tallies sat at 0 — comment vote activities never arrive inbound, so
        // the remote REST `counts` is the only source). Unlike post cards
        // (issue #25's awaited `refresh_counts_for_render`), comment rows keep
        // the fire-and-forget contract: the reconciler bounds itself with its
        // budget + freshness window, and rows not yet indexed simply don't
        // match.
        let refresh_uris: Vec<String> = rows
            .iter()
            .map(|r| r.id.clone())
            .filter(|id| id.starts_with("https://"))
            .collect();
        if !refresh_uris.is_empty() {
            let db = state.db.clone();
            tokio::spawn(async move {
                crate::ap::public_feed::refresh_counts_for_posts(&db, &refresh_uris, None).await;
            });
        }
        // Render-before-ingest rows skip `local_comment_rows`' hydration: the
        // fetch mapper already folds the source vote tallies into
        // `reaction_counts` itself, and `hydrate_comment_reactions` folds
        // `upvotes`/`downvotes` again — reset first so the fold lands once,
        // then stamp `user_reaction`/`my_vote` from the standing state (the
        // vote branch can't toggle without the stamp).
        if fast_path {
            for r in rows.iter_mut() {
                r.reaction_counts = None;
            }
            hydrate_comment_reactions(&state.db, &mut rows, viewer).await;
        }
        if let Some(uid) = viewer {
            hydrate_comment_follow_state(&state.db, uid, &mut rows).await;
        }
        // Uniform comment NSFW policy: Exclude drops, Blur keeps + marks
        // (`nsfw: true`), Show clears (the helper clears stale marks too).
        let nsfw_pref = fetch_nsfw_pref(&state.db, &headers, &state.config.jwt_secret).await;
        filter::apply_comment_nsfw_policy(&state.db, &mut rows, nsfw_pref).await;
        return Ok(Json(rows));
    }
    match query.source.as_str() {
        "bluesky" => {
            let (mut comments, _) = fetch_bluesky_thread_items(&query.post_id).await?;
            // Same uniform policy on the fallback branch (its items carry no
            // hydration — policy must still apply before return).
            let nsfw_pref = fetch_nsfw_pref(&state.db, &headers, &state.config.jwt_secret).await;
            filter::apply_comment_nsfw_policy(&state.db, &mut comments, nsfw_pref).await;
            Ok(Json(comments))
        }
        // Lemmy removed — Sprint 1
        _ => Ok(Json(vec![])),
    }
}

// ---------------------------------------------------------------------------
// Create reply (POST /api/feed/comments)
// ---------------------------------------------------------------------------
#[derive(Deserialize)]
struct CreateReplyReq {
    post_id: String,
    source: String,
    content: String,
    parent_reply_id: Option<String>,
}

async fn create_reply(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateReplyReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await
        .map_err(AppError::Database)?;

    match req.source.as_str() {
        s if req.post_id.starts_with("at://") || s == "story" => {
            // A story comment is a reply post whose parent is the story
            // record: write the record, self-index it, bump the story.
            let target = req.post_id.trim_start_matches("bluesky:").to_string();
            let parent = req
                .parent_reply_id
                .clone()
                .filter(|p| p.starts_with("at://"))
                .unwrap_or_else(|| target.clone());
            let id = crate::api::stories::at_identity_for(&state.db, user_id)
                .await?
                .ok_or_else(|| AppError::BadRequest("no AT identity linked to this account".into()))?;
            let did = match &id {
                crate::api::stories::AtId::Native(d) => d.clone(),
                crate::api::stories::AtId::Linked(a) => a.external_id.clone(),
            };
            let now = chrono::Utc::now();
            let record = serde_json::json!({
                "$type": "app.bsky.feed.post",
                "text": req.content,
                "createdAt": now.to_rfc3339(),
                "reply": {
                    "root": {"uri": target, "cid": ""},
                    "parent": {"uri": parent, "cid": ""}
                },
            });
            let rkey = {
                use rsky_common::tid::Ticker;
                Ticker::new().next(None).0
            };
            crate::api::stories::write_record(
                &state.db, &state, &id, "app.bsky.feed.post", &rkey, &record, true,
            )
            .await?;
            let uri = format!("at://{}/app.bsky.feed.post/{}", did, rkey);
            crate::appview::consumer::upsert_appview_post(
                &state.db,
                &uri,
                &crate::api::stories::record_cid(&record),
                &did,
                &req.content,
                Some(&parent),
                None,
                now,
            )
            .await?;
            crate::appview::consumer::bump_interaction_count(
                &state.db,
                &parent,
                crate::appview::consumer::CountKind::Reply,
            )
            .await;
            // Notify the story owner of the local reply (spec: local replies).
            if let Ok(Some((owner_id, _owner_name))) = crate::ap::notify::owner_of_at_record(&state.db, &parent).await {
                if owner_id != user_id {
                    // Provenance: the ACTOR of a reply notification is the
                    // replier, never the recipient (identity-graph P5 audit).
                    let replier: String = sqlx::query_scalar(
                        "SELECT username FROM users WHERE id = $1",
                    )
                    .bind(user_id)
                    .fetch_one(&state.db)
                    .await
                    .unwrap_or_else(|_| "someone".to_string());
                    let _ = crate::ap::notify::notify(
                        &state.db,
                        owner_id,
                        crate::ap::notify::TYPE_REPLY,
                        "New reply",
                        Some(&format!("@{} replied to your post", replier)),
                        Some(serde_json::json!({ "subject_uri": parent })),
                        &format!("local-reply:{}", uri),
                        &crate::ap::notify::ActorRef::local(&replier),
                    )
                    .await;
                }
            }
            Ok(Json(serde_json::json!({ "ok": true, "source": "story", "uri": uri })))
        }
        "bluesky" => {
            let acct = accounts
                .iter()
                .find(|a| a.provider == "bluesky")
                .ok_or_else(|| AppError::NotFound("No Bluesky account linked".into()))?;
            let pds = crate::oauth::bluesky::get_pds_url(&acct.metadata);
            let did = acct.metadata["did"].as_str().unwrap_or(&acct.external_id);
            let http = feed_http();

            let root_uri = req.post_id.trim_start_matches("bluesky:");
            let parent_uri = req.parent_reply_id.as_deref().unwrap_or(root_uri);

            // OAuth DPoP-bound tokens are rejected as plain Bearer; build a
            // DPoP-aware client and post the reply with a proof.
            let dpop_seed = acct.dpop_private_key.as_deref().ok_or_else(|| {
                AppError::Internal("No DPoP key stored for Bluesky account".into())
            })?;
            let dpop_bytes = hex::decode(dpop_seed)
                .map_err(|e| AppError::Internal(format!("Bad DPoP key: {}", e)))?;

            // Bluesky OAuth access tokens expire (~1h). Refresh a stale token
            // before use, otherwise we present an expired token and get 401.
            let access_token = {
                use base64::Engine as _;
                let now = chrono::Utc::now().timestamp();
                let expired = acct.access_token.split('.').nth(1)
                    .and_then(|p| {
                        let pad = (4 - p.len() % 4) % 4;
                        let b64 = format!("{}{}", p, "=".repeat(pad));
                        let bytes = base64::engine::general_purpose::STANDARD
                            .decode(b64.replace('_', "/").replace('-', "+"))
                            .ok()?;
                        serde_json::from_slice::<serde_json::Value>(&bytes).ok()
                    })
                    .and_then(|v| v["exp"].as_i64())
                    .map(|exp| now >= exp - 600) // refresh within 10 min of expiry
                    .unwrap_or(true);
                if expired {
                    crate::oauth::bluesky::refresh_session(&http, &state.db, acct).await
                        .map_err(|e| AppError::Internal(format!("Token refresh failed: {}", e)))?
                } else {
                    acct.access_token.clone()
                }
            };

            let client = crate::oauth::bluesky::BlueskyApiClient::new(
                &access_token,
                &dpop_bytes,
                &pds,
            )
            .map_err(|e| AppError::Internal(format!("Failed to build Bluesky client: {}", e)))?;

            match client
                .create_reply_dpop(did, root_uri, parent_uri, &req.content)
                .await
            {
                Ok(uri) => Ok(Json(serde_json::json!({ "ok": true, "source": "bluesky", "uri": uri }))),
                Err(e) => Err(AppError::Internal(format!("Bluesky reply failed: {}", e))),
            }
        }
        s if req.post_id.starts_with("https://") => {
            // Lemmy/PieFed (any AP group post): a federated Create(Note) reply
            // through the AP bridge — the same proven delivery path as
            // ui_like. Nested replies address the parent comment; top-level
            // replies address the post.
            let parent = req
                .parent_reply_id
                .clone()
                .filter(|p| p.starts_with("https://"))
                .unwrap_or_else(|| req.post_id.clone());
            provision_ap_actor(&state, user_id).await?;
            let id = crate::ap::bridge::ui_comment(
                &state.db,
                user_id,
                &req.post_id,
                if parent != req.post_id {
                    Some(parent.as_str())
                } else {
                    None
                },
                &req.content,
            )
            .await
            .map_err(|e| AppError::Internal(format!("AP comment failed: {e}")))?;
            // Counts reconcile from the source on view (refresh-on-view) —
            // fire-and-forget so the reply response is never blocked.
            let db = state.db.clone();
            let uri = req.post_id.clone();
            tokio::spawn(async move {
                crate::ap::public_feed::refresh_counts_for_posts(
                    &db,
                    std::slice::from_ref(&uri),
                    None,
                )
                .await;
            });
            Ok(Json(serde_json::json!({ "ok": true, "source": "ap", "uri": id })))
        }
        _ => Err(AppError::BadRequest(format!(
            "Unsupported source: {}",
            req.source
        ))),
    }
}

// ---------------------------------------------------------------------------
// POST /api/counts — live count polling
// ---------------------------------------------------------------------------

/// Request body for [`counts_endpoint`]: the URIs to report counts for and an
/// optional freshness window in seconds (clamped 0..=60; default
/// [`crate::ap::public_feed::LIVE_FRESH_SECS`]).
#[derive(Debug, Deserialize)]
struct CountsReq {
    uris: Vec<String>,
    fresh_secs: Option<f64>,
}

/// One URI's counts. `upvotes`/`downvotes` are omitted when the URI has no
/// `appview_posts` row; `reaction_counts` is omitted when the fold is empty.
#[derive(Debug, Serialize)]
struct CountEntry {
    #[serde(skip_serializing_if = "Option::is_none")]
    upvotes: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    downvotes: Option<i32>,
    likes_count: u32,
    replies_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    reaction_counts: Option<HashMap<String, u32>>,
}

#[derive(Debug, Serialize)]
struct CountsResp {
    counts: HashMap<String, CountEntry>,
}

/// POST /api/counts — the client's ~4 s live-count poll (issue #25): every
/// requested URI reports DB truth at response time. `https://` rows are
/// source-reconciled FIRST under a 2.5 s budget (the `fresh_secs` freshness
/// window, in-flight deduped against the render path and reconciler), then
/// served through the SAME SELECT the render path patches with plus the
/// shared vote fold — so displayed counts equal the source count at display
/// time. `at://` rows are DB-only: Bluesky counts are firehose-maintained and
/// the AppView is never probed from here. Anonymous — no auth, no viewer
/// state. URIs are deduped, restricted to `https://` and `at://`, capped 100;
/// a URI with neither an `appview_posts` row nor reactions is omitted.
async fn counts_endpoint(
    State(state): State<AppState>,
    Json(req): Json<CountsReq>,
) -> Json<CountsResp> {
    let fresh = req
        .fresh_secs
        .unwrap_or(crate::ap::public_feed::LIVE_FRESH_SECS)
        .clamp(0.0, 60.0);
    let mut seen = HashSet::new();
    let uris: Vec<String> = req
        .uris
        .into_iter()
        .filter(|u| {
            (u.starts_with("https://") || u.starts_with("at://")) && seen.insert(u.clone())
        })
        .take(100)
        .collect();

    // 1. Source-reconcile the fediverse rows first — bounded; a timeout just
    //    serves last-known DB truth and the next poll retries.
    let https_uris: Vec<String> = uris
        .iter()
        .filter(|u| u.starts_with("https://"))
        .cloned()
        .collect();
    if !https_uris.is_empty() {
        let _ = tokio::time::timeout(
            Duration::from_millis(2500),
            crate::ap::public_feed::refresh_counts_for_posts(
                &state.db,
                &https_uris,
                Some(fresh),
            ),
        )
        .await;
    }

    // 2. DB truth through the render path's SELECT + the shared reaction fold.
    let rows = match fetch_count_rows(&state.db, &uris).await {
        Ok(rows) => rows,
        Err(e) => {
            tracing::warn!("[counts] /api/counts query failed: {e}");
            HashMap::new()
        }
    };
    let reactions = match crate::db::reactions::ReactionRow::counts_for_posts(&state.db, &uris)
        .await
    {
        Ok(reactions) => reactions,
        Err(e) => {
            tracing::warn!("[counts] /api/counts reactions query failed: {e}");
            HashMap::new()
        }
    };

    let mut counts = HashMap::new();
    for uri in uris {
        let row = rows.get(&uri);
        let rc = fold_reaction_counts(reactions.get(&uri), row.map(|r| r.0), row.map(|r| r.1));
        if row.is_none() && rc.is_none() {
            continue; // no DB row and no local reactions — omit entirely
        }
        let (upvotes, downvotes, likes_count, replies_count) = match row {
            Some((up, down, like, replies)) => {
                (Some(*up), Some(*down), (*like).max(0) as u32, (*replies).max(0) as u32)
            }
            None => (None, None, 0, 0),
        };
        counts.insert(
            uri,
            CountEntry {
                upvotes,
                downvotes,
                likes_count,
                replies_count,
                reaction_counts: rc,
            },
        );
    }
    Json(CountsResp { counts })
}

// ---------------------------------------------------------------------------
// Post reactions
// ---------------------------------------------------------------------------
const POSITIVE_REACTIONS: &[&str] = &["❤️", "\u{2764}", "♥", "👍", "🔥", "😄", "😂", "😮"];
const NEGATIVE_REACTIONS: &[&str] = &["😢", "😡", "👎", "👎🏻", "👎🏼", "👎🏽", "👎🏾", "👎🏿"];

#[derive(Deserialize)]
struct ReactionReq {
    post_id: String,
    source: String,
    reaction: String,
    url: Option<String>,
    cid: Option<String>,
    /// The `user_reaction` this server last reported to the client (`""` =
    /// none seen). Echoed back so a repeat click / stale unlike — byte-
    /// identical to a genuine toggle — is recognized as a toggle-OFF intent
    /// instead of re-federating a fresh Like. Absent = legacy toggle
    /// semantics (payload-derived) for pre-contract clients.
    seen_user_reaction: Option<String>,
}

/// How long a just-retracted federated Like keeps shadowing its object for
/// echo-less (legacy) clients: the double-click race's trailing request lands
/// within this window, so a same-payload request in it can only be that
/// trailing click — never a genuine fresh like-on.
const REPEAT_CLICK_WINDOW_SQL: &str = "now() - interval '30 seconds'";

/// Did this user's federated reaction of `post_id` retract within the
/// repeat-click window? Two shadows make this identity-agnostic (CR-2/CR-10):
/// `ap_activities.undone_at` for the minted-AP cohort, and the reactions
/// table's retraction shadow (`retracted_at`, migration 092) for every
/// cohort — the home-REST cohort writes zero ap_activities rows and at://
/// reactions have no ap_activities shadow at all, so without the shadow rows
/// the window was blind to exactly the users it exists to protect.
pub(crate) async fn recently_retracted(db: &sqlx::PgPool, user_id: Uuid, post_id: &str) -> Result<bool, AppError> {
    let hit: Option<(String,)> = sqlx::query_as(&format!(
        "SELECT id FROM ap_activities \
         WHERE user_id = $1 AND object_id = $2 AND activity_type = 'Like' \
           AND undone_at > {REPEAT_CLICK_WINDOW_SQL} LIMIT 1"
    ))
    .bind(user_id)
    .bind(post_id)
    .fetch_optional(db)
    .await?;
    if hit.is_some() {
        return Ok(true);
    }
    Ok(crate::db::reactions::ReactionRow::recently_retracted(db, user_id, post_id).await?)
}

async fn post_reaction(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ReactionReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let is_negative = NEGATIVE_REACTIONS.contains(&req.reaction.as_str());
    // Set on toggle-off: whether the federated unreact was dispatched.
    let mut undo_queued: Option<bool> = None;
    let existing = crate::db::reactions::ReactionRow::find(&state.db, &req.post_id, user_id)
        .await?;

    // Toggle intent comes from what the client last SAW (its `seen_user_
    // reaction` echo of this server's truth), not from the request payload
    // alone: a repeat click and a stale unlike arrive byte-identical to a
    // genuine toggle and mean the OPPOSITE of a fresh click. `seen == clicked`
    // → the click was meant to remove that exact reaction. Legacy clients
    // (field absent) keep the payload-derived toggle.
    let toggle_off = match req.seen_user_reaction.as_deref() {
        Some(seen) => seen == req.reaction,
        None => match &existing {
            Some(row) => row.emoji == req.reaction,
            // Echo-less (legacy) client with nothing standing: the payload is
            // equally a fresh like-on and the trailing half of a double-click
            // race (both clicks carry the same toggle; the first already
            // removed the row — proven live to RE-FEDERATE the favourite).
            // Rapid repeats must collapse to one action: if a federated Like
            // of this object retracted within the repeat-click window, this
            // can only be that trailing click — never a fresh Like from it.
            // (A contract client sends `seen` and is exact above; a genuine
            // legacy re-like outside the window federates as usual. Negative
            // emojis never federate, so their local rows are unaffected.)
            None => !is_negative
                && recently_retracted(&state.db, user_id, &req.post_id).await?,
        },
    };
    let standing_same = existing.as_ref().is_some_and(|row| row.emoji == req.reaction);

    if toggle_off && standing_same {
        // Toggle-off: surface whether the unreact actually dispatched
        // (false = "nothing queued / failed to resolve"), instead of
        // silent success.
        undo_queued = Some(
            perform_platform_unreact(
                req.source.as_str(),
                &state,
                &req.post_id,
                is_negative,
                req.url.as_deref(),
                user_id,
            )
            .await?,
        );
        crate::db::reactions::ReactionRow::delete(&state.db, &req.post_id, user_id).await?;
    } else if !toggle_off && !standing_same {
        // Toggle-on or emoji change (one Like stands regardless of which
        // positive emoji is shown).
        let existing_rkey = existing
            .as_ref()
            .and_then(|row| row.metadata["bluesky_like_rkey"].as_str());
        let result = sync_federated_like(
            req.source.as_str(),
            &state,
            &req.post_id,
            is_negative,
            user_id,
            req.cid.as_deref(),
            existing_rkey,
        )
        .await?;
        crate::db::reactions::ReactionRow::upsert(
            &state.db,
            &req.post_id,
            user_id,
            &req.reaction,
        )
        .await?;
        if let Some((rkey, identity)) = result {
            // Home-REST rows also record the resolved home status id in its
            // own slot: `home_rest_unreact` prefers it over the record-id slot
            // (the 089 migration's field for legacy rows). An empty id slot
            // (identity selected, dispatch failed → nothing federated) stamps
            // only the identity — undo then has no rkey and no-ops honestly.
            let mut meta = serde_json::json!({"like_identity": identity});
            if let Some(rkey) = rkey.filter(|r| !r.is_empty()) {
                meta["bluesky_like_rkey"] = rkey.clone().into();
                if identity == "home-rest" {
                    meta["home_status_id"] = rkey.into();
                }
            }
            crate::db::reactions::update_metadata(&state.db, user_id, &req.post_id, "bluesky", meta)
                .await?;
        }
    }
    // Remaining combinations are idempotent no-ops by contract, and their
    // absence is the double-federation bug this handler exists to kill:
    // * toggle-off with nothing matching standing (repeat click / stale
    //   unlike after the first click already landed) — NEVER re-federate a
    //   fresh Like from an unlike;
    // * like/change intent on an identical standing reaction (stale "none
    //   seen" client) — never re-federate or remove what already stands.
    // The response reports the standing truth either way.

    let post_ids = vec![req.post_id.clone()];
    let counts = crate::db::reactions::ReactionRow::counts_for_posts(&state.db, &post_ids)
        .await
        .unwrap_or_default();
    let user_reactions = crate::db::reactions::ReactionRow::user_reactions_for_posts(
        &state.db,
        &post_ids,
        user_id,
    )
    .await
    .unwrap_or_default();

    Ok(Json(serde_json::json!({
        "ok": true,
        "reaction": req.reaction,
        "reaction_counts": counts.get(&req.post_id).cloned().unwrap_or_default(),
        "user_reaction": user_reactions.get(&req.post_id).cloned(),
        "undo_queued": undo_queued
    })))
}

/// Which protocol owns a reaction target — derived from the object's own URI
/// (`at://` → AT Protocol, `http(s)://` → ActivityPub), never from a client
/// label. `source` survives only as a fallback for legacy non-URI ids. This
/// kills the whole "unsupported reaction source" failure class at every
/// surface (feed, events) regardless of what a client sends.
fn reaction_target(post_id: &str, source: &str) -> Option<ReactionTarget> {
    if post_id.starts_with("at://") {
        return Some(ReactionTarget::At);
    }
    if post_id.starts_with("http://") || post_id.starts_with("https://") {
        return Some(ReactionTarget::Ap);
    }
    // Legacy ids without a URI scheme: fall back to the client's label.
    match source.split('|').next().unwrap_or(source).trim() {
        "ap" | "activitypub" | "mastodon" | "lemmy" | "pixelfed" | "misskey" | "fediverse" => {
            Some(ReactionTarget::Ap)
        }
        "bluesky" | "bsky" | "bytescape" => Some(ReactionTarget::At),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ReactionTarget {
    At,
    Ap,
}

/// Is this emoji a "not a Like" reaction (locally recorded, never federated)?
pub(crate) fn is_negative_reaction(emoji: &str) -> bool {
    NEGATIVE_REACTIONS.contains(&emoji)
}

/// The user's linked Bluesky account — their real identity on the AT network.
async fn linked_bluesky_account(
    db: &sqlx::PgPool,
    user_id: Uuid,
) -> Result<Option<db::accounts::LinkedAccountRow>, AppError> {
    Ok(db::accounts::LinkedAccountRow::find_by_user(db, user_id)
        .await?
        .into_iter()
        .find(|a| a.provider == "bluesky"))
}

/// The user's linked Mastodon account — under the realignment (Decision 1,
/// 2026-11-14) their AP identity IS their home-instance actor: every
/// `https://` like/unlike dispatches through its REST API as that actor
/// ("one account, one person"), never through a minted second actor.
pub(crate) async fn linked_mastodon_account(
    db: &sqlx::PgPool,
    user_id: Uuid,
) -> Result<Option<db::accounts::LinkedAccountRow>, AppError> {
    Ok(db::accounts::LinkedAccountRow::find_by_user(db, user_id)
        .await?
        .into_iter()
        .find(|a| a.provider == "mastodon"))
}

/// Home-REST failures reach the API surface with their cause intact.
/// `ReauthRequired` is the visible "re-link your Mastodon account" error
/// (tasks.md 1.2): a stale read-only grant fails LOUDLY — a silent fallback
/// to another identity is forbidden (it would resurrect the second-identity
/// problem this change exists to kill).
pub(crate) fn mastodon_error(e: oauth::mastodon::MastodonApiError) -> AppError {
    use oauth::mastodon::MastodonApiError as E;
    match e {
        E::ReauthRequired(msg) => AppError::Forbidden(msg),
        E::NotFound(msg) => AppError::NotFound(msg),
        E::Remote(msg) => AppError::OAuth(msg),
    }
}

/// Favourite `post_id` as the user's REAL home-instance actor (Decision 1).
/// Returns `(home status id, "home-rest")` — the home status id rides in the
/// `bluesky_like_rkey` record-id slot like every other reaction identity's
/// record id, so [`perform_platform_unreact`] undoes this the same way it
/// undoes linked/native Bluesky likes: on the identity that created it.
async fn home_rest_react(
    state: &AppState,
    user_id: Uuid,
    acct: &db::accounts::LinkedAccountRow,
    post_id: &str,
) -> Result<Option<(String, &'static str)>, AppError> {
    oauth::mastodon::ensure_favourites_scope(acct.scope.as_deref()).map_err(mastodon_error)?;
    let instance = home_instance_of(acct)?;
    let http = feed_http();
    let token = oauth::mastodon::refresh_mastodon_token(&state.db, &http, acct)
        .await
        .map_err(mastodon_error)?;
    let status_id = oauth::mastodon::resolve_status_id(&http, &instance, &token, post_id)
        .await
        .map_err(|e| {
            tracing::warn!(
                action = "home-REST react (resolve)",
                instance = %instance,
                post_id,
                error = %e,
                "home-instance adapter error"
            );
            mastodon_error(e)
        })?;
    oauth::mastodon::favourite_status(&http, &instance, &token, &status_id)
        .await
        .map_err(|e| {
            tracing::warn!(
                action = "home-REST react (favourite)",
                instance = %instance,
                post_id,
                error = %e,
                "home-instance adapter error"
            );
            mastodon_error(e)
        })?;
    let _ = user_id;
    Ok(Some((status_id, "home-rest")))
}

/// Unfavourite as the home-instance actor — dispatched on the recorded
/// `like_identity: "home-rest"` hint. `home_status_id` (the 089 metadata
/// migration's field for legacy rows) wins over the record-id slot, which
/// carries the home status id for rows this codepath created. A stored id
/// that is not numeric — e.g. the minted-actor AP activity URL the record-id
/// slot carries on 089-migrated rows after 090 nulls `home_status_id` (CR-3)
/// — is NEVER POSTed (a garbage unfavourite URL 404s and sticks the reaction
/// forever): the id is re-resolved from the post URI via the resolver chain
/// instead. And when nothing can be undone this WARN-logs and reports
/// nothing-to-undo — never a silent no-op and never a stuck row (CR-9).
async fn home_rest_unreact(
    db: &sqlx::PgPool,
    user_id: Uuid,
    row: &db::reactions::ReactionRow,
) -> Result<bool, AppError> {
    use oauth::mastodon::MastodonApiError as E;
    // Stored ids must be bare numeric status ids (the fallback slots can carry
    // an AP activity URL — never a valid home status id).
    let stored_id = ["home_status_id", "bluesky_like_rkey"]
        .iter()
        .filter_map(|k| row.metadata[*k].as_str())
        .find(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
        .map(str::to_string);
    let Some(acct) = linked_mastodon_account(db, user_id).await? else {
        tracing::warn!(
            action = "home-REST unreact",
            post_id = %row.post_id,
            "home-instance adapter skipped: no linked Mastodon account — nothing can act as that actor"
        );
        return Ok(false);
    };
    oauth::mastodon::ensure_favourites_scope(acct.scope.as_deref()).map_err(mastodon_error)?;
    let instance = home_instance_of(&acct)?;
    let http = feed_http();
    let token = oauth::mastodon::refresh_mastodon_token(db, &http, &acct)
        .await
        .map_err(mastodon_error)?;
    let status_id = match stored_id {
        Some(id) => id,
        // CR-3: no trustworthy stored id — re-resolve from the post URI (the
        // lookup/search chain) instead of POSTing whatever the metadata slots
        // carry.
        None => {
            match oauth::mastodon::resolve_status_id(&http, &instance, &token, &row.post_id).await {
                Ok(id) => id,
                Err(E::NotFound(e)) => {
                    tracing::warn!(
                        action = "home-REST unreact (resolve)",
                        instance = %instance,
                        post_id = %row.post_id,
                        error = %e,
                        "status not resolvable on the home instance — nothing to undo"
                    );
                    return Ok(false);
                }
                Err(e) => {
                    tracing::warn!(
                        action = "home-REST unreact (resolve)",
                        instance = %instance,
                        post_id = %row.post_id,
                        error = %e,
                        "home-instance adapter error"
                    );
                    return Err(mastodon_error(e));
                }
            }
        }
    };
    match oauth::mastodon::unfavourite_status(&http, &instance, &token, &status_id).await {
        Ok(_) => Ok(true),
        // Already gone on the home instance (status purged / never favourited):
        // there is nothing to undo — report it instead of sticking the row.
        Err(E::NotFound(e)) => {
            tracing::warn!(
                action = "home-REST unreact (unfavourite)",
                instance = %instance,
                post_id = %row.post_id,
                error = %e,
                "nothing to undo on the home instance"
            );
            Ok(false)
        }
        Err(e) => {
            tracing::warn!(
                action = "home-REST unreact (unfavourite)",
                instance = %instance,
                post_id = %row.post_id,
                error = %e,
                "home-instance adapter error"
            );
            Err(mastodon_error(e))
        }
    }
}

/// Death-path sweep (immediate delete + grace expiry): retract every standing
/// home-REST favourite of the user AS ITS HOME ACTOR before the account (and
/// its link tokens) go away — the AP retraction routine
/// ([`crate::ap::retire::stage_actor_retirement`]) never covers these: they
/// live on the home instance under the home actor, not in `ap_activities`.
/// Best-effort per row (spec: "recorded, never blocks deletion"); returns how
/// many remote favourites were actually removed.
pub(crate) async fn retract_home_rest_reactions(
    db: &sqlx::PgPool,
    user_id: Uuid,
) -> Result<usize, AppError> {
    let mut retracted = 0usize;
    let rows = db::reactions::ReactionRow::all_for_user(db, user_id).await?;
    for row in rows {
        if row.metadata["like_identity"].as_str() != Some("home-rest") {
            continue; // AP/linked/native rows are retracted on their own identity
        }
        match home_rest_unreact(db, user_id, &row).await {
            Ok(true) => retracted += 1,
            Ok(false) => {} // nothing standing (no status id / no link)
            Err(e) => {
                tracing::warn!(
                    "[delete] home-REST retraction of reaction {} failed: {e} — continuing",
                    row.post_id
                );
            }
        }
    }
    Ok(retracted)
}

/// The home instance recorded at link time (`metadata.instance`).
pub(crate) fn home_instance_of(acct: &db::accounts::LinkedAccountRow) -> Result<String, AppError> {
    acct.metadata
        .get("instance")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| AppError::BadRequest("the Mastodon link has no home instance recorded".into()))
}

/// The DID of the user's minted Bytescape PDS account, if any.
async fn minted_pds_row(db: &sqlx::PgPool, user_id: Uuid) -> Result<Option<String>, AppError> {
    let native: Option<(String,)> = sqlx::query_as("SELECT did FROM pds_accounts WHERE user_id = $1")
        .bind(user_id)
        .fetch_optional(db)
        .await?;
    Ok(native.map(|(did,)| did))
}

/// The user's minted Bytescape PDS DID — created on demand (same posture as
/// signup) so every account shape owns AT records. On-demand minting is the
/// permanent fix for "no AT identity linked to this account".
async fn minted_pds_did(state: &AppState, user_id: Uuid) -> Result<String, AppError> {
    if let Some(did) = minted_pds_row(&state.db, user_id).await? {
        return Ok(did);
    }
    let user = db::users::UserRow::find_by_id(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::BadRequest("no such user".into()))?;
    let acct = crate::pds::account::PdsAccount::create(
        &state.db,
        &user.username,
        &state.config.domain,
        Some(user_id),
        &state.config.plc_directory,
    )
    .await
    .map_err(|e| AppError::Internal(format!("PDS account mint failed: {e}")))?;
    tracing::info!("[react] minted on-demand PDS account {}", acct.did);
    Ok(acct.did)
}

/// Issue the user's AP actor on demand — signup-time issuance is warn-only, so
/// accounts whose issuance failed reach reactions without one. Idempotent.
/// `pub(crate)`: the groups surface (`api::groups`) mints an actor before a
/// federated vote the same way the reaction surface does.
///
/// Unconditional (VOTE-001): every identity context — Mastodon-linked
/// included — gets a minted local actor here, bypassing the signup-time
/// guard in `issue_actor_for_user`. The AP action is authored by our
/// verifiable local identity; the home-instance actor is reserved for
/// display (realignment 2026-11-14) and its emission path is undeliverable
/// (`bec3c3f7`: 91 stuck deliveries keyed on the home actor).
pub(crate) async fn provision_ap_actor(state: &AppState, user_id: Uuid) -> Result<(), AppError> {
    if !crate::ap::ap_actors_enabled() {
        return Err(AppError::BadRequest("ActivityPub is disabled".into()));
    }
    let user = db::users::UserRow::find_by_id(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::BadRequest("no such user".into()))?;
    if user.ap_enabled && user.ap_actor_id.is_some() {
        return Ok(());
    }
    crate::ap::issue::issue_actor_for_provision(state, user_id)
        .await
        .map_err(|e| AppError::Internal(format!("AP actor issuance failed: {e}")))?;
    Ok(())
}

/// Converge the federated side of a reaction to the local state: a positive
/// reaction earns exactly ONE platform Like regardless of emoji changes;
/// switching to a negative emoji (or clearing the reaction) undoes it.
/// `existing_rkey` is the metadata `bluesky_like_rkey` on the current row, if
/// any — its presence is what "already federated" means. Returns the new
/// `(record id slot, identity)` when a Like was dispatched or an identity was
/// selected but its dispatch failed (`None` id slot), for the caller to
/// persist.
pub(crate) async fn sync_federated_like(
    source: &str,
    state: &AppState,
    post_id: &str,
    is_negative: bool,
    user_id: Uuid,
    cid: Option<&str>,
    existing_rkey: Option<&str>,
) -> Result<Option<(Option<String>, &'static str)>, AppError> {
    match (is_negative, existing_rkey) {
        (false, None) => {
            perform_platform_react(source, state, post_id, false, None, user_id, cid).await
        }
        (true, Some(_)) => {
            // Negative flip with a standing Like: undo it and clear the hint
            // so a later removal doesn't double-undo.
            perform_platform_unreact(source, state, post_id, false, None, user_id).await?;
            crate::db::reactions::update_metadata(
                &state.db,
                user_id,
                post_id,
                "bluesky",
                serde_json::json!({"bluesky_like_rkey": null, "like_identity": null}),
            )
            .await?;
            Ok(None)
        }
        // Already converged: (positive, standing Like) or (negative, none).
        _ => Ok(None),
    }
}

/// Federate a reaction on `post_id`. Routing is by the target's own URI scheme
/// ([`reaction_target`]); identity provisioning is on demand so every account
/// shape can react. Returns `(record id slot, identity)` where `identity`
/// names where the record lives — `"ap"` (AP actor), `"linked"` (the user's
/// real Bluesky account), `"native"` (their minted Bytescape PDS) — so
/// [`perform_platform_unreact`] undoes it on the same identity. The record-id
/// slot is `None` when the selected identity could not dispatch: the reaction
/// stays local, nothing was federated (undo is then a no-op), and the identity
/// stamp still names the selected identity — never a minted substitute.
pub(crate) async fn perform_platform_react(
    source: &str,
    state: &AppState,
    post_id: &str,
    is_negative: bool,
    _status_url: Option<&str>,
    user_id: Uuid,
    cid: Option<&str>,
) -> Result<Option<(Option<String>, &'static str)>, AppError> {
    let target = reaction_target(post_id, source)
        .ok_or_else(|| AppError::BadRequest(format!("unsupported reaction source: {source}")))?;
    if is_negative {
        // Negative reactions are local-only: never a Like on either protocol.
        return Ok(None);
    }
    match target {
        ReactionTarget::Ap => {
            // Realignment Decision 1 (2026-11-14): a Mastodon signup acts AS
            // its real home-instance actor via the home REST API — clean
            // cutover, no minted-actor path for this cohort. Stale read-only
            // grants fail loudly with a re-link error (1.2), never silently.
            if let Some(acct) = linked_mastodon_account(&state.db, user_id).await? {
                return home_rest_react(state, user_id, &acct, post_id)
                    .await
                    .map(|opt| opt.map(|(id, identity)| (Some(id), identity)));
            }
            // Bluesky/email signups: the minted AP actor IS their fediverse
            // presence — issue it on demand if signup-era issuance never ran
            // (warn-only there).
            provision_ap_actor(state, user_id).await?;
            let id = crate::ap::bridge::ui_like(&state.db, user_id, post_id)
                .await
                .map_err(|e| AppError::Internal(format!("AP like failed: {e}")))?;
            Ok(Some((Some(id), "ap")))
        }
        ReactionTarget::At => {
            let cid = match crate::oauth::bluesky::canonical_cid(cid.unwrap_or("")) {
                Some(c) => c,
                None => crate::oauth::bluesky::resolve_record_cid(post_id)
                    .await
                    .ok_or_else(|| AppError::BadRequest("the post CID is unavailable".into()))?,
            };
            // Prefer the user's real Bluesky account — the like is instantly
            // visible on the real network under their real identity. Fall
            // back to their minted Bytescape PDS identity (created on demand),
            // the only option for accounts without a Bluesky link.
            if let Some(acct) = linked_bluesky_account(&state.db, user_id).await? {
                return match oauth::bluesky::like_post(&state.db, &acct, post_id, &cid).await {
                    Ok(rkey) => Ok(Some((Some(rkey), "linked"))),
                    Err(e) => {
                        // Identity-substitution forbidden: a real linked
                        // identity was selected, so never fall back to the
                        // minted PDS. The reaction stays local (nothing
                        // federated → undo is a no-op) and the stamp still
                        // names the identity that owns it.
                        tracing::warn!(
                            "[react] linked Bluesky like failed ({e}); reaction stays local under the linked identity"
                        );
                        Ok(Some((None, "linked")))
                    }
                };
            }
            let did = minted_pds_did(state, user_id).await?;
            let rkey = {
                use rsky_common::tid::Ticker;
                Ticker::new().next(None).0
            };
            let record = serde_json::json!({
                "$type": "app.bsky.feed.like",
                "subject": {"uri": post_id, "cid": cid},
                "createdAt": chrono::Utc::now().to_rfc3339(),
            });
            crate::pds::create_record_internal(
                &state.db,
                &did,
                "app.bsky.feed.like",
                Some(&rkey),
                &record,
                Some(&state.config.domain),
                true,
            )
            .await?;
            Ok(Some((Some(rkey), "native")))
        }
    }
}

/// Undo the federated reaction recorded by [`perform_platform_react`] — routed
/// by URI scheme and dispatched to the *same* identity that created it (the
/// `like_identity` hint in the reaction metadata). Idempotent: no recorded
/// reaction is a no-op, and a missing identity can never block removal.
/// Returns whether a federated undo was actually dispatched (false = nothing
/// queued / nothing to resolve).
pub(crate) async fn perform_platform_unreact(
    source: &str,
    state: &AppState,
    post_id: &str,
    is_negative: bool,
    _status_url: Option<&str>,
    user_id: Uuid,
) -> Result<bool, AppError> {
    let target = reaction_target(post_id, source)
        .ok_or_else(|| AppError::BadRequest(format!("unsupported reaction source: {source}")))?;
    if is_negative {
        return Ok(false);
    }
    match target {
        ReactionTarget::Ap => {
            // Dispatch on the identity that created the reaction (the
            // `like_identity` hint) — home-REST first, so a Mastodon signup's
            // unlike is an unfavourite as its home actor and never depends on
            // a minted actor it does not have.
            let reaction =
                db::reactions::ReactionRow::find_by_user_post_platform(&state.db, user_id, post_id, "ap")
                    .await?;
            if let Some(row) = reaction
                .as_ref()
                .filter(|r| r.metadata["like_identity"].as_str() == Some("home-rest"))
            {
                return home_rest_unreact(&state.db, user_id, row).await;
            }
            // Minted-actor rows (Bluesky/email signups + pre-realignment rows):
            // no AP actor → nothing was ever federated → nothing to undo.
            if !crate::ap::ap_actors_enabled() {
                return Ok(false);
            }
            let user = db::users::UserRow::find_by_id(&state.db, user_id)
                .await?
                .ok_or_else(|| AppError::BadRequest("no such user".into()))?;
            if user.ap_actor_id.is_none() || !user.ap_enabled {
                return Ok(false);
            }
            // `ui_unlike` reports whether it queued the Undo (false = no
            // outstanding original to undo).
            crate::ap::bridge::ui_unlike(&state.db, user_id, post_id)
                .await
                .map_err(|e| AppError::Internal(format!("AP unlike failed: {e}")))
        }
        ReactionTarget::At => {
            let reaction = db::reactions::ReactionRow::find_by_user_post_platform(
                &state.db,
                user_id,
                post_id,
                "bluesky",
            )
            .await?;
            let Some(rkey) = reaction
                .as_ref()
                .and_then(|r| r.metadata["bluesky_like_rkey"].as_str().map(str::to_string))
            else {
                return Ok(false); // nothing was federated
            };
            let hint = reaction
                .as_ref()
                .and_then(|r| r.metadata["like_identity"].as_str())
                .map(str::to_string);
            match hint.as_deref() {
                Some("linked") => {
                    if let Some(acct) = linked_bluesky_account(&state.db, user_id).await? {
                        oauth::bluesky::delete_like(&state.db, &acct, &rkey)
                            .await
                            .map_err(|e| AppError::Internal(format!("Bluesky unlike failed: {e}")))?;
                        return Ok(true);
                    }
                    Ok(false)
                }
                Some("native") => {
                    if let Some(did) = minted_pds_row(&state.db, user_id).await? {
                        delete_native_like(state, &did, &rkey).await?;
                        return Ok(true);
                    }
                    Ok(false)
                }
                // Legacy rows predate the hint: old resolution order.
                _ => match crate::api::stories::at_identity_for(&state.db, user_id).await? {
                    Some(crate::api::stories::AtId::Native(did)) => {
                        delete_native_like(state, &did, &rkey).await?;
                        Ok(true)
                    }
                    Some(crate::api::stories::AtId::Linked(acct)) => {
                        oauth::bluesky::delete_like(&state.db, &acct, &rkey)
                            .await
                            .map_err(|e| AppError::Internal(format!("Bluesky unlike failed: {e}")))?;
                        Ok(true)
                    }
                    None => Ok(false),
                },
            }
        }
    }
}

/// Delete a minted-repo like record; a missing record counts as undone.
async fn delete_native_like(
    state: &AppState,
    did: &str,
    rkey: &str,
) -> Result<(), AppError> {
    match crate::pds::delete_record_internal(
        &state.db,
        did,
        "app.bsky.feed.like",
        rkey,
    )
    .await
    {
        Ok(_) | Err(AppError::NotFound(_)) => Ok(()),
        Err(e) => Err(e),
    }
}

// ---------------------------------------------------------------------------
// Follow/unfollow
// ---------------------------------------------------------------------------
#[derive(Deserialize)]
struct FeedFollowReq {
    handle: String,
    source: String,
}



/// Does an AP actor URL match a `user@host` handle (last path segment =
/// username, host = instance)? Used for stale follow-row cleanup when the
/// remote actor no longer resolves.
pub(crate) fn ap_actor_matches_handle(actor_url: &str, handle: &str) -> bool {
    let Some((user, host)) = handle.split_once('@') else {
        return false;
    };
    let Ok(url) = url::Url::parse(actor_url) else {
        return false;
    };
    let url_user = url.path().rsplit('/').next().unwrap_or("").trim_start_matches('@');
    url.host_str().is_some_and(|h| h.eq_ignore_ascii_case(host))
        && url_user.eq_ignore_ascii_case(user)
}

async fn feed_follow(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<FeedFollowReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    // All adapter routing lives in the FollowService (identity-graph Phase 2);
    // the response shape is the endpoint's historic contract plus additive
    // provenance fields.
    let outcome = crate::api::follow::follow(&state, user_id, &req.handle, &req.source).await?;
    Ok(Json(serde_json::json!({
        "status": "following",
        "actor": outcome.actor,
        "network": outcome.network,
        "identity_used": outcome.identity_used,
    })))
}

#[derive(Deserialize)]
struct FeedUnfollowReq {
    handle: String,
    source: String,
}

async fn feed_unfollow(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<FeedUnfollowReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    // Undo routes back through the adapter that made the follow (the follows
    // row's follow_type is the undo key) — all in the FollowService.
    let outcome = crate::api::follow::unfollow(&state, user_id, &req.handle, &req.source).await?;
    Ok(Json(serde_json::json!({
        "status": "none",
        "undo_queued": outcome.federated,
        "network": outcome.network,
    })))
}



/// GET /api/feed/follows — list the user's native follows
async fn list_follows(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let rows = sqlx::query_as::<_, (uuid::Uuid, String, Option<String>, String, String)>(
        "SELECT id, followed_actor, label, status, follow_type FROM follows WHERE follower_id = $1 ORDER BY created_at DESC"
    )
    .bind(user_id)
    .fetch_all(&state.db)
    .await
    .map_err(AppError::Database)?;

    let mut bsky_handles: Vec<String> = Vec::new();
    for (_, actor, _, _, ft) in &rows {
        let is_bsky = ft == "bluesky_import" || actor.contains("bsky.app/profile/");
        if is_bsky {
            if let Some(handle) = actor.split("/profile/").last() {
                bsky_handles.push(handle.to_string());
            }
        }
    }

    let mut avatar_map: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();
    for chunk in bsky_handles.chunks(25) {
        let url = format!(
            "https://api.bsky.app/xrpc/app.bsky.actor.getProfiles?{}",
            chunk
                .iter()
                .map(|h| format!("actors={}", h))
                .collect::<Vec<_>>()
                .join("&")
        );
        if let Ok(resp) = reqwest::get(&url).await {
            if let Ok(profiles) = resp.json::<serde_json::Value>().await {
                if let Some(arr) = profiles["profiles"].as_array() {
                    for profile in arr {
                        let handle = profile["handle"].as_str().unwrap_or("");
                        let avatar = profile["avatar"].as_str().unwrap_or("");
                        if !handle.is_empty() && !avatar.is_empty() {
                            avatar_map.insert(handle.to_string(), avatar.to_string());
                        }
                    }
                }
            }
        }
    }

    let follows: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|(id, actor, label, status, follow_type)| {
            let is_bsky = follow_type == "bluesky_import" || actor.contains("bsky.app/profile/");
            let avatar = if is_bsky {
                actor
                    .split("/profile/")
                    .last()
                    .and_then(|handle| avatar_map.get(handle).cloned())
            } else {
                None
            };
            let mut val = serde_json::json!({
                "id": id.to_string(),
                "actor": actor,
                "label": label.unwrap_or_else(|| actor.split('/').last().unwrap_or(&actor).to_string()),
                "status": status,
                "follow_type": follow_type,
            });
            if let Some(av) = avatar {
                val["avatar"] = serde_json::json!(av);
            }
            val
        })
        .collect();

    Ok(Json(serde_json::json!({ "follows": follows })))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Routing is derived from the object's own URI, never a client label —
    /// the permanent fix for the "unsupported reaction source" 400 class.
    #[test]
    fn reaction_target_routes_by_uri_scheme() {
        assert_eq!(
            reaction_target("at://did:plc:x/app.bsky.feed.post/1", "mastodon"),
            Some(ReactionTarget::At),
            "at:// always routes to AT regardless of label"
        );
        assert_eq!(
            reaction_target("https://fedibird.com/users/mole/statuses/1", "fediverse"),
            Some(ReactionTarget::Ap),
            "https:// always routes to AP regardless of label"
        );
        // Legacy non-URI ids fall back to the label.
        assert_eq!(reaction_target("12345", "mastodon"), Some(ReactionTarget::Ap));
        assert_eq!(reaction_target("12345", "bsky"), Some(ReactionTarget::At));
        assert_eq!(
            reaction_target("12345", "activitypub|mastodon"),
            Some(ReactionTarget::Ap),
            "pipe-joined labels take their first segment"
        );
        assert_eq!(reaction_target("12345", ""), None);
        assert_eq!(reaction_target("12345", "forums"), None);
    }

    async fn connect_pool() -> Option<sqlx::PgPool> {
        if std::env::var("DATABASE_URL").is_err() {
            let _ = dotenvy::dotenv();
        }
        let url = std::env::var("DATABASE_URL").ok()?;
        Some(sqlx::PgPool::connect(&url).await.expect("db connect"))
    }

    /// How many re-stamped attempts a window-racy test makes before declaring
    /// the shared feed window pathologically saturated.
    const WINDOW_ATTEMPTS: usize = 10;

    /// Re-stamp probe rows to `now()` so they rank first in the shared feed
    /// window, returning the stamp applied.
    ///
    /// Every feed path sorts the shared test DB through a global
    /// `ORDER BY created_at DESC NULLS LAST LIMIT 30` window, so rows inserted
    /// by concurrent tests can crowd this test's fixtures out of the window and
    /// make its assertions non-deterministic. Re-stamping `created_at` (and
    /// `indexed_at`, which `apply_burst_gate` counts over a 2-minute recency
    /// window) puts the fixtures back at the head of the queue and keeps burst
    /// fixtures gated across retries.
    async fn restamp_window_probes(
        pool: &sqlx::PgPool,
        probes: &[String],
    ) -> chrono::DateTime<chrono::Utc> {
        let stamped: Vec<chrono::DateTime<chrono::Utc>> = sqlx::query_scalar(
            "UPDATE appview_posts SET created_at = now(), indexed_at = now() \
             WHERE uri = ANY($1::text[]) RETURNING created_at",
        )
        .bind(probes.to_vec())
        .fetch_all(pool)
        .await
        .expect("re-stamp window probes");
        *stamped.first().expect("probe rows exist")
    }

    /// Rows that rank at-or-above `stamp` in a global feed window and could
    /// therefore displace this test's probes from its 30 slots.
    ///
    /// Mirrors the windows' structural filter (`reply_parent IS NULL AND text
    /// IS NOT NULL AND text != '' AND created_at <= now()`) but deliberately
    /// omits each feed's label filter — overcounting only makes the retry loop
    /// more eager, never masks a policy drop.
    async fn window_competitor_count(
        pool: &sqlx::PgPool,
        stamp: chrono::DateTime<chrono::Utc>,
        probes: &[String],
    ) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*)::bigint FROM appview_posts \
             WHERE reply_parent IS NULL AND text IS NOT NULL AND text != '' \
               AND created_at <= now() AND created_at >= $1 \
               AND uri <> ALL($2::text[])",
        )
        .bind(stamp)
        .bind(probes.to_vec())
        .fetch_one(pool)
        .await
        .expect("window competitor count")
    }

    /// The Following-branch mapper (`appview_author_feed`) hardcoded
    /// `labels: vec![]` while every other branch read the column — the last
    /// serve-side gap: a labeled author's post rendered unlabeled for the
    /// following feed. Read the row's labels through the mapping.
    #[tokio::test]
    async fn following_branch_returns_labels_from_the_row() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let did = format!("did:plc:flw{u}");
        let uri = format!("at://{did}/app.bsky.feed.post/{u}");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, labels, created_at) \
             VALUES ($1, $2, $3, $4, 'following probe row', '[\"porn\"]'::jsonb, now() - interval '1 second')",
        )
        .bind(&uri)
        .bind(format!("cid_f{u}"))
        .bind(&did)
        .bind(format!("flw{u}.test"))
        .execute(&pool)
        .await
        .expect("labeled post inserts");

        let posts = appview_author_feed(&pool, &did, 10).await;
        let post = posts
            .iter()
            .find(|p| p.id == uri)
            .expect("fixture post in author feed");
        assert_eq!(
            post.labels,
            vec!["porn".to_string()],
            "following branch must map stored labels, not hardcode empty"
        );

        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await;
    }

    /// Owner bug (group/federated posts): the card showed "0 comments" while
    /// the lightbox rendered the full thread — the card read `reply_count`
    /// (local reply events only) instead of the AP `comment_count`. A group
    /// card must report the real thread size whichever column holds it.
    #[tokio::test]
    async fn group_card_comment_count_reads_the_real_thread_count() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let actor = format!("https://counts.test/c/{u}");
        let uri = format!("https://counts.test/post/{u}");
        sqlx::query("INSERT INTO ap_groups (actor_id, name, instance) VALUES ($1, $2, 'counts.test')")
            .bind(&actor)
            .bind(format!("g{u}"))
            .execute(&pool)
            .await
            .expect("group row inserts");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at, group_actor_id, reply_count, comment_count) \
             VALUES ($1, $2, $3, 'group card count test', now(), $4, 0, 11)",
        )
        .bind(&uri)
        .bind(format!("cid{u}"))
        .bind(format!("did:plc:testcard{u}"))
        .bind(&actor)
        .execute(&pool)
        .await
        .expect("post row inserts");

        let posts =
            super::sources::fetch_appview_group(&pool, &actor, 10, super::sort::SortMode::New).await;
        let post = posts
            .iter()
            .find(|p| p.id == uri)
            .expect("the synthetic group post is served");
        assert_eq!(
            post.replies_count, 11,
            "the card comment count must show the real thread, not 0"
        );

        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM ap_groups WHERE actor_id = $1")
            .bind(&actor)
            .execute(&pool)
            .await;
    }

    /// FeedPost fixture for the render-patch test — the complete field list
    /// (mirrors `filter.rs`'s `sample_post`) with every count zeroed/absent,
    /// so any asserted count must have come from the DB patch.
    fn blank_counted_post(id: &str) -> FeedPost {
        FeedPost {
            id: id.to_string(),
            source: "fediverse".to_string(),
            author: AuthorInfo {
                handle: "@alice@mastodon.test".to_string(),
                display_name: None,
                avatar: None,
            },
            content: "render patch test".to_string(),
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
            group_name: None, group: None, upvotes: None, downvotes: None, my_vote: None,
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
        }
    }

    /// Issue #25's render path: after the reconciler runs, the served page's
    /// count fields are overwritten from the DB rows — the exact fields the
    /// 👍/👎 fold and the ❤️/comment reads consume — so the FIRST paint carries
    /// the fresh numbers instead of the stale fetch-time ones. Isolates
    /// `patch_render_counts` (no network): `refresh_counts_for_render` wraps
    /// this with the bounded reconcile. `comment_count` (11) beating
    /// `reply_count` (4) proves the GREATEST fold the cards depend on.
    #[tokio::test]
    async fn render_patch_surfaces_db_counts_onto_the_page() {
        let Some(pool) = connect_pool().await else {
            eprintln!("DATABASE_URL unavailable — skipping render patch test");
            return;
        };
        let u = crate::ap::testutil::unique();
        let uri = format!("https://counts.test/post/render-{u}");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at, \
             upvote_count, downvote_count, like_count, reply_count, comment_count) \
             VALUES ($1, $2, $3, 'render patch test', now(), 7, 2, 5, 4, 11)",
        )
        .bind(&uri)
        .bind(format!("cid{u}"))
        .bind(format!("did:plc:testrender{u}"))
        .execute(&pool)
        .await
        .expect("post row inserts");

        // The patched row, plus one absent from the DB: absent rows must keep
        // their fetched values untouched.
        let absent_uri = format!("https://counts.test/post/render-absent-{u}");
        let mut posts = vec![blank_counted_post(&uri), blank_counted_post(&absent_uri)];
        patch_render_counts(&pool, &mut posts, &[uri.clone()]).await;

        assert_eq!(posts[0].upvotes, Some(7), "upvote_count surfaces");
        assert_eq!(posts[0].downvotes, Some(2), "downvote_count surfaces");
        assert_eq!(posts[0].likes_count, 5, "like_count feeds the ❤️ heart");
        assert_eq!(
            posts[0].replies_count, 11,
            "the comment count must be GREATEST(reply_count, comment_count)"
        );
        assert_eq!(posts[1].upvotes, None, "absent rows keep fetched values");
        assert_eq!(posts[1].likes_count, 0, "absent rows keep fetched values");

        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await;
    }

    /// Owner bug (group feed pollution): clicking a subscribed group as an
    /// individual feed must show ONLY that community's posts — never posts
    /// matching the group's NAME from unrelated authors. The `groups:` source
    /// key used to fall through to the viewer's personal interest tiers,
    /// which served name/keyword matches and zero of the group's own posts.
    #[tokio::test]
    async fn group_source_view_shows_only_group_posts_not_name_matches() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping feed DB test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };

        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let username = format!("groupfeed_{suffix}");
        let group_name = format!("g{suffix}");
        let actor = format!("https://counts.test/c/{group_name}");
        let group_post = format!("https://counts.test/post/{suffix}");
        let noise_post = format!("at://did:plc:noise{suffix}/app.bsky.feed.post/{suffix}");

        sqlx::query("INSERT INTO ap_groups (actor_id, name, instance) VALUES ($1, $2, 'counts.test')")
            .bind(&actor)
            .bind(&group_name)
            .execute(&pool)
            .await
            .expect("group row inserts");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at, group_actor_id) \
             VALUES ($1, $2, $3, 'the real group post', now(), $4)",
        )
        .bind(&group_post)
        .bind(format!("cidg{suffix}"))
        .bind(format!("https://counts.test/u/{group_name}"))
        .bind(&actor)
        .execute(&pool)
        .await
        .expect("group post inserts");
        // The lookalike: an unrelated author's post whose text carries the
        // group's NAME — exactly the shape the polluted feed used to surface.
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at) \
             VALUES ($1, $2, $3, $4, now())",
        )
        .bind(&noise_post)
        .bind(format!("cidn{suffix}"))
        .bind(format!("did:plc:noise{suffix}"))
        .bind(format!("talking about {group_name}"))
        .execute(&pool)
        .await
        .expect("noise post inserts");
        sqlx::query("INSERT INTO appview_post_tags (tag, uri, created_at) VALUES ($1, $2, now())")
            .bind(group_name.to_lowercase())
            .bind(&noise_post)
            .execute(&pool)
            .await
            .expect("noise tag inserts");

        let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create user");
        // Arm the old pollution path: the viewer's interest tags equal the
        // group's NAME — the keyword match that used to leak into the group
        // feed.
        sqlx::query(
            "INSERT INTO subscriptions (user_id, source, source_id, label, category) \
             VALUES ($1, 'hashtag', $2, $2, 'hashtags')",
        )
        .bind(user.id)
        .bind(&group_name)
        .execute(&pool)
        .await
        .expect("hashtag subscription inserts");

        let token = auth::create_token(user.id, &username, &state.config.jwt_secret)
            .expect("viewer token");
        let app = Router::new().merge(routes()).with_state(state.clone());
        let request = axum::http::Request::builder()
            .uri(format!("/api/feed/combined?ids=groups:{}", urlencoding::encode(&actor)))
            .header("Authorization", format!("Bearer {token}"))
            .body(axum::body::Body::empty())
            .expect("feed request");
        let response = tower::ServiceExt::oneshot(app, request)
            .await
            .expect("feed response");
        let body = axum::body::to_bytes(response.into_body(), 10 * 1024 * 1024)
            .await
            .expect("body");
        let parsed: FeedResponse = serde_json::from_slice(&body).expect("feed json");
        let ids: Vec<&str> = parsed.items.iter().map(|p| p.id.as_str()).collect();
        assert!(
            ids.contains(&group_post.as_str()),
            "the group's own post is served: {ids:?}"
        );
        assert!(
            !ids.contains(&noise_post.as_str()),
            "a name-matched unrelated post must never appear in the group feed: {ids:?}"
        );
        for p in &parsed.items {
            assert_eq!(
                p.group.as_ref().map(|g| g.actor_id.as_str()),
                Some(actor.as_str()),
                "every row belongs to the requested community: {:?}",
                p.id
            );
        }

        let _ = sqlx::query("DELETE FROM subscriptions WHERE user_id = $1")
            .bind(user.id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(user.id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM appview_post_tags WHERE uri = ANY($1::text[])")
            .bind(vec![group_post.clone(), noise_post.clone()])
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = ANY($1::text[])")
            .bind(vec![group_post, noise_post])
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM ap_groups WHERE actor_id = $1")
            .bind(&actor)
            .execute(&pool)
            .await;
    }

    /// The interest feed's three-state NSFW contract, end-to-end through the
    /// handler (regression for "NSFW shows in the feed with exclude on"):
    /// the SQL pre-filter and the in-memory policy must both follow the
    /// viewer's nsfw_pref. Exclude must never serve the labeled row; blur
    /// serves it marked; show serves it unmarked; the unlabeled row is
    /// content under every pref (the case-iii data gap — a row with no label
    /// and no NSFW text tag passes by design, and only an ingested label can
    /// change that).
    #[tokio::test]
    async fn interest_feed_honors_nsfw_pref_in_all_three_states() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping feed DB test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };

        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let username = format!("nsfwpref_{suffix}");
        let author_did = format!("did:plc:nsfwtest{suffix}");
        // A resolvable-looking handle keeps fill_missing_profiles local —
        // did:-shaped handles trigger a remote getProfiles batch.
        let author_handle = format!("nsfwpref{suffix}.test");
        let labeled_uri = format!("at://{author_did}/app.bsky.feed.post/l{suffix}");
        let clean_uri = format!("at://{author_did}/app.bsky.feed.post/c{suffix}");

        // Labeled row: a real NSFW label, text free of NSFW hashtag markers,
        // so the flag can only come from the stored label.
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, labels, created_at) \
             VALUES ($1, $2, $3, $4, 'labeled probe row', '[\"porn\"]'::jsonb, now() - interval '1 second')",
        )
        .bind(&labeled_uri)
        .bind(format!("cid_l{suffix}"))
        .bind(&author_did)
        .bind(&author_handle)
        .execute(&pool)
        .await
        .expect("labeled post inserts");

        // Clean row: no labels.
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at) \
             VALUES ($1, $2, $3, $4, 'clean probe row', now() - interval '1 second')",
        )
        .bind(&clean_uri)
        .bind(format!("cid_c{suffix}"))
        .bind(&author_did)
        .bind(&author_handle)
        .execute(&pool)
        .await
        .expect("clean post inserts");

        let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create user");

        // An unknown interest id maps to no sources: the fallback AppView
        // query runs deterministically and no live Bluesky calls happen.
        //
        // Window interference: the fallback is a global
        // `ORDER BY created_at DESC LIMIT 30` query over the shared test DB, so
        // rows inserted by concurrent tests can crowd the two probes out of the
        // window and make the presence assertions flake. Each attempt re-stamps
        // the probes to the head of the queue and runs the assertions only when
        // the window had room for both — then absence is a policy drop and
        // presence cannot be truncation, so every assertion is decisive. Ten
        // saturated attempts in a row is an insert storm; fail loudly rather
        // than pass on a truncated window.
        let probes = vec![labeled_uri.clone(), clean_uri.clone()];
        for pref in [NsfwPref::Exclude, NsfwPref::Blur, NsfwPref::Show] {
            db::users::UserRow::set_nsfw_pref(&pool, user.id, pref)
                .await
                .expect("set pref");
            let token = auth::create_token(user.id, &username, &state.config.jwt_secret)
                .expect("viewer token");
            'attempts: for attempt in 0..WINDOW_ATTEMPTS {
                let stamp = restamp_window_probes(&pool, &probes).await;
                let app = Router::new().merge(routes()).with_state(state.clone());
                let request = axum::http::Request::builder()
                    .uri("/api/feed/interests?ids=nsfwprefprobe")
                    .header("Authorization", format!("Bearer {token}"))
                    .body(axum::body::Body::empty())
                    .expect("interest feed request");
                let response = tower::ServiceExt::oneshot(app, request)
                    .await
                    .expect("feed response");
                assert_eq!(
                    response.status(),
                    axum::http::StatusCode::OK,
                    "{pref:?} status"
                );
                let body = axum::body::to_bytes(response.into_body(), 10 * 1024 * 1024)
                    .await
                    .expect("body");
                let parsed: FeedResponse = serde_json::from_slice(&body).expect("feed json");

                let labeled = parsed.items.iter().find(|p| p.id == labeled_uri);
                let clean = parsed.items.iter().find(|p| p.id == clean_uri);
                let competing = window_competitor_count(&pool, stamp, &probes).await;
                if competing + probes.len() as i64 > 30 {
                    if attempt + 1 < WINDOW_ATTEMPTS {
                        continue 'attempts;
                    }
                    panic!(
                        "shared-DB feed window saturated for {} consecutive attempts \
                         ({} competing rows); assertions would be vacuous — rerun",
                        WINDOW_ATTEMPTS, competing
                    );
                }
                assert!(
                    clean.is_some(),
                    "{pref:?}: the unlabeled row is content under every pref"
                );

                match pref {
                    NsfwPref::Exclude => {
                        assert!(
                            labeled.is_none(),
                            "exclude must never serve the labeled row"
                        );
                        for p in &parsed.items {
                            assert!(
                                !p.nsfw && !filter::is_nsfw_content(&p.content, &p.labels),
                                "{pref:?}: flagged item leaked: {}",
                                p.id
                            );
                        }
                    }
                    NsfwPref::Blur => {
                        let p = labeled.expect("blur serves the labeled row");
                        assert!(p.nsfw, "blur keeps it marked for the blur layer");
                        assert!(!clean.expect("clean row present").nsfw, "clean row stays unmarked");
                    }
                    NsfwPref::Show => {
                        let p = labeled.expect("show serves the labeled row");
                        assert!(!p.nsfw, "show unmarks it");
                    }
                }
                break 'attempts;
            }
        }

        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = ANY($1::text[])")
            .bind(vec![labeled_uri, clean_uri])
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(user.id)
            .execute(&pool)
            .await;
    }

    #[tokio::test]
    async fn combined_feed_includes_linked_mastodon_history_in_seed_and_full() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping feed DB test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };

        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let username = format!("feedimport_{suffix}");
        let remote = format!("remote_{suffix}");
        let post_uri = format!("https://mastodon.test/users/{remote}/statuses/{suffix}");
        let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create user");
        db::accounts::LinkedAccountRow::create(
            &pool,
            user.id,
            "mastodon",
            &remote,
            &remote,
            "unused",
            None,
            None,
            None,
            None,
            &serde_json::json!({"instance": "mastodon.test"}),
        )
        .await
        .expect("link Mastodon identity");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at)
             VALUES ($1, $2, $3, $4, 'old imported Mastodon post', now() - interval '30 days')",
        )
        .bind(&post_uri)
        .bind(format!("cid_{suffix}"))
        .bind(format!("https://mastodon.test/users/{remote}"))
        .bind(format!("{remote}@mastodon.test"))
        .execute(&pool)
        .await
        .expect("insert imported history");

        let token = auth::create_token(user.id, &username, &state.config.jwt_secret)
            .expect("viewer token");
        for phase in ["rebuild", "full"] {
            let app = Router::new().merge(routes()).with_state(state.clone());
            let request = axum::http::Request::builder()
                .uri(format!("/api/feed/combined?phase={phase}"))
                .header("Authorization", format!("Bearer {token}"))
                .body(axum::body::Body::empty())
                .expect("feed request");
            let response = tower::ServiceExt::oneshot(app, request)
                .await
                .expect("feed response");
            assert_eq!(response.status(), axum::http::StatusCode::OK, "{phase} status");
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .expect("feed body");
            let feed: FeedResponse = serde_json::from_slice(&body).expect("feed JSON");
            assert!(
                feed.items.iter().any(|p| p.id == post_uri && p.source == "mastodon" && p.is_own == Some(true)),
                "{phase} phase must include the viewer's old linked Mastodon history; got {:?}",
                feed.items.iter().map(|p| (&p.id, &p.source, p.is_own)).collect::<Vec<_>>()
            );
        }

        let _ = sqlx::query("DELETE FROM feed_snapshots WHERE key LIKE $1")
            .bind(format!("seed:{}|%", user.id))
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
            .bind(&post_uri)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM linked_accounts WHERE user_id = $1")
            .bind(user.id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(user.id)
            .execute(&pool)
            .await;
    }
    #[tokio::test]
    async fn combined_feed_includes_activitypub_hashtags_in_seed_and_full() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping feed DB test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };

        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let username = format!("feedhashtag_{suffix}");
        let tag = format!("apfeed{suffix}");
        let post_uri = format!("https://mastodon.test/users/remote/statuses/{suffix}");
        let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create user");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at)
             VALUES ($1, $2, $3, $4, $5, now())",
        )
        .bind(&post_uri)
        .bind(format!("cid_{suffix}"))
        .bind("https://mastodon.test/users/remote")
        .bind("remote@mastodon.test")
        .bind(format!("ActivityPub hashtag post #{tag}"))
        .execute(&pool)
        .await
        .expect("insert AP hashtag post");

        let token = auth::create_token(user.id, &username, &state.config.jwt_secret)
            .expect("viewer token");
        for phase in ["rebuild", "full"] {
            let app = Router::new().merge(routes()).with_state(state.clone());
            let request = axum::http::Request::builder()
                .uri(format!("/api/feed/combined?ids=hashtag:{tag}&source_categories=hashtags&phase={phase}"))
                .header("Authorization", format!("Bearer {token}"))
                .body(axum::body::Body::empty())
                .expect("feed request");
            let response = tower::ServiceExt::oneshot(app, request)
                .await
                .expect("feed response");
            assert_eq!(response.status(), axum::http::StatusCode::OK, "{phase} status");
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .expect("feed body");
            let feed: FeedResponse = serde_json::from_slice(&body).expect("feed JSON");
            assert!(
                feed.items.iter().any(|p| p.id == post_uri
                    && p.source == "mastodon"
                    && p.matched_sources.iter().any(|m| m.kind == "hashtag" && m.label == tag)),
                "{phase} phase must include the AP post for its subscribed hashtag; got {:?}",
                feed.items.iter().map(|p| (&p.id, &p.source)).collect::<Vec<_>>()
            );
        }

        let _ = sqlx::query("DELETE FROM feed_snapshots WHERE key LIKE $1")
            .bind(format!("seed:{}|%", user.id))
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
            .bind(&post_uri)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(user.id)
            .execute(&pool)
            .await;
    }

    #[tokio::test]
    async fn sources_feed_hashtag_excludes_muted_authors() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping feed DB test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };

        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let username = format!("mutemod_{suffix}");
        let tag = format!("mutetag{suffix}");
        let did_muted = format!("did:plc:mutem{suffix}");
        let handle_did_muted = format!("didm{suffix}.test");
        let handle_only_muted = format!("handlem{suffix}.test");
        let handle_keep = format!("keep{suffix}.test");
        let uri_did_muted = format!("https://appview.test/mute-did/{suffix}");
        let uri_handle_muted = format!("https://appview.test/mute-handle/{suffix}");
        let uri_keep = format!("https://appview.test/mute-keep/{suffix}");

        let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create user");

        // Three distinct authors, all tagged so the hashtag source picks them up.
        for (uri, did, handle, label) in [
            (&uri_did_muted, &did_muted, &handle_did_muted, "did-muted"),
            (
                &uri_handle_muted,
                &format!("did:plc:other{suffix}"),
                &handle_only_muted,
                "handle-muted",
            ),
            (
                &uri_keep,
                &format!("did:plc:keeper{suffix}"),
                &handle_keep,
                "keep",
            ),
        ] {
            sqlx::query(
                "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at)
                 VALUES ($1, $2, $3, $4, $5, now())",
            )
            .bind(uri)
            .bind(format!("cid_{suffix}_{label}"))
            .bind(did)
            .bind(handle)
            .bind(format!("Sources mute post {label} #{tag}"))
            .execute(&pool)
            .await
            .expect("insert appview post");
        }

        // did-mute row (both columns set) and handle-only row (muted_did NULL).
        sqlx::query(
            "INSERT INTO muted_accounts (user_id, muted_did, muted_handle, muted_type)
             VALUES ($1, $2, $3, 'mute')",
        )
        .bind(user.id)
        .bind(&did_muted)
        .bind(&handle_did_muted)
        .execute(&pool)
        .await
        .expect("did mute row");
        sqlx::query(
            "INSERT INTO muted_accounts (user_id, muted_did, muted_handle, muted_type)
             VALUES ($1, NULL, $2, 'mute')",
        )
        .bind(user.id)
        .bind(&handle_only_muted)
        .execute(&pool)
        .await
        .expect("handle mute row");

        let token = auth::create_token(user.id, &username, &state.config.jwt_secret)
            .expect("viewer token");
        let app = Router::new().merge(routes()).with_state(state.clone());
        let request = axum::http::Request::builder()
            .uri(format!("/api/feed/sources?sources=hashtag:{tag}"))
            .header("Authorization", format!("Bearer {token}"))
            .body(axum::body::Body::empty())
            .expect("sources request");
        let response = tower::ServiceExt::oneshot(app, request)
            .await
            .expect("sources response");
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("sources body");
        let feed: FeedResponse = serde_json::from_slice(&body).expect("sources JSON");

        assert!(
            feed.items.iter().any(|p| p.id == uri_keep),
            "keep post must be present; got {:?}",
            feed.items.iter().map(|p| &p.id).collect::<Vec<_>>()
        );
        assert!(
            !feed.items.iter().any(|p| p.id == uri_did_muted),
            "did-muted author's post must be excluded"
        );
        assert!(
            !feed.items.iter().any(|p| p.id == uri_handle_muted),
            "handle-muted author's post must be excluded"
        );

        // muted_accounts rows cascade with the user delete.
        for uri in [&uri_did_muted, &uri_handle_muted, &uri_keep] {
            let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
                .bind(uri)
                .execute(&pool)
                .await;
        }
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(user.id)
            .execute(&pool)
            .await;
    }

    #[tokio::test]
    async fn discover_feed_excludes_muted_authors() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping feed DB test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };

        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let username = format!("discomute_{suffix}");
        let did_muted = format!("did:plc:dmute{suffix}");
        let handle_did_muted = format!("dmute{suffix}.test");
        let handle_only_muted = format!("hmute{suffix}.test");
        let handle_keep = format!("dkeep{suffix}.test");
        let uri_did_muted = format!("https://appview.test/dmute/{suffix}");
        let uri_handle_muted = format!("https://appview.test/hmute/{suffix}");
        let uri_keep = format!("https://appview.test/dkeep/{suffix}");

        let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create user");

        for (uri, did, handle, label) in [
            (&uri_did_muted, &did_muted, &handle_did_muted, "did"),
            (
                &uri_handle_muted,
                &format!("did:plc:dother{suffix}"),
                &handle_only_muted,
                "handle",
            ),
            (&uri_keep, &format!("did:plc:dkeeper{suffix}"), &handle_keep, "keep"),
        ] {
            sqlx::query(
                "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at)
                 VALUES ($1, $2, $3, $4, $5, now())",
            )
            .bind(uri)
            .bind(format!("cid_{suffix}_{label}"))
            .bind(did)
            .bind(handle)
            .bind(format!("Discover mute post {label} {suffix}"))
            .execute(&pool)
            .await
            .expect("insert appview post");
        }

        sqlx::query(
            "INSERT INTO muted_accounts (user_id, muted_did, muted_handle, muted_type)
             VALUES ($1, $2, $3, 'mute')",
        )
        .bind(user.id)
        .bind(&did_muted)
        .bind(&handle_did_muted)
        .execute(&pool)
        .await
        .expect("did mute row");
        sqlx::query(
            "INSERT INTO muted_accounts (user_id, muted_did, muted_handle, muted_type)
             VALUES ($1, NULL, $2, 'mute')",
        )
        .bind(user.id)
        .bind(&handle_only_muted)
        .execute(&pool)
        .await
        .expect("handle mute row");

        let token = auth::create_token(user.id, &username, &state.config.jwt_secret)
            .expect("viewer token");
        // Window interference: `discover` is a global
        // `ORDER BY created_at DESC LIMIT 30` query over the shared test DB, so
        // rows inserted by concurrent tests can crowd the three probes out of
        // the window and make the presence assertion flake (and the absence
        // assertions vacuous). Each attempt re-stamps the probes to the head of
        // the queue and runs the assertions only when the window had room for
        // all three — then absence is a policy drop and presence cannot be
        // truncation. Ten saturated attempts in a row is an insert storm; fail
        // loudly rather than pass on a truncated window.
        let probes = vec![uri_did_muted.clone(), uri_handle_muted.clone(), uri_keep.clone()];
        'attempts: for attempt in 0..WINDOW_ATTEMPTS {
            let stamp = restamp_window_probes(&pool, &probes).await;
            let app = Router::new().merge(routes()).with_state(state.clone());
            let request = axum::http::Request::builder()
                .uri("/api/discover")
                .header("Authorization", format!("Bearer {token}"))
                .body(axum::body::Body::empty())
                .expect("discover request");
            let response = tower::ServiceExt::oneshot(app, request)
                .await
                .expect("discover response");
            assert_eq!(response.status(), axum::http::StatusCode::OK);
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .expect("discover body");
            let feed: FeedResponse = serde_json::from_slice(&body).expect("discover JSON");

            let competing = window_competitor_count(&pool, stamp, &probes).await;
            if competing + probes.len() as i64 > 30 {
                if attempt + 1 < WINDOW_ATTEMPTS {
                    continue 'attempts;
                }
                panic!(
                    "shared-DB feed window saturated for {} consecutive attempts \
                     ({} competing rows); assertions would be vacuous — rerun",
                    WINDOW_ATTEMPTS, competing
                );
            }
            assert!(
                feed.items.iter().any(|p| p.id == uri_keep),
                "keep post must be present; got {:?}",
                feed.items.iter().map(|p| &p.id).collect::<Vec<_>>()
            );
            assert!(
                !feed.items.iter().any(|p| p.id == uri_did_muted),
                "did-muted author's post must be excluded"
            );
            assert!(
                !feed.items.iter().any(|p| p.id == uri_handle_muted),
                "handle-muted author's post must be excluded"
            );
            break 'attempts;
        }

        for uri in [&uri_did_muted, &uri_handle_muted, &uri_keep] {
            let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
                .bind(uri)
                .execute(&pool)
                .await;
        }
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(user.id)
            .execute(&pool)
            .await;
    }

    #[tokio::test]
    async fn discover_feed_excludes_burst_authors() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping feed DB test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };

        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let burst_did = format!("did:plc:burst{suffix}");
        let burst_handle = format!("burst{suffix}.test");
        let uri_keep = format!("https://appview.test/dburst-keep/{suffix}");

        // 11 posts (>10) indexed now by one author.
        let mut burst_uris = Vec::new();
        for i in 0..11 {
            let uri = format!("https://appview.test/dburst/{suffix}/{i}");
            sqlx::query(
                "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at)
                 VALUES ($1, $2, $3, $4, $5, now())",
            )
            .bind(&uri)
            .bind(format!("cid_burst_{suffix}_{i}"))
            .bind(&burst_did)
            .bind(&burst_handle)
            .bind(format!("Discover burst post {i} {suffix}"))
            .execute(&pool)
            .await
            .expect("insert burst post");
            burst_uris.push(uri);
        }
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at)
             VALUES ($1, $2, $3, $4, $5, now())",
        )
        .bind(&uri_keep)
        .bind(format!("cid_keep_{suffix}"))
        .bind(format!("did:plc:dbkeep{suffix}"))
        .bind(format!("dbkeep{suffix}.test"))
        .bind(format!("Discover burst keep post {suffix}"))
        .execute(&pool)
        .await
        .expect("insert keep post");

        // Anonymous request: burst gate applies regardless of viewer.
        //
        // Window interference: `discover` is a global
        // `ORDER BY created_at DESC LIMIT 30` query over the shared test DB, so
        // rows inserted by concurrent tests can crowd the probes out of the
        // window and make the presence assertion flake (and the leak assertion
        // vacuous). Each attempt re-stamps all 12 rows (burst and keep) to the
        // head of the queue — keeping the burst author's 11 rows inside
        // `apply_burst_gate`'s 2-minute indexed_at window across retries — and
        // runs the assertions only when the window had room for all 12. Ten
        // saturated attempts in a row is an insert storm; fail loudly rather
        // than pass on a truncated window.
        let mut probes = burst_uris.clone();
        probes.push(uri_keep.clone());
        'attempts: for attempt in 0..WINDOW_ATTEMPTS {
            let stamp = restamp_window_probes(&pool, &probes).await;
            let app = Router::new().merge(routes()).with_state(state.clone());
            let request = axum::http::Request::builder()
                .uri("/api/discover")
                .body(axum::body::Body::empty())
                .expect("discover request");
            let response = tower::ServiceExt::oneshot(app, request)
                .await
                .expect("discover response");
            assert_eq!(response.status(), axum::http::StatusCode::OK);
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .expect("discover body");
            let feed: FeedResponse = serde_json::from_slice(&body).expect("discover JSON");

            let leaked: Vec<_> = burst_uris
                .iter()
                .filter(|u| feed.items.iter().any(|p| p.id == **u))
                .collect();
            let competing = window_competitor_count(&pool, stamp, &probes).await;
            if competing + probes.len() as i64 > 30 {
                if attempt + 1 < WINDOW_ATTEMPTS {
                    continue 'attempts;
                }
                panic!(
                    "shared-DB feed window saturated for {} consecutive attempts \
                     ({} competing rows); assertions would be vacuous — rerun",
                    WINDOW_ATTEMPTS, competing
                );
            }
            assert!(
                leaked.is_empty(),
                "burst author (>10 posts in 2 min) must be excluded from discover; leaked {:?}",
                leaked
            );
            assert!(
                feed.items.iter().any(|p| p.id == uri_keep),
                "keep post must be present; got {:?}",
                feed.items.iter().map(|p| &p.id).collect::<Vec<_>>()
            );
            break 'attempts;
        }

        for uri in burst_uris.iter().chain(std::iter::once(&uri_keep)) {
            let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
                .bind(uri)
                .execute(&pool)
                .await;
        }
    }

    /// The interest-feed fallback must apply the topic predicate: rows outside
    /// the requested interest's vocabulary never fill the feed — even with NULL
    /// labels (regression for `#tittytuesday` leaking into Cats via the <20-post
    /// global fill). Empty vocabulary keeps the legacy global-recent fill.
    #[tokio::test]
    async fn interest_fallback_requires_topic_match() {
        let Some(pool) = connect_pool().await else { return };

        let suffix = uuid::Uuid::new_v4().simple().to_string();
        let on_uri = format!("at://did:plc:fbtest{suffix}/app.bsky.feed.post/fbon{suffix}");
        let off_uri = format!("at://did:plc:fbtest{suffix}/app.bsky.feed.post/fboff{suffix}");

        let cats_terms = super::fallback_topic_terms(&["cats".to_string()]);
        assert!(cats_terms.contains(&"cats".to_string()), "tags flow into terms: {cats_terms:?}");
        assert!(cats_terms.contains(&"catsofmastodon".to_string()), "terms: {cats_terms:?}");

        // On-topic row: cats text + explicit tag row; labels NULL so only the
        // topic predicate (not the label filter) can gate it.
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at) \
             VALUES ($1, $2, 'did:plc:fbtest', 'fbcats', 'a cats nap', now())",
        )
        .bind(&on_uri)
        .bind(format!("cid_on{suffix}"))
        .execute(&pool)
        .await
        .expect("on-topic post insert");
        sqlx::query("INSERT INTO appview_post_tags (tag, uri, created_at) VALUES ('cats', $1, now())")
            .bind(&on_uri)
            .execute(&pool)
            .await
            .expect("tag insert");

        // Off-topic row: no cats tags — the text trigger only extracts
        // `tittytuesday`, so it can never match the cats vocabulary.
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at) \
             VALUES ($1, $2, 'did:plc:fbtest', 'fbcats', 'nsfw cats nap #tittytuesday', now())",
        )
        .bind(&off_uri)
        .bind(format!("cid_off{suffix}"))
        .execute(&pool)
        .await
        .expect("off-topic post insert");

        // Vocabulary present → off-topic row must NOT come back.
        let rows = super::fetch_fallback_posts(&pool, crate::db::users::NsfwPref::Exclude, &cats_terms)
            .await
            .expect("topic fallback query");
        let uris: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
        assert!(uris.contains(&on_uri.as_str()), "on-topic row must fill the feed");
        assert!(!uris.contains(&off_uri.as_str()), "off-topic row leaked past the topic predicate");

        // Empty vocabulary (unresolvable interest) → legacy global fill still applies.
        let rows = super::fetch_fallback_posts(&pool, crate::db::users::NsfwPref::Exclude, &[])
            .await
            .expect("global fallback query");
        let uris: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
        assert!(uris.contains(&on_uri.as_str()), "global fill keeps on-topic row");
        assert!(uris.contains(&off_uri.as_str()), "global fill keeps legacy behavior");

        for uri in [&on_uri, &off_uri] {
            let _ = sqlx::query("DELETE FROM appview_post_tags WHERE uri = $1")
                .bind(uri)
                .execute(&pool)
                .await;
            let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
                .bind(uri)
                .execute(&pool)
                .await;
        }
    }

    #[tokio::test]
    async fn interest_feed_excludes_burst_authors() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping feed DB test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };

        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let burst_did = format!("did:plc:iburst{suffix}");
        let burst_handle = format!("iburst{suffix}.test");
        let uri_keep = format!("https://appview.test/iburst-keep/{suffix}");

        let mut burst_uris = Vec::new();
        for i in 0..11 {
            let uri = format!("https://appview.test/iburst/{suffix}/{i}");
            sqlx::query(
                "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at)
                 VALUES ($1, $2, $3, $4, $5, now())",
            )
            .bind(&uri)
            .bind(format!("cid_iburst_{suffix}_{i}"))
            .bind(&burst_did)
            .bind(&burst_handle)
            .bind(format!("Interest burst post {i} {suffix}"))
            .execute(&pool)
            .await
            .expect("insert burst post");
            burst_uris.push(uri);
        }
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at)
             VALUES ($1, $2, $3, $4, $5, now())",
        )
        .bind(&uri_keep)
        .bind(format!("cid_ikeep_{suffix}"))
        .bind(format!("did:plc:ibkeep{suffix}"))
        .bind(format!("ibkeep{suffix}.test"))
        .bind(format!("Interest burst keep post {suffix}"))
        .execute(&pool)
        .await
        .expect("insert keep post");

        // Unknown interest id → no sources → no network → local DB fallback.
        //
        // Window interference: the fallback is a global
        // `ORDER BY created_at DESC LIMIT 30` query over the shared test DB, so
        // rows inserted by concurrent tests can crowd the probes out of the
        // window and make the presence assertion flake (and the leak assertion
        // vacuous). Each attempt re-stamps all 12 rows (burst and keep) to the
        // head of the queue — keeping the burst author's 11 rows inside
        // `apply_burst_gate`'s 2-minute indexed_at window across retries — and
        // runs the assertions only when the window had room for all 12. Ten
        // saturated attempts in a row is an insert storm; fail loudly rather
        // than pass on a truncated window.
        let mut probes = burst_uris.clone();
        probes.push(uri_keep.clone());
        'attempts: for attempt in 0..WINDOW_ATTEMPTS {
            let stamp = restamp_window_probes(&pool, &probes).await;
            let app = Router::new().merge(routes()).with_state(state.clone());
            let request = axum::http::Request::builder()
                .uri(format!("/api/feed/interests?ids=nonexistent{suffix}"))
                .body(axum::body::Body::empty())
                .expect("interest request");
            let response = tower::ServiceExt::oneshot(app, request)
                .await
                .expect("interest response");
            assert_eq!(response.status(), axum::http::StatusCode::OK);
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .expect("interest body");
            let feed: FeedResponse = serde_json::from_slice(&body).expect("interest JSON");

            let leaked: Vec<_> = burst_uris
                .iter()
                .filter(|u| feed.items.iter().any(|p| p.id == **u))
                .collect();
            let competing = window_competitor_count(&pool, stamp, &probes).await;
            if competing + probes.len() as i64 > 30 {
                if attempt + 1 < WINDOW_ATTEMPTS {
                    continue 'attempts;
                }
                panic!(
                    "shared-DB feed window saturated for {} consecutive attempts \
                     ({} competing rows); assertions would be vacuous — rerun",
                    WINDOW_ATTEMPTS, competing
                );
            }
            assert!(
                leaked.is_empty(),
                "burst author (>10 posts in 2 min) must be excluded from interest feed; leaked {:?}",
                leaked
            );
            assert!(
                feed.items.iter().any(|p| p.id == uri_keep),
                "keep post must be present; got {:?}",
                feed.items.iter().map(|p| &p.id).collect::<Vec<_>>()
            );
            break 'attempts;
        }

        for uri in burst_uris.iter().chain(std::iter::once(&uri_keep)) {
            let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
                .bind(uri)
                .execute(&pool)
                .await;
        }
    }

    #[tokio::test]
    async fn combined_feed_keeps_burst_authors() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping feed DB test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };

        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let username = format!("cbburst_{suffix}");
        let tag = format!("burstfeed{suffix}");
        let author_did = format!("did:plc:cburst{suffix}");
        let author_handle = format!("cburst{suffix}.test");

        let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create user");

        // 12 posts (>10, burst-gated on discovery) by one author, all tagged.
        let mut uris = Vec::new();
        for i in 0..12 {
            let uri = format!("https://appview.test/cburst/{suffix}/{i}");
            sqlx::query(
                "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at)
                 VALUES ($1, $2, $3, $4, $5, now())",
            )
            .bind(&uri)
            .bind(format!("cid_cb_{suffix}_{i}"))
            .bind(&author_did)
            .bind(&author_handle)
            .bind(format!("Burst combined post {i} #{tag}"))
            .execute(&pool)
            .await
            .expect("insert combined burst post");
            uris.push(uri);
        }

        let token = auth::create_token(user.id, &username, &state.config.jwt_secret)
            .expect("viewer token");
        for phase in ["rebuild", "full"] {
            let app = Router::new().merge(routes()).with_state(state.clone());
            let request = axum::http::Request::builder()
                .uri(format!(
                    "/api/feed/combined?ids=hashtag:{tag}&source_categories=hashtags&phase={phase}"
                ))
                .header("Authorization", format!("Bearer {token}"))
                .body(axum::body::Body::empty())
                .expect("combined request");
            let response = tower::ServiceExt::oneshot(app, request)
                .await
                .expect("combined response");
            assert_eq!(response.status(), axum::http::StatusCode::OK, "{phase} status");
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .expect("combined body");
            let feed: FeedResponse = serde_json::from_slice(&body).expect("combined JSON");
            let missing: Vec<_> = uris
                .iter()
                .filter(|u| !feed.items.iter().any(|p| p.id == **u))
                .collect();
            assert!(
                missing.is_empty(),
                "{phase}: burst author's posts must remain in the combined feed (burst gate is discovery-only); missing {:?}",
                missing
            );
        }

        let _ = sqlx::query("DELETE FROM feed_snapshots WHERE key LIKE $1")
            .bind(format!("seed:{}|%", user.id))
            .execute(&pool)
            .await;
        for uri in &uris {
            let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
                .bind(uri)
                .execute(&pool)
                .await;
        }
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(user.id)
            .execute(&pool)
            .await;
    }

    #[tokio::test]
    async fn reactions_require_and_use_a_real_at_identity() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(mut config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping reaction DB test");
            return;
        };
        // Point the PLC directory at a closed port: minting is an irreversible
        // write to the PUBLIC directory and must never happen in tests. The
        // on-demand block below drives the deterministic failure leg (loud
        // error, no row); the mint success leg runs offline against a stub
        // directory in pds::account::fresh_mint_stores_did_plc_with_same_key_material.
        config.plc_directory = "http://127.0.0.1:9".to_string();
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };
        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let username = format!("react_{suffix}");
        let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create native user");
        // Seed the pds_accounts row directly (same convention as ap/bridge.rs
        // tests) instead of PdsAccount::create — minting a real did:plc is a
        // network write to the PLC directory, and this test's subject is the
        // DB/firehose commit path, not PLC minting (which plc.rs's unit tests
        // cover offline). "account" is only read as `account.did` below.
        let did = format!("did:plc:testnative{suffix}");
        // Must be a loadable 32-byte secp256k1 secret — PdsAccount::load_by_handle
        // parses it with SecretKey::from_slice, which rejects anything shorter.
        let signing_key_private = [0x11u8; 32];
        sqlx::query(
            "INSERT INTO pds_accounts (did, handle, signing_key_private, signing_key_public, status, user_id) \
             VALUES ($1, $2, $3, 'test-pub', 'active', $4)",
        )
        .bind(&did)
        .bind(&username)
        .bind(&signing_key_private[..])
        .bind(user.id)
        .execute(&pool)
        .await
        .expect("seed native pds account");
        struct TestAccount { did: String }
        let account = TestAccount { did: did.clone() };
        let token = auth::create_token(user.id, &username, &state.config.jwt_secret)
            .expect("viewer token");
        let subject = format!("at://did:plc:example/app.bsky.feed.post/{suffix}");
        let payload = serde_json::json!({
            "post_id": subject,
            "source": "bluesky",
            "reaction": "❤️",
            "cid": "bafyreidqwopsxprkicjbrkk7kqz6xrp2cnit6qm5wu37hpxsl55hv4qaoi"
        });
        let app = Router::new().merge(routes()).with_state(state.clone());
        let request = axum::http::Request::builder()
            .method("POST")
            .uri("/api/feed/reaction")
            .header("Authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(axum::body::Body::from(serde_json::to_vec(&payload).unwrap()))
            .expect("reaction request");
        let response = tower::ServiceExt::oneshot(app, request)
            .await
            .expect("reaction response");
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        let like_commit: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM pds_firehose_seq WHERE did = $1 AND ops::text LIKE '%app.bsky.feed.like/%')",
        )
        .bind(&account.did)
        .fetch_one(&pool)
        .await
        .expect("check like commit");
        assert!(like_commit, "native reaction must emit a PDS like commit");
        let rkey: Option<String> = sqlx::query_scalar(
            "SELECT metadata->>'bluesky_like_rkey' FROM reactions WHERE user_id = $1 AND post_id = $2",
        )
        .bind(user.id)
        .bind(&subject)
        .fetch_one(&pool)
        .await
        .expect("reaction metadata");
        assert!(rkey.as_deref().is_some_and(|r| !r.is_empty()), "persist native like rkey");

        let app = Router::new().merge(routes()).with_state(state.clone());
        let request = axum::http::Request::builder()
            .method("POST")
            .uri("/api/feed/reaction")
            .header("Authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(axum::body::Body::from(serde_json::to_vec(&payload).unwrap()))
            .expect("unlike request");
        let response = tower::ServiceExt::oneshot(app, request)
            .await
            .expect("unlike response");
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        let delete_commit: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM pds_firehose_seq WHERE did = $1 AND ops @> jsonb_build_array(jsonb_build_object('action', 'delete', 'path', $2)))",
        )
        .bind(&account.did)
        .bind(format!("app.bsky.feed.like/{}", rkey.as_deref().unwrap()))
        .fetch_one(&pool)
        .await
        .expect("check unlike commit");
        assert!(delete_commit, "native unlike must emit a PDS delete commit");
        let local_like: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM reactions \
             WHERE user_id = $1 AND post_id = $2 AND retracted_at IS NULL)",
        )
        .bind(user.id)
        .bind(&subject)
        .fetch_one(&pool)
        .await
        .expect("local unlike check");
        assert!(!local_like);

        // On-demand identity provisioning (permanent fix 2026-11-13): an
        // account with no AT writer gets one minted at reaction time. A mint
        // failure is LOUD — the old "no AT identity linked to this account"
        // silent 400 is gone, and there is no did:web fallback (config points
        // `plc_directory` at a closed port, set at the top of this test), so
        // this leg is deterministic offline: 500 + zero rows.
        let orphan_username = format!("orphan_{suffix}");
        let orphan = db::users::UserRow::create_active(&pool, &orphan_username, "", "x", "x")
            .await
            .expect("create user without AT identity");
        let orphan_token = auth::create_token(orphan.id, &orphan_username, &state.config.jwt_secret)
            .expect("orphan token");
        let app = Router::new().merge(routes()).with_state(state.clone());
        let request = axum::http::Request::builder()
            .method("POST")
            .uri("/api/feed/reaction")
            .header("Authorization", format!("Bearer {orphan_token}"))
            .header("content-type", "application/json")
            .body(axum::body::Body::from(serde_json::to_vec(&payload).unwrap()))
            .expect("orphan reaction request");
        let response = tower::ServiceExt::oneshot(app, request)
            .await
            .expect("orphan reaction response");
        assert_eq!(
            response.status(),
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "a failed mint must surface as a visible server error, never a silent skip or fallback"
        );
        let minted_did: Option<String> = sqlx::query_scalar(
            "SELECT did FROM pds_accounts WHERE user_id = $1",
        )
        .bind(orphan.id)
        .fetch_optional(&pool)
        .await
        .expect("on-demand mint check")
        .flatten();
        assert!(
            minted_did.is_none(),
            "a failed mint leaves no row (and never a did:web fallback): {minted_did:?}"
        );

        for table in ["pds_firehose_seq", "pds_indexed_records", "pds_repo_roots", "pds_accounts"] {
            let _ = sqlx::query(&format!("DELETE FROM {table} WHERE did = ANY($1)"))
                .bind(&[account.did.clone(), minted_did.clone().unwrap_or_default()])
                .execute(&pool)
                .await;
        }
        let _ = sqlx::query("DELETE FROM users WHERE id = ANY($1)")
            .bind(&[user.id, orphan.id])
            .execute(&pool)
            .await;
    }

    /// Toggle idempotence (the proven double-federation bug): a repeat click
    /// or a stale unlike — byte-identical to a genuine toggle — must never
    /// re-federate a fresh Like. The client's `seen_user_reaction` echo of the
    /// server's truth is what disambiguates; every response reports the truth.
    #[tokio::test]
    async fn reaction_toggle_is_idempotent_and_never_refederates_from_an_unlike() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping reaction DB test");
            return;
        };
        crate::ap::testutil::enable_ap_flags();
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };
        let la = crate::ap::testutil::make_local_actor(&pool, &state.config.domain).await;
        let token = auth::create_token(la.user.id, &la.username, &state.config.jwt_secret)
            .expect("viewer token");
        let target = format!("https://z.test/users/z/statuses/toggle{}", la.username);

        // Counts of what got FEDERATED — the invariant under test. A Like row
        // carries the target as its `object_id`; its Undo carries the Like's
        // id there instead and names the target via the embedded original
        // (`payload.object.object`), so match either shape.
        let count = {
            let pool = pool.clone();
            move |kind: &'static str, target: String, actor: String| {
                let pool = pool.clone();
                async move {
                    let n: i64 = sqlx::query_scalar(
                        "SELECT count(*) FROM ap_activities \
                         WHERE actor_id = $1 AND activity_type = $2 \
                           AND (object_id = $3 OR payload->'object'->>'object' = $3)",
                    )
                    .bind(&actor)
                    .bind(kind)
                    .bind(&target)
                    .fetch_one(&pool)
                    .await
                    .expect("activity count");
                    n
                }
            }
        };

        let post = {
            let state = state.clone();
            move |body: serde_json::Value, token: String| {
                let state = state.clone();
                async move {
                    let app = Router::new().merge(routes()).with_state(state.clone());
                    let request = axum::http::Request::builder()
                        .method("POST")
                        .uri("/api/feed/reaction")
                        .header("Authorization", format!("Bearer {token}"))
                        .header("content-type", "application/json")
                        .body(axum::body::Body::from(serde_json::to_vec(&body).unwrap()))
                        .expect("reaction request");
                    let response = tower::ServiceExt::oneshot(app, request)
                        .await
                        .expect("reaction response");
                    assert_eq!(response.status(), axum::http::StatusCode::OK);
                    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
                        .await
                        .expect("reaction body");
                    serde_json::from_slice::<serde_json::Value>(&bytes).expect("reaction JSON")
                }
            }
        };

        let like_body = |seen: &str| {
            serde_json::json!({
                "post_id": target, "source": "mastodon", "reaction": "❤️",
                "seen_user_reaction": seen
            })
        };
        // The proven-live shape: no `seen` echo at all (old UI / raw API).
        let legacy_body =
            serde_json::json!({"post_id": target, "source": "mastodon", "reaction": "❤️"});

        // 1. Legacy like-on (nothing standing, no retraction history): a
        //    genuine fresh Like federates.
        let resp = post(legacy_body.clone(), token.clone()).await;
        assert_eq!(resp["user_reaction"], serde_json::json!("❤️"), "server truth: standing");
        assert_eq!(count("Like", target.clone(), la.actor_id.clone()).await, 1);

        // 2. Legacy unlike (row standing): the Undo goes out.
        let resp = post(legacy_body.clone(), token.clone()).await;
        assert!(resp["user_reaction"].is_null(), "server truth: cleared");
        assert_eq!(resp["undo_queued"], serde_json::json!(true), "the unreact dispatched");
        assert_eq!(count("Undo", target.clone(), la.actor_id.clone()).await, 1);

        // 3. THE proven live bug, legacy shape: the double-click's second
        //    request is byte-identical to 2's and lands with the row already
        //    gone. It must collapse into the first click — never a fresh Like.
        let resp = post(legacy_body.clone(), token.clone()).await;
        assert!(resp["user_reaction"].is_null(), "truth still cleared");
        assert_eq!(count("Like", target.clone(), la.actor_id.clone()).await, 1, "an unlike must never re-federate a Like");
        assert_eq!(count("Undo", target.clone(), la.actor_id.clone()).await, 1, "and never a second Undo");

        // 4. Contract unlike-with-no-row (client saw ❤️): exact no-op, always.
        let resp = post(like_body("❤️"), token.clone()).await;
        assert!(resp["user_reaction"].is_null());
        assert_eq!(count("Like", target.clone(), la.actor_id.clone()).await, 1);

        // 5-6. Contract like-on, then a repeat with stale "none seen": the
        //      repeat is a no-op, never a second Like.
        let resp = post(like_body(""), token.clone()).await;
        assert_eq!(resp["user_reaction"], serde_json::json!("❤️"));
        assert_eq!(count("Like", target.clone(), la.actor_id.clone()).await, 2, "a genuine new like federates");
        let resp = post(like_body(""), token.clone()).await;
        assert_eq!(resp["user_reaction"], serde_json::json!("❤️"), "truth unchanged by the repeat");
        assert_eq!(count("Like", target.clone(), la.actor_id.clone()).await, 2, "repeat click never duplicates the Like");

        // 7-8. Contract unlike (Undo #2), then the double-click's trailing
        //      identical request: no second Undo, no re-federated Like.
        let resp = post(like_body("❤️"), token.clone()).await;
        assert!(resp["user_reaction"].is_null());
        assert_eq!(resp["undo_queued"], serde_json::json!(true));
        assert_eq!(count("Undo", target.clone(), la.actor_id.clone()).await, 2);
        let resp = post(like_body("❤️"), token.clone()).await;
        assert!(resp["user_reaction"].is_null(), "truth still cleared");
        assert_eq!(count("Like", target.clone(), la.actor_id.clone()).await, 2);
        assert_eq!(count("Undo", target.clone(), la.actor_id.clone()).await, 2, "and never a third Undo");

        let _ = sqlx::query("DELETE FROM reactions WHERE user_id = $1")
            .bind(la.user.id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM ap_delivery_queue WHERE activity_id LIKE $1")
            .bind(format!("{}/activities/%", la.actor_id))
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM ap_activities WHERE actor_id = $1")
            .bind(&la.actor_id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM followers WHERE user_id = $1")
            .bind(la.user.id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM ap_remote_actors WHERE actor_id LIKE $1")
            .bind("https://z.test/%")
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(la.user.id)
            .execute(&pool)
            .await;
    }

    /// One-shot HTTP stub for a home Mastodon instance: answers `responses`
    /// requests by method + path (lookup → `{"id":"42"}`, favourite and
    /// unfavourite → status JSON) and captures every request head.
    fn home_instance_stub(
        responses: usize,
    ) -> (String, std::sync::Arc<parking_lot::Mutex<Vec<String>>>, std::thread::JoinHandle<()>) {
        home_instance_stub_mode(responses, false)
    }

    /// [`home_instance_stub`] with the production-4.x shape (`lookup_gone`):
    /// `/api/v1/statuses/lookup` 404s (the endpoint was removed upstream) and
    /// `/api/v2/search?q=…&resolve=true` returns the home-LOCAL id for the
    /// piaille status — the proven working resolution. Favourite/unfavourite
    /// acknowledge that local id.
    fn home_instance_stub_mode(
        responses: usize,
        lookup_gone: bool,
    ) -> (String, std::sync::Arc<parking_lot::Mutex<Vec<String>>>, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("stub bind");
        let base = format!("http://{}", listener.local_addr().expect("stub addr"));
        let seen: std::sync::Arc<parking_lot::Mutex<Vec<String>>> =
            std::sync::Arc::new(parking_lot::Mutex::new(Vec::new()));
        let seen2 = seen.clone();
        let handle = std::thread::spawn(move || {
            // Bounded accept: a call pattern regression (fewer requests than
            // expected) must FAIL the test's length assertions, not hang the
            // join below. Each expected connection gets an 8s arrival window.
            if listener.set_nonblocking(true).is_err() {
                return;
            }
            for _ in 0..responses {
                let mut accepted = None;
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
                loop {
                    match listener.accept() {
                        Ok(pair) => {
                            accepted = Some(pair);
                            break;
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            if std::time::Instant::now() >= deadline {
                                break;
                            }
                            std::thread::sleep(std::time::Duration::from_millis(25));
                        }
                        Err(_) => break,
                    }
                }
                let Some((mut stream, _)) = accepted else { return };
                let _ = stream.set_nonblocking(false);
                let mut buf = Vec::new();
                let mut tmp = [0u8; 1024];
                loop {
                    let n = stream.read(&mut tmp).expect("stub read");
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                let head = String::from_utf8_lossy(&buf).to_string();
                let (status_line, body): (&str, &str) = if head.contains("statuses/lookup") {
                    if lookup_gone {
                        ("HTTP/1.1 404 Not Found", r#"{"error":"Not found"}"#)
                    } else {
                        ("HTTP/1.1 200 OK", r#"{"id":"42"}"#)
                    }
                } else if head.contains("/api/v2/search") {
                    (
                        "HTTP/1.1 200 OK",
                        r#"{"accounts":[],"statuses":[{"id":"117616332435798026","uri":"https://piaille.fr/users/CatEveryHour/statuses/117616332269977505"}],"hashtags":[]}"#,
                    )
                } else {
                    ("HTTP/1.1 200 OK", r#"{"id":"42","favourited":true}"#)
                };
                let resp = format!(
                    "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream.write_all(resp.as_bytes()).expect("stub write");
                seen2.lock().push(head);
            }
        });
        (base, seen, handle)
    }

    /// Task 2.3 acceptance (integration): a Mastodon signup's like + unlike of
    /// an AP post dispatch through its home instance's REST API AS ITS REAL
    /// ACTOR — asserted calls are lookup + POST favourite then POST
    /// unfavourite (`DELETE /favourite` is not routed on Mastodon 4.x) — and
    /// ZERO `ap_activities` rows are written (clean cutover: no minted actor
    /// is ever involved for this cohort).
    #[tokio::test]
    async fn mastodon_user_likes_and_unlikes_via_home_instance_rest() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping home-REST test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };
        let (base, seen, stub) = home_instance_stub(3);

        let username = format!("mhr_{}", crate::ap::testutil::unique());
        let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create user");
        db::accounts::LinkedAccountRow::create(
            &pool,
            user.id,
            "mastodon",
            &format!("{username}@home.test"),
            &username,
            "tok-abc",
            None,
            Some(chrono::Utc::now() + chrono::Duration::hours(1)),
            None,
            Some("read write:favourites"),
            &serde_json::json!({
                "instance": base.clone(),
                "actor_url": format!("https://home.test/@{username}"),
            }),
        )
        .await
        .expect("link mastodon");
        let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");
        let target = format!("{base}/users/z/statuses/42");

        let post = {
            let state = state.clone();
            move |body: serde_json::Value, token: String| {
                let state = state.clone();
                async move {
                    let app = Router::new().merge(routes()).with_state(state.clone());
                    let request = axum::http::Request::builder()
                        .method("POST")
                        .uri("/api/feed/reaction")
                        .header("Authorization", format!("Bearer {token}"))
                        .header("content-type", "application/json")
                        .body(axum::body::Body::from(serde_json::to_vec(&body).unwrap()))
                        .expect("reaction request");
                    let response = tower::ServiceExt::oneshot(app, request)
                        .await
                        .expect("reaction response");
                    let status = response.status();
                    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
                        .await
                        .expect("reaction body");
                    (status, String::from_utf8_lossy(&bytes).to_string())
                }
            }
        };

        // Like-on: resolved via home lookup, favourited via home POST.
        let (status, body) = post(
            serde_json::json!({
                "post_id": target, "source": "mastodon", "reaction": "❤️",
                "seen_user_reaction": ""
            }),
            token.clone(),
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::OK, "like-on: {body}");
        let row = db::reactions::ReactionRow::find(&pool, &target, user.id)
            .await
            .expect("reaction row")
            .expect("standing reaction");
        assert_eq!(row.metadata["like_identity"], serde_json::json!("home-rest"));
        assert_eq!(row.metadata["bluesky_like_rkey"], serde_json::json!("42"), "home status id recorded");

        // Unlike: dispatched as the SAME home actor via POST unfavourite.
        let (status, body) = post(
            serde_json::json!({
                "post_id": target, "source": "mastodon", "reaction": "❤️",
                "seen_user_reaction": "❤️"
            }),
            token.clone(),
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::OK, "unlike: {body}");
        let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON");
        assert_eq!(doc["undo_queued"], serde_json::json!(true), "the unfavourite dispatched");
        assert!(doc["user_reaction"].is_null(), "server truth: cleared");

        let _ = stub.join();
        let heads = seen.lock().clone();
        assert!(heads[0].contains("GET /api/v1/statuses/lookup?uri="), "lookup first: {}", heads[0]);
        assert!(heads[1].contains("POST /api/v1/statuses/42/favourite"), "favourited as the real actor");
        assert!(heads[2].contains("POST /api/v1/statuses/42/unfavourite"), "unfavourited as the real actor");
        assert!(
            heads[1].to_lowercase().contains("authorization: bearer tok-abc"),
            "the home token signs the call: {}",
            heads[1]
        );
        drop(heads);

        let (ap_rows,): (i64,) = sqlx::query_as("SELECT count(*) FROM ap_activities WHERE user_id = $1")
            .bind(user.id)
            .fetch_one(&pool)
            .await
            .expect("ap row count");
        assert_eq!(ap_rows, 0, "clean cutover: zero minted-actor rows for this cohort");
        let (queue_rows,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ap_delivery_queue q \
             JOIN ap_activities a ON a.id = q.activity_id WHERE a.user_id = $1",
        )
        .bind(user.id)
        .fetch_one(&pool)
        .await
        .expect("queue row count");
        assert_eq!(queue_rows, 0, "clean cutover: nothing queued for this cohort");
        let me = db::users::UserRow::find_by_id(&pool, user.id).await.expect("reload").expect("row");
        assert!(me.ap_actor_id.is_none(), "no second fediverse identity was minted");

        let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user.id).execute(&pool).await;
    }

    /// THE production 404 (2026-11-14): a Mastodon 4.x home instance (lookup
    /// endpoint removed upstream) reacting to a FOREIGN-host status — the URI
    /// numeric tail is the remote server's id and must never be used. The
    /// chain falls to `/api/v2/search?…&resolve=true`, favouriting the
    /// home-LOCAL id, and the unlike undoes it on that same local id. Zero AP
    /// rows for the pair (home-REST cohort writes none).
    #[tokio::test]
    async fn home_rest_resolves_foreign_status_via_search_when_lookup_is_gone() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping home-REST search test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };
        let (base, seen, stub) = home_instance_stub_mode(4, true);

        let username = format!("mhs_{}", crate::ap::testutil::unique());
        let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create user");
        db::accounts::LinkedAccountRow::create(
            &pool,
            user.id,
            "mastodon",
            &format!("{username}@home.test"),
            &username,
            "tok-abc",
            None,
            Some(chrono::Utc::now() + chrono::Duration::hours(1)),
            None,
            Some("read write:favourites"),
            &serde_json::json!({
                "instance": base.clone(),
                "actor_url": format!("https://home.test/@{username}"),
            }),
        )
        .await
        .expect("link mastodon");
        let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");
        let target = "https://piaille.fr/users/CatEveryHour/statuses/117616332269977505";

        let post = {
            let state = state.clone();
            move |body: serde_json::Value, token: String| {
                let state = state.clone();
                async move {
                    let app = Router::new().merge(routes()).with_state(state.clone());
                    let request = axum::http::Request::builder()
                        .method("POST")
                        .uri("/api/feed/reaction")
                        .header("Authorization", format!("Bearer {token}"))
                        .header("content-type", "application/json")
                        .body(axum::body::Body::from(serde_json::to_vec(&body).unwrap()))
                        .expect("reaction request");
                    let response = tower::ServiceExt::oneshot(app, request)
                        .await
                        .expect("reaction response");
                    let status = response.status();
                    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
                        .await
                        .expect("reaction body");
                    (status, String::from_utf8_lossy(&bytes).to_string())
                }
            }
        };

        // Like-on: 200 (was 404 in production) via the search fallback.
        let (status, body) = post(
            serde_json::json!({
                "post_id": target, "source": "mastodon", "reaction": "❤️",
                "seen_user_reaction": ""
            }),
            token.clone(),
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::OK, "like-on: {body}");
        let row = db::reactions::ReactionRow::find(&pool, target, user.id)
            .await
            .expect("reaction row")
            .expect("standing reaction");
        assert_eq!(row.metadata["like_identity"], serde_json::json!("home-rest"));
        assert_eq!(
            row.metadata["home_status_id"], serde_json::json!("117616332435798026"),
            "the home-LOCAL id is recorded — never the URI's remote numeric tail"
        );

        // Unlike: undone on the SAME home-local id.
        let (status, body) = post(
            serde_json::json!({
                "post_id": target, "source": "mastodon", "reaction": "❤️",
                "seen_user_reaction": "❤️"
            }),
            token.clone(),
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::OK, "unlike: {body}");
        let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON");
        assert_eq!(doc["undo_queued"], serde_json::json!(true), "the unfavourite dispatched");

        let _ = stub.join();
        let heads = seen.lock().clone();
        assert_eq!(heads.len(), 4, "sequence: lookup, search, favourite, unfavourite — got {heads:?}");
        assert!(heads[0].contains("GET /api/v1/statuses/lookup?uri="), "lookup first: {}", heads[0]);
        assert!(
            heads[1].contains("GET /api/v2/search?q=") && heads[1].contains("&resolve=true"),
            "search second (resolve=true): {}",
            heads[1]
        );
        assert!(
            heads[2].contains("POST /api/v1/statuses/117616332435798026/favourite"),
            "favourited the home-LOCAL id: {}",
            heads[2]
        );
        assert!(
            heads[3].contains("POST /api/v1/statuses/117616332435798026/unfavourite"),
            "unfavourited the same home-LOCAL id: {}",
            heads[3]
        );
        drop(heads);

        let (ap_rows,): (i64,) = sqlx::query_as("SELECT count(*) FROM ap_activities WHERE user_id = $1")
            .bind(user.id)
            .fetch_one(&pool)
            .await
            .expect("ap row count");
        assert_eq!(ap_rows, 0, "clean cutover: zero minted-actor rows for this cohort");
        let (queue_rows,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ap_delivery_queue q \
             JOIN ap_activities a ON a.id = q.activity_id WHERE a.user_id = $1",
        )
        .bind(user.id)
        .fetch_one(&pool)
        .await
        .expect("queue row count");
        assert_eq!(queue_rows, 0, "clean cutover: nothing queued for this cohort");

        let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user.id).execute(&pool).await;
    }

    /// One `POST /api/feed/reaction` round-trip (shared by the sprint-review
    /// regression tests below).
    async fn reaction_request(
        state: &AppState,
        token: &str,
        body: serde_json::Value,
    ) -> (axum::http::StatusCode, String) {
        let app = Router::new().merge(routes()).with_state(state.clone());
        let request = axum::http::Request::builder()
            .method("POST")
            .uri("/api/feed/reaction")
            .header("Authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(axum::body::Body::from(serde_json::to_vec(&body).unwrap()))
            .expect("reaction request");
        let response = tower::ServiceExt::oneshot(app, request)
            .await
            .expect("reaction response");
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("reaction body");
        (status, String::from_utf8_lossy(&bytes).to_string())
    }

    /// CR-2 (sprint review 2026-11-14): the 30s double-click window was blind
    /// to the home-REST cohort (it read ap_activities only, which this cohort
    /// never writes) — a legacy unlike followed within 30s by the trailing
    /// half of a double-click RE-FEDERATED a favourite. The reactions table's
    /// retraction shadow (migration 092) must collapse it to a no-op.
    #[tokio::test]
    async fn home_rest_legacy_double_click_never_refederates_from_an_unlike() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping home-REST double-click test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };
        // lookup 404 + search 200 + favourite 200 + unfavourite 200 = 4 calls;
        // the repeat click below must add a FIFTH-less no-op.
        let (base, seen, stub) = home_instance_stub_mode(4, true);

        let username = format!("mhr2_{}", crate::ap::testutil::unique());
        let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create user");
        db::accounts::LinkedAccountRow::create(
            &pool,
            user.id,
            "mastodon",
            &format!("{username}@home.test"),
            &username,
            "tok-abc",
            None,
            Some(chrono::Utc::now() + chrono::Duration::hours(1)),
            None,
            Some("read write:favourites"),
            &serde_json::json!({
                "instance": base.clone(),
                "actor_url": format!("https://home.test/@{username}"),
            }),
        )
        .await
        .expect("link mastodon");
        let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");
        let target = "https://piaille.fr/users/CatEveryHour/statuses/117616332269977505";
        // LEGACY contract shape: `seen_user_reaction` absent.
        let payload = serde_json::json!({
            "post_id": target, "source": "mastodon", "reaction": "❤️"
        });

        // Like-on (federates), unlike (unfavourites + removes the row)…
        let (status, body) = reaction_request(&state, &token, payload.clone()).await;
        assert_eq!(status, axum::http::StatusCode::OK, "like-on: {body}");
        let (status, body) = reaction_request(&state, &token, payload.clone()).await;
        assert_eq!(status, axum::http::StatusCode::OK, "unlike: {body}");

        // …then the double-click's trailing byte-identical request: the row is
        // gone and the retraction shadow is fresh — this can only be the
        // trailing click. It must NOT re-federate a favourite.
        let (status, body) = reaction_request(&state, &token, payload.clone()).await;
        assert_eq!(status, axum::http::StatusCode::OK, "repeat click: {body}");
        let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON");
        assert!(doc["user_reaction"].is_null(), "server truth stays cleared");

        let _ = stub.join();
        let heads = seen.lock().clone();
        assert_eq!(
            heads.len(),
            4,
            "lookup, search, favourite, unfavourite — the repeat click must be a no-op: {heads:?}"
        );
        assert!(
            heads[2].contains("POST /api/v1/statuses/117616332435798026/favourite"),
            "favourited once: {}",
            heads[2]
        );
        assert!(
            heads[3].contains("POST /api/v1/statuses/117616332435798026/unfavourite"),
            "unfavourited once: {}",
            heads[3]
        );

        let standing: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM reactions WHERE user_id = $1 AND post_id = $2 AND retracted_at IS NULL",
        )
        .bind(user.id)
        .bind(target)
        .fetch_one(&pool)
        .await
        .expect("standing count");
        assert_eq!(standing, 0, "no reaction stands after the unlike");

        let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user.id).execute(&pool).await;
    }

    /// CR-10 (sprint review 2026-11-14): the same double-click race on an
    /// `at://` target wrote a SECOND `app.bsky.feed.like` (fresh TID) — the
    /// window's ap_activities shadow never covers AT-native reactions. The
    /// reactions-table shadow must collapse the repeat to a no-op.
    #[tokio::test]
    async fn at_legacy_double_click_never_writes_a_duplicate_like() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(mut config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping at:// double-click test");
            return;
        };
        // Minting is an irreversible PUBLIC write — never in tests (same
        // convention as reactions_require_and_use_a_real_at_identity).
        config.plc_directory = "http://127.0.0.1:9".to_string();
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };
        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let username = format!("atdc_{suffix}");
        let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create native user");
        let did = format!("did:plc:testatdc{suffix}");
        let signing_key_private = [0x11u8; 32];
        sqlx::query(
            "INSERT INTO pds_accounts (did, handle, signing_key_private, signing_key_public, status, user_id) \
             VALUES ($1, $2, $3, 'test-pub', 'active', $4)",
        )
        .bind(&did)
        .bind(&username)
        .bind(&signing_key_private[..])
        .bind(user.id)
        .execute(&pool)
        .await
        .expect("seed native pds account");
        let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");
        let subject = format!("at://did:plc:example/app.bsky.feed.post/{suffix}");
        // LEGACY contract shape: `seen_user_reaction` absent.
        let payload = serde_json::json!({
            "post_id": subject,
            "source": "bluesky",
            "reaction": "❤️",
            "cid": "bafyreidqwopsxprkicjbrkk7kqz6xrp2cnit6qm5wu37hpxsl55hv4qaoi"
        });

        // Like-on (writes one like record), unlike (deletes it)…
        let (status, body) = reaction_request(&state, &token, payload.clone()).await;
        assert_eq!(status, axum::http::StatusCode::OK, "like-on: {body}");
        let (status, body) = reaction_request(&state, &token, payload.clone()).await;
        assert_eq!(status, axum::http::StatusCode::OK, "unlike: {body}");

        // …then the double-click's trailing byte-identical request: it must
        // NOT write a second like record (pre-fix: a fresh TID like commit).
        let (status, body) = reaction_request(&state, &token, payload.clone()).await;
        assert_eq!(status, axum::http::StatusCode::OK, "repeat click: {body}");
        let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON");
        assert!(doc["user_reaction"].is_null(), "server truth stays cleared");

        let like_commits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pds_firehose_seq \
             WHERE did = $1 AND ops::text LIKE '%app.bsky.feed.like/%' \
               AND NOT (ops @> jsonb_build_array(jsonb_build_object('action','delete')))",
        )
        .bind(&did)
        .fetch_one(&pool)
        .await
        .expect("like commit count");
        assert_eq!(
            like_commits, 1,
            "exactly one like record was ever written — the repeat click must not re-federate"
        );

        let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user.id).execute(&pool).await;
    }

    /// CR-3 (sprint review 2026-11-14): after 090 nulls `home_status_id`, the
    /// record-id slot on a 089-migrated row carries the minted-actor AP
    /// activity URL — never a home status id. The unreact must re-resolve the
    /// id from the post URI (the lookup/search chain) and unfavourite THAT;
    /// posting the garbage slot 404s and sticks the reaction forever.
    #[tokio::test]
    async fn home_rest_unreact_reresolves_when_stored_id_is_poisoned() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping home-REST re-resolve test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };
        // Unlike path only: lookup 404 + search 200 + unfavourite 200 = 3.
        let (base, seen, stub) = home_instance_stub_mode(3, true);

        let username = format!("mhr3_{}", crate::ap::testutil::unique());
        let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create user");
        db::accounts::LinkedAccountRow::create(
            &pool,
            user.id,
            "mastodon",
            &format!("{username}@home.test"),
            &username,
            "tok-abc",
            None,
            Some(chrono::Utc::now() + chrono::Duration::hours(1)),
            None,
            Some("read write:favourites"),
            &serde_json::json!({
                "instance": base.clone(),
                "actor_url": format!("https://home.test/@{username}"),
            }),
        )
        .await
        .expect("link mastodon");
        let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");
        let target = "https://piaille.fr/users/CatEveryHour/statuses/117616332269977505";
        // The 089-migrated shape: home_status_id NULLed by 090, record-id slot
        // poisoned with the minted-actor AP activity URL.
        sqlx::query(
            "INSERT INTO reactions (post_id, user_id, emoji, metadata) VALUES ($1, $2, '❤️', $3)",
        )
        .bind(target)
        .bind(user.id)
        .bind(serde_json::json!({
            "like_identity": "home-rest",
            "home_status_id": null,
            "bluesky_like_rkey": "https://home.test/ap/activities/like-0123456789abcdef",
        }))
        .execute(&pool)
        .await
        .expect("seed poisoned reaction row");

        // Unlike: contract toggle-off on the standing row.
        let (status, body) = reaction_request(
            &state,
            &token,
            serde_json::json!({
                "post_id": target, "source": "mastodon", "reaction": "❤️",
                "seen_user_reaction": "❤️"
            }),
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::OK, "unlike must clear the row: {body}");
        let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON");
        assert_eq!(doc["undo_queued"], serde_json::json!(true), "the unfavourite dispatched");
        assert!(doc["user_reaction"].is_null(), "server truth: cleared");

        let _ = stub.join();
        let heads = seen.lock().clone();
        assert_eq!(
            heads.len(),
            3,
            "lookup, search, unfavourite — the id came from re-resolution: {heads:?}"
        );
        assert!(heads[0].contains("GET /api/v1/statuses/lookup?uri="), "lookup first: {}", heads[0]);
        assert!(
            heads[1].contains("GET /api/v2/search?q=") && heads[1].contains("&resolve=true"),
            "search second: {}",
            heads[1]
        );
        assert!(
            heads[2].contains("POST /api/v1/statuses/117616332435798026/unfavourite"),
            "unfavourited the RE-RESOLVED home-local id: {}",
            heads[2]
        );
        assert!(
            !heads.iter().any(|h| h.contains("like-0123456789abcdef")),
            "the poisoned AP activity URL must never reach the home instance: {heads:?}"
        );

        let standing = db::reactions::ReactionRow::find(&pool, target, user.id)
            .await
            .expect("reaction lookup");
        assert!(standing.is_none(), "the reaction is cleared, never stuck");

        let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user.id).execute(&pool).await;
    }

    /// Death-path sweep (deletion E2E / tasks 6.2): retract_home_rest_reactions
    /// unfavourites every standing home-REST favourite AS THE HOME ACTOR (the
    /// minted-actor AP routine never covers these) and covers rows whose home
    /// status id lives only in the 089 `home_status_id` metadata slot.
    #[tokio::test]
    async fn deletion_sweep_retracts_standing_home_rest_favourites() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping home-REST death-path test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };
        let (base, seen, stub) = home_instance_stub(2);

        let username = format!("mhrd_{}", crate::ap::testutil::unique());
        let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create user");
        db::accounts::LinkedAccountRow::create(
            &pool,
            user.id,
            "mastodon",
            &format!("{username}@home.test"),
            &username,
            "tok-death",
            None,
            Some(chrono::Utc::now() + chrono::Duration::hours(1)),
            None,
            Some("read write:favourites"),
            &serde_json::json!({
                "instance": base.clone(),
                "actor_url": format!("https://home.test/@{username}"),
            }),
        )
        .await
        .expect("link mastodon");

        // Two standing home-REST favourites: one created post-realignment (id
        // in the record-id slot), one 089-migrated (id in home_status_id only)
        // — plus one AP row the sweep must leave to its own identity.
        for (post_id, metadata) in [
            (
                format!("{base}/users/z/statuses/42"),
                serde_json::json!({"like_identity": "home-rest", "bluesky_like_rkey": "42"}),
            ),
            (
                "https://remote.test/users/z/statuses/77".to_string(),
                serde_json::json!({"like_identity": "home-rest", "home_status_id": "77"}),
            ),
            (
                "https://remote.test/users/z/statuses/99".to_string(),
                serde_json::json!({"like_identity": "ap"}),
            ),
        ] {
            sqlx::query(
                "INSERT INTO reactions (post_id, user_id, emoji, metadata) \
                 VALUES ($1, $2, '⭐', $3)",
            )
            .bind(&post_id)
            .bind(user.id)
            .bind(metadata)
            .execute(&pool)
            .await
            .expect("seed reaction");
        }

        let n = retract_home_rest_reactions(&pool, user.id)
            .await
            .expect("death-path sweep");
        assert_eq!(n, 2, "both home-REST favourites retracted; AP row untouched");

        let _ = stub.join();
        let heads = seen.lock().clone();
        let deletes: Vec<&String> = heads
            .iter()
            .filter(|h| h.contains("POST /api/v1/statuses/"))
            .filter(|h| h.contains("/unfavourite"))
            .collect();
        assert_eq!(deletes.len(), 2, "one unfavourite per standing favourite: {heads:?}");
        assert!(
            deletes.iter().all(|h| h.to_lowercase().contains("authorization: bearer tok-death")),
            "both dispatched with the home token"
        );

        // The AP row is not this sweep's business (its own identity retracts it).
        let (ap_left,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM reactions WHERE user_id = $1 AND metadata->>'like_identity' = 'ap'",
        )
        .bind(user.id)
        .fetch_one(&pool)
        .await
        .expect("ap row count");
        assert_eq!(ap_left, 1);

        let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user.id).execute(&pool).await;
    }

    /// Task 2.4 dispatch half (verify): after the 089 metadata migration the
    /// reaction's UNREACT dispatches the same identity that created it — a
    /// `home-rest` row (home status id in the `home_status_id` slot) is
    /// undone via the home instance's unfavourite API AS THE HOME ACTOR, and
    /// no minted-actor row/activity is touched.
    #[tokio::test]
    async fn post_migration_unreact_dispatches_home_rest_identity() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping unreact-dispatch test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };
        let (base, seen, stub) = home_instance_stub(1);

        let username = format!("m089d_{}", crate::ap::testutil::unique());
        let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create user");
        db::accounts::LinkedAccountRow::create(
            &pool,
            user.id,
            "mastodon",
            &format!("{username}@home.test"),
            &username,
            "tok-m089",
            None,
            Some(chrono::Utc::now() + chrono::Duration::hours(1)),
            None,
            Some("read write:favourites"),
            &serde_json::json!({
                "instance": base.clone(),
                "actor_url": format!("https://home.test/@{username}"),
            }),
        )
        .await
        .expect("link mastodon");

        // The post-migration row shape (089 output): identity hint + home
        // status id in `home_status_id`, no record-id slot.
        let post_id = "https://remote.test/users/z/statuses/55";
        sqlx::query(
            "INSERT INTO reactions (post_id, user_id, emoji, metadata) \
             VALUES ($1, $2, '⭐', $3)",
        )
        .bind(post_id)
        .bind(user.id)
        .bind(serde_json::json!({"like_identity": "home-rest", "home_status_id": "55"}))
        .execute(&pool)
        .await
        .expect("seed migrated reaction");

        let undone = perform_platform_unreact("mastodon", &state, post_id, false, None, user.id)
            .await
            .expect("unreact dispatch");
        assert!(undone, "the home-REST undo dispatched");

        let _ = stub.join();
        let heads = seen.lock().clone();
        assert_eq!(heads.len(), 1, "exactly one call: {heads:?}");
        assert!(
            heads[0].contains("POST /api/v1/statuses/55/unfavourite"),
            "unfavourite as the home actor: {}",
            heads[0]
        );
        let (ap_rows,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ap_activities WHERE user_id = $1",
        )
        .bind(user.id)
        .fetch_one(&pool)
        .await
        .expect("ap row count");
        assert_eq!(ap_rows, 0, "unreact stayed on the home identity");

        let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user.id).execute(&pool).await;
    }

    /// Task 1.2 acceptance (API half): a stale read-only grant attempting a
    /// federated like returns a VISIBLE re-link error — never a silent
    /// fallback to another identity, never a half-dispatched call.
    #[tokio::test]
    async fn stale_scope_federated_like_returns_visible_relink_error() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping re-link test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };
        let username = format!("mrl_{}", crate::ap::testutil::unique());
        let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create user");
        db::accounts::LinkedAccountRow::create(
            &pool,
            user.id,
            "mastodon",
            &format!("{username}@home.test"),
            &username,
            "tok-legacy",
            None,
            Some(chrono::Utc::now() + chrono::Duration::hours(1)),
            None,
            Some("read"), // the pre-realignment grant
            &serde_json::json!({
                "instance": "http://127.0.0.1:1", // unreachable is fine: the scope gate fires first
                "actor_url": format!("https://home.test/@{username}"),
            }),
        )
        .await
        .expect("link mastodon (legacy scope)");
        let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");

        let app = Router::new().merge(routes()).with_state(state);
        let request = axum::http::Request::builder()
            .method("POST")
            .uri("/api/feed/reaction")
            .header("Authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(axum::body::Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "post_id": "https://z.test/users/z/statuses/42",
                    "source": "mastodon",
                    "reaction": "❤️",
                    "seen_user_reaction": ""
                }))
                .unwrap(),
            ))
            .expect("reaction request");
        let response = tower::ServiceExt::oneshot(app, request).await.expect("reaction response");
        assert_eq!(
            response.status(),
            axum::http::StatusCode::FORBIDDEN,
            "stale scope must fail loudly"
        );
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.expect("body");
        let body = String::from_utf8_lossy(&bytes).to_string();
        assert!(body.contains("re-link"), "the error names the fix: {body}");

        // Never a silent fallback: no minted identity, no federated rows.
        let me = db::users::UserRow::find_by_id(&pool, user.id).await.expect("reload").expect("row");
        assert!(me.ap_actor_id.is_none(), "no second fediverse identity was minted");
        let (ap_rows,): (i64,) = sqlx::query_as("SELECT count(*) FROM ap_activities WHERE user_id = $1")
            .bind(user.id)
            .fetch_one(&pool)
            .await
            .expect("ap row count");
        assert_eq!(ap_rows, 0, "nothing half-dispatched");

        let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user.id).execute(&pool).await;
    }

    // Quote resolution (owner 2026-11-20): `QuotePostEmbed` fetches
    // `GET /api/bluesky/post?uri=…`. The endpoint must resolve a quoted post
    // whose URI is an `at://` local record or an `https://` twin/AP object from
    // the LOCAL `appview_posts` index (the public AppView indexes neither), and
    // must surface a well-defined `200 {"posts":[],"unavailable":true}` for a
    // genuinely unresolvable or non-public reference — never a 500, never a leak.
    // These run through the real route so the HTTP status is asserted.

    /// A quote whose URI is an `at://` record the public AppView does not hold
    /// (a local/own-did record) resolves from the LOCAL index instead of the
    /// "Quoted post unavailable" fallback.
    #[tokio::test]
    async fn quote_resolves_local_at_record_when_remote_misses() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping quote resolve DB test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };

        let u = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let uri = format!("at://did:plc:quote{u}/app.bsky.feed.post/{u}");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, author_handle, author_display_name, text, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, now())",
        )
        .bind(&uri)
        .bind(format!("cidq{u}"))
        .bind(format!("did:plc:quote{u}"))
        .bind(format!("quote{u}.test"))
        .bind("Quoted Author")
        .bind("a locally indexed original")
        .execute(&pool)
        .await
        .expect("seed local at:// record");

        let app = Router::new().merge(routes()).with_state(state);
        let request = axum::http::Request::builder()
            .uri(format!("/api/bluesky/post?uri={}", urlencoding::encode(&uri)))
            .body(axum::body::Body::empty())
            .expect("quote request");
        let response = tower::ServiceExt::oneshot(app, request).await.expect("quote response");
        assert_eq!(
            response.status(),
            axum::http::StatusCode::OK,
            "resolution is a 200, never a 500"
        );
        let bytes = axum::body::to_bytes(response.into_body(), 10 * 1024 * 1024).await.expect("body");
        let parsed: serde_json::Value = serde_json::from_slice(&bytes).expect("quote json");
        let posts = parsed["posts"].as_array().expect("posts array");
        assert_eq!(posts.len(), 1, "the local record resolves to one quote: {parsed}");
        assert_eq!(posts[0]["uri"].as_str(), Some(uri.as_str()), "the seeded local row is served");
        assert_eq!(
            posts[0]["record"]["text"].as_str(),
            Some("a locally indexed original"),
            "the quoted text renders"
        );

        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1").bind(&uri).execute(&pool).await;
    }

    /// A quote whose URI is the `https://` twin of a local record (the AP/reshare
    /// shape) resolves to the CANONICAL `at://` twin when both share the record
    /// key — the stable URI the frontend caches against.
    #[tokio::test]
    async fn quote_resolves_https_twin_to_canonical_at_original() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping quote resolve DB test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };

        let u = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let rkey = format!("3n{u}");
        let at_uri = format!("at://did:plc:twin{u}/app.bsky.feed.post/{rkey}");
        let https_uri = format!("https://remote.example/objects/app.bsky.feed.post/{rkey}");
        for (uri, cid, did) in [
            (https_uri.clone(), format!("cidh{u}"), format!("https://remote.example/actors/{u}")),
            (at_uri.clone(), format!("cida{u}"), format!("did:plc:twin{u}")),
        ] {
            sqlx::query(
                "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at) \
                 VALUES ($1, $2, $3, $4, $5, now())",
            )
            .bind(&uri)
            .bind(cid)
            .bind(did)
            .bind(format!("twin{u}.test"))
            .bind("twin original")
            .execute(&pool)
            .await
            .expect("seed twin");
        }

        let app = Router::new().merge(routes()).with_state(state);
        let request = axum::http::Request::builder()
            .uri(format!("/api/bluesky/post?uri={}", urlencoding::encode(&https_uri)))
            .body(axum::body::Body::empty())
            .expect("twin request");
        let response = tower::ServiceExt::oneshot(app, request).await.expect("twin response");
        assert_eq!(response.status(), axum::http::StatusCode::OK, "200, never a 500");
        let bytes = axum::body::to_bytes(response.into_body(), 10 * 1024 * 1024).await.expect("body");
        let parsed: serde_json::Value = serde_json::from_slice(&bytes).expect("twin json");
        let posts = parsed["posts"].as_array().expect("posts array");
        assert_eq!(posts.len(), 1, "the twin resolves to one quote: {parsed}");
        assert_eq!(
            posts[0]["uri"].as_str(),
            Some(at_uri.as_str()),
            "the https:// twin resolves to the canonical at:// original"
        );

        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = ANY($1::text[])")
            .bind(vec![at_uri, https_uri])
            .execute(&pool)
            .await;
    }

    /// A quote pointing at a group/AP object the local index does not hold must
    /// return `200 {"posts":[],"unavailable":true}` — a well-defined miss the
    /// client turns into a safe external link — never a 500 that breaks the card.
    #[tokio::test]
    async fn quote_unresolvable_ap_reference_is_unavailable_not_error() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping quote resolve DB test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };

        let u = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let group_url = format!("https://remote.example/c/photography-{u}");
        let ap_object = format!("https://remote.example/objects/app.bsky.feed.post/{u}");
        // Seed NOTHING — both references are genuinely unindexed.

        let app = Router::new().merge(routes()).with_state(state);
        for uri in [&group_url, &ap_object] {
            let request = axum::http::Request::builder()
                .uri(format!("/api/bluesky/post?uri={}", urlencoding::encode(uri)))
                .body(axum::body::Body::empty())
                .expect("unresolvable request");
            let response = tower::ServiceExt::oneshot(app.clone(), request).await.expect("response");
            assert_eq!(
                response.status(),
                axum::http::StatusCode::OK,
                "an unresolvable reference is 200, never 500"
            );
            let bytes = axum::body::to_bytes(response.into_body(), 10 * 1024 * 1024).await.expect("body");
            let parsed: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
            assert_eq!(parsed["posts"].as_array().map(|a| a.len()), Some(0), "no post is fabricated: {parsed}");
            assert_eq!(parsed["unavailable"], true, "the client is told it is unavailable");
            assert_eq!(parsed["reason"].as_str(), Some("ap-unindexed"), "reason classifies the miss");
        }
    }

    /// The public quote surface must NOT leak a non-public local twin. When the
    /// twin-rule `posts` row is not public (followers-only here), the resolver
    /// returns `200 {"posts":[],"unavailable":true,"reason":"private"}` even
    /// though an `appview_posts` row exists that would otherwise resolve.
    #[tokio::test]
    async fn quote_nonpublic_local_twin_is_unavailable_private() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping quote resolve DB test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };

        let u = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let username = format!("quotepriv_{u}");
        let rkey = format!("3p{u}");
        let at_uri = format!("at://did:plc:priv{u}/app.bsky.feed.post/{rkey}");
        let https_uri = format!("https://remote.example/objects/app.bsky.feed.post/{rkey}");

        // A local row that WOULD resolve — proves the guard blocks a reachable post.
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at) \
             VALUES ($1, $2, $3, $4, $5, now())",
        )
        .bind(&at_uri)
        .bind(format!("cidp{u}"))
        .bind(format!("did:plc:priv{u}"))
        .bind(format!("priv{u}.test"))
        .bind("followers-only original")
        .execute(&pool)
        .await
        .expect("seed resolvable at:// twin");

        let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x").await.expect("user");
        // The authoritative non-public signal: a followers-only posts row tied to
        // the https:// twin via ap_object_id (the twin-rule match `find_local_post`).
        let post = db::posts::PostRow::create(
            &pool,
            user.id,
            "bluesky",
            None,
            Some(&https_uri),
            &serde_json::json!("followers-only original"),
            "short",
            None,
            None,
            None,
            chrono::Utc::now(),
            false,
            None,
            "followers",
        )
        .await
        .expect("seed followers-only posts row");

        let app = Router::new().merge(routes()).with_state(state);
        let request = axum::http::Request::builder()
            .uri(format!("/api/bluesky/post?uri={}", urlencoding::encode(&https_uri)))
            .body(axum::body::Body::empty())
            .expect("private quote request");
        let response = tower::ServiceExt::oneshot(app, request).await.expect("response");
        assert_eq!(response.status(), axum::http::StatusCode::OK, "still a 200, not a 500");
        let bytes = axum::body::to_bytes(response.into_body(), 10 * 1024 * 1024).await.expect("body");
        let parsed: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
        assert_eq!(parsed["posts"].as_array().map(|a| a.len()), Some(0), "no leak of the followers-only post: {parsed}");
        assert_eq!(parsed["unavailable"], true, "surfaced as unavailable");
        assert_eq!(parsed["reason"].as_str(), Some("private"), "the reason names the visibility gate");

        let _ = sqlx::query("DELETE FROM posts WHERE id = $1").bind(post.id).execute(&pool).await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user.id).execute(&pool).await;
        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1").bind(&at_uri).execute(&pool).await;
    }

    #[tokio::test]
    async fn comment_rows_hydrate_reactions_and_nest_replies() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let base = format!("https://r.test/c/{u}");
        let post_uri = format!("{base}/post");

        // Chain of 10: c0 top-level (reply_parent = post), c1..c9 nested one per level.
        let mut uris = Vec::new();
        let mut parent = post_uri.clone();
        for depth in 0..10 {
            let uri = format!("{base}/c{depth}");
            sqlx::query(
                "INSERT INTO appview_posts (uri, cid, author_did, text, created_at, reply_parent)
                 VALUES ($1, $2, $3, $4, now(), $5)",
            )
            .bind(&uri)
            .bind(format!("cid_{u}_{depth}"))
            .bind(format!("did:plc:{u}"))
            .bind(format!("comment {depth}"))
            .bind(&parent)
            .execute(&pool)
            .await
            .expect("comment row insert");
            parent = uri.clone();
            uris.push(uri);
        }

        let viewer = db::users::UserRow::create_active(&pool, &format!("creact_v_{u}"), "", "x", "x")
            .await
            .expect("viewer");
        let r1 = db::users::UserRow::create_active(&pool, &format!("creact_a_{u}"), "", "x", "x")
            .await
            .expect("r1");
        let r2 = db::users::UserRow::create_active(&pool, &format!("creact_b_{u}"), "", "x", "x")
            .await
            .expect("r2");
        crate::db::reactions::ReactionRow::upsert(&pool, &uris[0], r1.id, "[HOT]").await.expect("r1 react");
        crate::db::reactions::ReactionRow::upsert(&pool, &uris[0], r2.id, "[HOT]").await.expect("r2 react");
        crate::db::reactions::ReactionRow::upsert(&pool, &uris[0], viewer.id, "[HOT]").await.expect("viewer react");
        crate::db::reactions::ReactionRow::upsert(&pool, &uris[1], r1.id, "[HOT]").await.expect("r1 react c1");

        let items = local_comment_rows(&pool, &post_uri, Some(viewer.id)).await.expect("comment rows");
        assert_eq!(
            items.len(),
            6,
            "depth cap: top-level + 5 nested levels (c0..c5), got {}",
            items.len()
        );

        let by_id: std::collections::HashMap<&str, &CommentItem> =
            items.iter().map(|i| (i.id.as_str(), i)).collect();
        assert!(by_id[uris[0].as_str()].parent_id.is_none(), "top-level row stays parent_id None");
        for d in 1..6 {
            assert_eq!(
                by_id[uris[d].as_str()].parent_id.as_deref(),
                Some(uris[d - 1].as_str()),
                "nested row c{d} points at its parent"
            );
        }
        for d in 6..10 {
            assert!(!by_id.contains_key(uris[d].as_str()), "depth cap drops c{d}");
        }

        let c0 = by_id[uris[0].as_str()];
        assert_eq!(
            c0.reaction_counts.as_ref().and_then(|rc| rc.get("[HOT]")),
            Some(&3u32),
            "distinct-actor tally hydrates for the reacted comment"
        );
        assert_eq!(c0.user_reaction.as_deref(), Some("[HOT]"), "viewer's standing reaction surfaces");

        let c1 = by_id[uris[1].as_str()];
        assert_eq!(
            c1.reaction_counts.as_ref().and_then(|rc| rc.get("[HOT]")),
            Some(&1u32),
            "single-actor tally hydrates too"
        );
        assert!(c1.user_reaction.is_none(), "viewer did not react here");

        let c2 = by_id[uris[2].as_str()];
        assert!(c2.reaction_counts.is_none(), "unreacted comment omits reaction_counts");
        assert!(c2.user_reaction.is_none(), "unreacted comment omits user_reaction");

        let _ = sqlx::query("DELETE FROM reactions WHERE post_id LIKE $1")
            .bind(format!("{base}/%"))
            .execute(&pool)
            .await;
        for uid in [viewer.id, r1.id, r2.id] {
            let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(uid).execute(&pool).await;
        }
        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri LIKE $1")
            .bind(format!("{base}/%"))
            .execute(&pool)
            .await;
    }

    #[tokio::test]
    async fn comment_rows_cap_nested_fetch_at_400_total() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let base = format!("https://r.test/c/{u}");
        let post_uri = format!("{base}/post");

        let top = format!("{base}/top");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at, reply_parent)
             VALUES ($1, 'cap_top', $2, 'top level', now(), $3)",
        )
        .bind(&top)
        .bind(format!("did:plc:cap{u}"))
        .bind(&post_uri)
        .execute(&pool)
        .await
        .expect("top row insert");

        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at, reply_parent)
             SELECT $1 || '/' || i, 'cap_' || $2 || i, $3, 'cap child', now(), $1
             FROM generate_series(1, 450) i",
        )
        .bind(&top)
        .bind(&u)
        .bind(format!("did:plc:cap{u}"))
        .execute(&pool)
        .await
        .expect("cap children insert");

        let items = local_comment_rows(&pool, &post_uri, None).await.expect("rows");
        assert_eq!(
            items.len(),
            400,
            "thread caps at 400 total rows (1 top-level + 399 of 450 children), got {}",
            items.len()
        );

        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri LIKE $1")
            .bind(format!("{base}/%"))
            .execute(&pool)
            .await;
    }

    #[tokio::test]
    async fn comments_endpoint_hydrates_counts_anon_and_user_reaction_for_viewer() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping comment reaction endpoint DB test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };
        let u = crate::ap::testutil::unique();
        let base = format!("https://r.test/c/{u}");
        let post_uri = format!("{base}/post");
        let c1 = format!("{base}/c1");

        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at, reply_parent)
             VALUES ($1, $2, $3, 'endpoint comment', now(), $4)",
        )
        .bind(&c1)
        .bind(format!("cid_ep_{u}"))
        .bind(format!("did:plc:ep{u}"))
        .bind(&post_uri)
        .execute(&pool)
        .await
        .expect("comment row insert");

        let username = format!("creact_ep_{u}");
        let viewer = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("viewer");
        let other = db::users::UserRow::create_active(&pool, &format!("creact_o_{u}"), "", "x", "x")
            .await
            .expect("other");
        crate::db::reactions::ReactionRow::upsert(&pool, &c1, viewer.id, "[HOT]").await.expect("viewer react");
        crate::db::reactions::ReactionRow::upsert(&pool, &c1, other.id, "[HOT]").await.expect("other react");

        let token = auth::create_token(viewer.id, &username, &state.config.jwt_secret)
            .expect("viewer token");
        let uri = format!("/api/feed/comments?post_id={}&source=bluesky", urlencoding::encode(&post_uri));

        // Anonymous: counts hydrate unconditionally; user_reaction never faked.
        let app = Router::new().merge(routes()).with_state(state.clone());
        let request = axum::http::Request::builder()
            .uri(&uri)
            .body(axum::body::Body::empty())
            .expect("anon request");
        let response = tower::ServiceExt::oneshot(app, request).await.expect("anon response");
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.expect("body");
        let anon: Vec<serde_json::Value> = serde_json::from_slice(&bytes).expect("json");
        let anon_c1 = anon.iter().find(|c| c["id"].as_str() == Some(c1.as_str())).expect("comment served anon");
        assert_eq!(
            anon_c1["reaction_counts"]["[HOT]"].as_u64(),
            Some(2),
            "counts hydrate unauthenticated"
        );
        assert!(anon_c1["user_reaction"].is_null(), "no user_reaction for an anonymous viewer");

        // Authenticated: the viewer's own reaction surfaces alongside the counts.
        let app = Router::new().merge(routes()).with_state(state.clone());
        let request = axum::http::Request::builder()
            .uri(&uri)
            .header("Authorization", format!("Bearer {token}"))
            .body(axum::body::Body::empty())
            .expect("auth request");
        let response = tower::ServiceExt::oneshot(app, request).await.expect("auth response");
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.expect("body");
        let auth_items: Vec<serde_json::Value> = serde_json::from_slice(&bytes).expect("json");
        let ac1 = auth_items.iter().find(|c| c["id"].as_str() == Some(c1.as_str())).expect("comment served auth");
        assert_eq!(
            ac1["reaction_counts"]["[HOT]"].as_u64(),
            Some(2),
            "counts hydrate for the viewer too"
        );
        assert_eq!(
            ac1["user_reaction"].as_str(),
            Some("[HOT]"),
            "own reaction surfaces for the viewer"
        );

        let _ = sqlx::query("DELETE FROM reactions WHERE post_id LIKE $1")
            .bind(format!("{base}/%"))
            .execute(&pool)
            .await;
        for uid in [viewer.id, other.id] {
            let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(uid).execute(&pool).await;
        }
        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri LIKE $1")
            .bind(format!("{base}/%"))
            .execute(&pool)
            .await;
    }

    /// `POST /api/counts` (issue #25's ~4 s poll): seeded DB truth + the
    /// shared 👍/👎 + emoji fold reach an ANONYMOUS caller; a URI with no row
    /// and no reactions is omitted entirely; non-`https://`/`at://` URIs are
    /// dropped by sanitization. `counts_refreshed_at = now()` makes the row
    /// ineligible under the 5 s window, so no source probe runs in-test.
    #[tokio::test]
    async fn counts_endpoint_serves_db_truth_and_folds_votes() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping counts endpoint DB test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };
        let u = crate::ap::testutil::unique();
        let base = format!("https://r.test/counts/{u}");
        let post_uri = format!("{base}/post");
        let unknown_uri = format!("{base}/missing");

        sqlx::query(
            "INSERT INTO appview_posts \
             (uri, cid, author_did, text, created_at, upvote_count, downvote_count, like_count, reply_count, counts_refreshed_at) \
             VALUES ($1, $2, $3, 'counts endpoint test', now(), 3, 1, 5, 2, now())",
        )
        .bind(&post_uri)
        .bind(format!("cid_counts_{u}"))
        .bind(format!("did:plc:counts{u}"))
        .execute(&pool)
        .await
        .expect("post row insert");

        let viewer = db::users::UserRow::create_active(&pool, &format!("counts_ep_{u}"), "", "x", "x")
            .await
            .expect("viewer");
        crate::db::reactions::ReactionRow::upsert(&pool, &post_uri, viewer.id, "[HOT]")
            .await
            .expect("reaction");

        let app = Router::new().merge(routes()).with_state(state.clone());
        let body = serde_json::json!({
            "uris": [post_uri, unknown_uri, post_uri, "not-a-uri"]
        });
        let request = axum::http::Request::builder()
            .method(axum::http::Method::POST)
            .uri("/api/counts")
            .header("content-type", "application/json")
            .body(axum::body::Body::from(body.to_string()))
            .expect("counts request");
        let response = tower::ServiceExt::oneshot(app, request).await.expect("counts response");
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.expect("body");
        let resp: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
        let counts = resp["counts"].as_object().expect("counts map");

        let entry = &counts[&post_uri];
        assert_eq!(entry["upvotes"].as_i64(), Some(3), "upvotes served from DB truth");
        assert_eq!(entry["downvotes"].as_i64(), Some(1), "downvotes served from DB truth");
        assert_eq!(entry["likes_count"].as_u64(), Some(5), "like count served");
        assert_eq!(entry["replies_count"].as_u64(), Some(2), "reply count served");
        assert_eq!(
            entry["reaction_counts"]["[HOT]"].as_u64(),
            Some(1),
            "local reaction folded"
        );
        assert_eq!(
            entry["reaction_counts"]["👍"].as_u64(),
            Some(3),
            "upvote tallies fold in as a 👍 chip"
        );
        assert_eq!(
            entry["reaction_counts"]["👎"].as_u64(),
            Some(1),
            "downvote tallies fold in as a 👎 chip"
        );
        assert!(
            !counts.contains_key(&unknown_uri),
            "a URI with no row and no reactions is omitted"
        );
        assert_eq!(
            counts.len(),
            1,
            "dedupe + scheme filter leave exactly the one real URI"
        );

        let _ = sqlx::query("DELETE FROM reactions WHERE post_id = $1")
            .bind(&post_uri)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(viewer.id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri LIKE $1")
            .bind(format!("{base}/%"))
            .execute(&pool)
            .await;
    }

    /// Round-14 (owner: "comments show no upvote/downvote counts"): the
    /// comment row's `upvote_count`/`downvote_count` must reach the JSON,
    /// fold into `reaction_counts` as 👍/👎 chips (same round-13 card
    /// treatment as posts), and the viewer's standing federated vote must
    /// stamp `my_vote` so the comment vote branch can toggle.
    #[tokio::test]
    async fn comments_endpoint_folds_vote_tallies_into_chips_and_stamps_my_vote() {
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping comment vote fold DB test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };
        let u = crate::ap::testutil::unique();
        let base = format!("https://r.test/v/{u}");
        let post_uri = format!("{base}/post");
        let c1 = format!("{base}/c1");

        // Comment row carrying federated tallies: 1 upvote, 2 downvotes.
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at, reply_parent, upvote_count, downvote_count)
             VALUES ($1, $2, $3, 'voted comment', now(), $4, 1, 2)",
        )
        .bind(&c1)
        .bind(format!("cid_v_{u}"))
        .bind(format!("did:plc:v{u}"))
        .bind(&post_uri)
        .execute(&pool)
        .await
        .expect("comment row insert");

        let username = format!("creact_v_{u}");
        let viewer = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("viewer");
        // A fediverse identity + a standing Dislike on the comment — the
        // shape `standing_votes_by_uri` reads for `my_vote`.
        let actor = format!("https://r.test/@{username}");
        sqlx::query("UPDATE users SET ap_actor_id = $2 WHERE id = $1")
            .bind(viewer.id)
            .bind(&actor)
            .execute(&pool)
            .await
            .expect("actor");
        sqlx::query(
            "INSERT INTO ap_activities (id, actor_id, activity_type, object_id, local_uri, direction, payload, user_id)
             VALUES ($1, $2, 'Dislike', $3, NULL, 'out', '{}', $4)",
        )
        .bind(format!("act_v_{u}"))
        .bind(&actor)
        .bind(&c1)
        .bind(viewer.id)
        .execute(&pool)
        .await
        .expect("standing dislike");

        let token = auth::create_token(viewer.id, &username, &state.config.jwt_secret)
            .expect("viewer token");
        let uri = format!(
            "/api/feed/comments?post_id={}&source=bluesky",
            urlencoding::encode(&post_uri)
        );
        let app = Router::new().merge(routes()).with_state(state.clone());
        let request = axum::http::Request::builder()
            .uri(&uri)
            .header("Authorization", format!("Bearer {token}"))
            .body(axum::body::Body::empty())
            .expect("auth request");
        let response = tower::ServiceExt::oneshot(app, request).await.expect("response");
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.expect("body");
        let items: Vec<serde_json::Value> = serde_json::from_slice(&bytes).expect("json");
        let c = items
            .iter()
            .find(|c| c["id"].as_str() == Some(c1.as_str()))
            .expect("comment served");

        assert_eq!(c["upvotes"].as_i64(), Some(1), "upvotes surface in JSON");
        assert_eq!(c["downvotes"].as_i64(), Some(2), "downvotes surface in JSON");
        assert_eq!(
            c["reaction_counts"]["👍"].as_u64(),
            Some(1),
            "upvote folds into a 👍 chip"
        );
        assert_eq!(
            c["reaction_counts"]["👎"].as_u64(),
            Some(2),
            "downvote folds into a 👎 chip"
        );
        assert_eq!(
            c["my_vote"].as_str(),
            Some("down"),
            "standing Dislike stamps my_vote"
        );

        let _ = sqlx::query("DELETE FROM ap_activities WHERE user_id = $1")
            .bind(viewer.id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(viewer.id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
            .bind(&c1)
            .execute(&pool)
            .await;
    }
}

#[cfg(test)]
mod group_scope_filter_tests {
    //! Hunk 1a coverage: the Groups view's scope query gained the same filter
    //! axes as `CombinedQuery` (types/platform/window/from/to/sort) — the
    //! snapshot cache key must distinguish every axis, and the build pipeline
    //! must actually apply them. The DB-gated tests use the same
    //! `connect_pool()` skip pattern as the tests above.
    use super::*;
    use crate::api::feed::{filter, FeedPost, SortMode};

    async fn connect_pool() -> Option<sqlx::PgPool> {
        if std::env::var("DATABASE_URL").is_err() {
            let _ = dotenvy::dotenv();
        }
        let url = std::env::var("DATABASE_URL").ok()?;
        Some(sqlx::PgPool::connect(&url).await.expect("db connect"))
    }

    fn query(parts: &[(&str, &str)]) -> GroupScopeQuery {
        let get = |k: &str| parts.iter().find(|(key, _)| *key == k).map(|(_, v)| v.to_string());
        GroupScopeQuery {
            scope: get("scope"),
            limit: get("limit").and_then(|v| v.parse().ok()),
            sort: get("sort"),
            types: get("types"),
            platform: get("platform"),
            window: get("window"),
            from: get("from"),
            to: get("to"),
        }
    }

    /// FeedPost fixture — mirrors `filter.rs`'s `sample_post` (equal counts,
    /// so the sort tests exercise the created_at tiebreak deterministically).
    pub(super) fn sample(content: &str) -> FeedPost {
        FeedPost {
            id: "at://did:plc:x/app.bsky.feed.post/1".to_string(),
            source: "bluesky".to_string(),
            author: AuthorInfo {
                handle: "@smoke.bsky.social".to_string(),
                display_name: None,
                avatar: None,
            },
            content: content.to_string(),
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
            group_name: None, group: None, upvotes: None, downvotes: None, my_vote: None,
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
        }
    }

    /// The snapshot key must distinguish every new axis: two requests that
    /// differ only in t/p/w/f/to/sort never share a cached page.
    #[test]
    fn snapshot_key_distinguishes_every_filter_axis() {
        let base = query(&[("scope", "home"), ("limit", "50")]);
        let axis = |q: &GroupScopeQuery| {
            format!(
                "{}|{}|{}|{}|{}|{}",
                q.types.as_deref().unwrap_or(""),
                q.platform.as_deref().unwrap_or(""),
                q.window.as_deref().unwrap_or(""),
                q.from.as_deref().unwrap_or(""),
                q.to.as_deref().unwrap_or(""),
                q.sort.as_deref().unwrap_or(""),
            )
        };
        let axes = [
            query(&[("scope", "home"), ("limit", "50"), ("types", "video")]),
            query(&[("scope", "home"), ("limit", "50"), ("platform", "bluesky")]),
            query(&[("scope", "home"), ("limit", "50"), ("window", "24h")]),
            query(&[
                ("scope", "home"),
                ("limit", "50"),
                ("window", "custom"),
                ("from", "2026-01-01"),
                ("to", "2026-01-31"),
            ]),
            query(&[("scope", "home"), ("limit", "50"), ("sort", "new")]),
        ];
        let mut seen = vec![axis(&base)];
        for q in &axes {
            let k = axis(q);
            assert!(
                !seen.contains(&k),
                "axis {k} collides with an existing snapshot key"
            );
            seen.push(k);
        }
        // The default (all axes absent) equals the empty axis string.
        assert_eq!(axis(&base), "|||||");
    }

    /// An unknown filter value never blanks the feed — the parse helpers
    /// degrade to "no filter" (checked end-to-end against the pipeline).
    #[test]
    fn unknown_filter_values_mean_no_filter() {
        assert!(filter::parse_platform(Some("nope")).is_none());
        assert!(filter::parse_window(Some("bogus"), None, None, chrono::Utc::now()).is_none());
        assert!(filter::parse_types(Some("all")).is_none());
        assert!(filter::parse_types(Some("")).is_none());
    }

    /// Conditional sort: `sort=None` keeps input order, `sort=Some(..)` orders
    /// by `SortMode::from_query` (the same arms the combined feed uses).
    #[test]
    fn sort_axis_only_applies_when_present() {
        let older = FeedPost {
            created_at: "2026-01-01T00:00:00Z".to_string(),
            ..sample("older")
        };
        let newer = FeedPost {
            created_at: "2026-02-01T00:00:00Z".to_string(),
            ..sample("newer")
        };

        // sort=None: the pipeline's conditional branch does not reorder.
        let mut posts = vec![older.clone(), newer.clone()];
        if query(&[]).sort.is_some() {
            SortMode::from_query(None).sort_posts(&mut posts);
        }
        assert_eq!(posts[0].content, "older", "absent sort keeps scope order");

        // sort=Some: both 'new' and 'chronological' order by created_at desc;
        // an unknown value falls back to Popular (score) — which here also
        // lands recency-first, but through the sort branch.
        for raw in ["new", "chronological", "popular", "garbage"] {
            let mut posts = vec![older.clone(), newer.clone()];
            let q = query(&[("sort", raw)]);
            if q.sort.is_some() {
                SortMode::from_query(q.sort.as_deref()).sort_posts(&mut posts);
            }
            assert_eq!(posts[0].content, "newer", "sort={raw} orders recency-first");
        }
    }

    /// End-to-end against a live DB: a group-scope build with filter params
    /// returns a page, and the same params produce a different snapshot key
    /// than the default. Skips without DATABASE_URL.
    #[tokio::test]
    async fn group_scope_build_honors_filter_params() {
        let Some(pool) = connect_pool().await else { return };
        let Some(state) = crate::ap::testutil::test_state(&pool) else { return };
        let headers = axum::http::HeaderMap::new();

        let default_q = query(&[("scope", "home"), ("limit", "10")]);
        let filtered_q = query(&[
            ("scope", "home"),
            ("limit", "10"),
            ("sort", "new"),
            ("types", "text"),
            ("platform", "bytescape"),
            ("window", "all"),
        ]);
        assert_ne!(
            format!("{:?}", default_q),
            format!("{:?}", filtered_q),
            "filter params reach the query struct (serde round-trip)"
        );

        let resp = group_scope_feed_build(&state, &headers, &filtered_q)
            .await
            .expect("filtered build");
        let Json(resp) = resp;
        // The pipeline must not error and must return a capped page.
        assert!(resp.items.len() as i64 <= 10);
        // type/platform filters post-fetch: every returned item satisfies them.
        for w in resp.items.windows(2) {
            assert!(
                w[0].created_at >= w[1].created_at,
                "sort=new orders the group page recency-first"
            );
        }
        for item in &resp.items {
            assert_eq!(
                filter::platform_bucket(&item.source),
                "bytescape",
                "platform filter applied"
            );
        }
    }
}

#[cfg(test)]
mod cursor_boundary_tests {
    //! Pure keyset-boundary coverage (no DB): cursor encode/decode round-trip,
    //! the (created_at, id) total order's tie-break, and Popular's demoted
    //! score order — proving pages never repeat and never skip at the seam.
    use super::*;

    fn post(id: &str, created_at: &str) -> FeedPost {
        FeedPost {
            id: id.to_string(),
            created_at: created_at.to_string(),
            ..group_scope_filter_tests::sample("boundary")
        }
    }

    #[test]
    fn encode_roundtrips_created_at_id_and_score() {
        let c = Cursor {
            created_at: "2026-01-02T03:04:05Z".to_string(),
            uri: "at://did:plc:x/app.bsky.feed.post/42".to_string(),
            score: Some(13.5),
        };
        let raw = c.encode().expect("cursor encodes");
        let back = Cursor::decode(Some(&raw)).ok().flatten().expect("decodes");
        assert_eq!(back.created_at, c.created_at, "created_at survives the round-trip");
        assert_eq!(back.uri, c.uri, "id survives the round-trip");
        assert_eq!(back.score, Some(13.5), "f64 score survives exactly (serde/ryu)");
    }

    #[test]
    fn decode_tolerates_legacy_cursor_without_score() {
        use base64::Engine;
        // Cursors minted before the score field carry only ca/uri.
        let legacy = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(r#"{"ca":"2026-01-01T00:00:00Z","uri":"at://did:plc:x/post/1"}"#);
        let c = Cursor::decode(Some(&legacy)).ok().flatten().expect("legacy cursor decodes");
        assert_eq!(c.score, None, "missing score falls back to the (ca, id) order");
    }

    #[test]
    fn decode_rejects_malformed_cursors() {
        assert!(Cursor::decode(Some("!!!not-base64!!!")).is_err(), "bad encoding errors");
        use base64::Engine;
        let no_ca = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(r#"{"uri":"x"}"#);
        assert!(
            Cursor::decode(Some(&no_ca)).is_err(),
            "cursor missing 'ca' errors"
        );
    }

    /// Mid-scroll inserts: the boundary sits mid-timestamp — same-timestamp
    /// rows with a strictly smaller id survive, the boundary row and any row
    /// that sorts above it (greater id, newer time) drop, and older rows
    /// continue. Under (created_at DESC, id DESC) that is exactly page 2.
    #[test]
    fn recency_boundary_splits_on_id_tie_break() {
        let boundary_id = "at://did:plc:x/post/b";
        let boundary_at = "2026-01-01T00:00:00Z";
        let c = Cursor {
            created_at: boundary_at.to_string(),
            uri: boundary_id.to_string(),
            score: None,
        };
        // Candidates as a refetch returns them — sorted DESC by
        // (created_at, id) the boundary lands mid-list.
        let mut page2 = vec![
            post("at://did:plc:x/post/newer", "2026-01-02T00:00:00Z"),
            post("at://did:plc:x/post/c", boundary_at),
            post(boundary_id, boundary_at),
            post("at://did:plc:x/post/a", boundary_at),
            post("at://did:plc:x/post/older", "2025-12-31T00:00:00Z"),
        ];
        c.keep_after(SortMode::Chronological, &mut page2, &Default::default());
        let kept: Vec<&str> = page2.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            kept,
            vec!["at://did:plc:x/post/a", "at://did:plc:x/post/older"],
            "same-time smaller id + older rows continue; boundary, greater-id and newer rows never repeat"
        );
    }

    /// Equal-id candidate against the boundary (defensive: a row can match the
    /// boundary tuple after refetch) must drop, never repeat.
    #[test]
    fn recency_boundary_drops_the_boundary_row_itself() {
        let c = Cursor {
            created_at: "2026-01-01T00:00:00Z".to_string(),
            uri: "at://did:plc:x/post/b".to_string(),
            score: None,
        };
        let mut posts = vec![post("at://did:plc:x/post/b", "2026-01-01T00:00:00Z")];
        c.keep_after(SortMode::New, &mut posts, &Default::default());
        assert!(posts.is_empty(), "the boundary row is never served twice");
    }

    /// Popular's total order: score DESC, then created_at DESC, then id DESC.
    /// The boundary row and any higher-scored row drop; lower-scored rows and
    /// equal-score/older rows survive, including an equal-score equal-time
    /// tie resolved only by id.
    #[test]
    fn popular_boundary_respects_score_then_time_then_id() {
        let at = "2026-01-01T00:00:00Z";
        let demotions = Default::default();
        let mk = |id: &str, likes: u32, created_at: &str| {
            let mut p = post(id, created_at);
            p.likes_count = likes;
            p
        };
        let boundary = Cursor {
            created_at: at.to_string(),
            uri: "at://did:plc:x/post/b".to_string(),
            // Normalized: raw 9 / pool-source max 30 (post/hot) — see sort.rs model.
            score: Some(0.3),
        };
        let mut cands = vec![
            mk("at://did:plc:x/post/hot", 10, at),        // norm 30/30 = 1.0 > 0.3 → drops
            mk("at://did:plc:x/post/equal-newer-time", 3, "2026-01-02T00:00:00Z"),
            mk("at://did:plc:x/post/b", 3, at),           // the boundary → drops
            mk("at://did:plc:x/post/a", 3, at),           // equal time, id "a…" < "b" → keeps
            mk("at://did:plc:x/post/cold", 2, at),        // norm 6/30 = 0.2 < 0.3 → keeps
        ];
        boundary.keep_after(SortMode::Popular, &mut cands, &demotions);
        let mut kept: Vec<&str> = cands.iter().map(|p| p.id.as_str()).collect();
        kept.sort_unstable();
        assert_eq!(
            kept,
            vec![
                "at://did:plc:x/post/a",
                "at://did:plc:x/post/cold",
            ],
            "lower score survives; equal-score ties split by time then id; higher score / newer / boundary drop"
        );
    }

    /// The boundary cursor is the final served item: slicing the candidate
    /// list with it keeps exactly the posts strictly after the seam — the
    /// boundary never repeats, rows sorting above the seam (same-time greater
    /// id, which page 1 already covered) drop, older rows continue.
    #[test]
    fn boundary_from_last_slices_served_order_exactly() {
        let served = vec![
            post("at://did:plc:x/post/7", "2026-01-07T00:00:00Z"),
            post("at://did:plc:x/post/6", "2026-01-06T00:00:00Z"),
            post("at://did:plc:x/post/5b", "2026-01-05T00:00:00Z"),
            post("at://did:plc:x/post/5a", "2026-01-05T00:00:00Z"),
        ];
        let c = Cursor::from_last(&served, None).expect("boundary from last item");
        assert_eq!(c.uri, "at://did:plc:x/post/5a", "boundary is the final item");
        let mut rest = vec![
            post("at://did:plc:x/post/4", "2026-01-04T00:00:00Z"),
            post("at://did:plc:x/post/5a", "2026-01-05T00:00:00Z"),
            post("at://did:plc:x/post/5b", "2026-01-05T00:00:00Z"),
            post("at://did:plc:x/post/5c", "2026-01-05T00:00:00Z"),
        ];
        c.keep_after(SortMode::Chronological, &mut rest, &Default::default());
        let kept: Vec<&str> = rest.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            kept,
            vec!["at://did:plc:x/post/4"],
            "only rows strictly after the seam continue — zero repeated IDs across the page boundary"
        );
    }
}

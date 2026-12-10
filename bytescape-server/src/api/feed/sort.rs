//! Sort modes for the feed.
//!
//! Each sort mode is a different ORDER BY, not a different code path.
//!
//! # Popular scoring model (issue #81)
//!
//! The in-memory Popular ordering ranks by **normalized** engagement:
//!
//! ```text
//! raw(p)        = likes * 3 + shares * 2 + replies        (u64)
//! norm(p)       = raw(p) / max raw among candidate posts sharing p.source
//!                  (0.0 when the source pool's max is 0)
//! ranked score  = norm(p) * demotions.weight(p)           (f64)
//! total order   = ranked score DESC → created_at DESC → id DESC
//! ```
//!
//! Normalization is per-source (`FeedPost.source` = network), so a post's
//! rank reflects its engagement *relative to its own network* instead of
//! the raw audience size of whichever network it came from. Cross-network
//! rank is therefore never determined by raw counts alone (a network with
//! a bigger pool of high-count posts would otherwise bury every other
//! network). Within a single source the mapping is monotone, so the order
//! is identical to raw sorting when the feed is one network.
//!
//! Missing counts are zero-valued (`likes_count` etc. are `u32`): absent
//! engagement contributes `0` to `raw` — never a skipped or sentinel
//! value. A source pool whose members all have zero counts normalizes to
//! `0.0` for every member, so those posts order by recency (then id),
//! which is the documented degenerate case.
//!
//! The normalization pool is the **candidate pool the sort receives**.
//! The served page is a truncated slice of that pool, so the boundary
//! cursor's stored score is computed over a different (usually larger)
//! pool than the candidate batch a later page computes norms over. That
//! can shift normalized scores across page seams (rank-order drift,
//! bounded by pool maxima within one pool). Documented in
//! `docs/design/popular-cross-network-scoring.md`; within-page ordering
//! and the cursor's total order stay consistent, so pages never repeat or
//! skip a row.
//!
//! # Time windows
//!
//! `SortMode::Popular`'s SQL scan is limited to `POPULAR_WINDOW_HOURS`
//! (issue #81: DB-scanned rows and directly fetched rows must see the
//! equivalent window). Directly fetched candidates bypass the SQL scan
//! and are floored in memory by `apply_time_window_memory`, which uses
//! the same `POPULAR_WINDOW_HOURS` constant — the two windows cannot
//! drift apart.

use super::FeedPost;

/// The Popular time window in hours. Shared by `time_filter` (SQL scan)
/// and `apply_time_window_memory` (in-memory floor for directly fetched
/// candidates) so the two windows are the same number by construction.
pub const POPULAR_WINDOW_HOURS: i64 = 24;

/// Per-source maximum raw engagement used by the Popular normalization.
#[derive(Debug, Default)]
pub struct SourceNorms {
    max_raw: std::collections::HashMap<String, u64>,
}

impl SourceNorms {
    /// Build the per-source maxima over a candidate pool.
    pub fn from_posts(posts: &[FeedPost]) -> Self {
        let mut max_raw: std::collections::HashMap<String, u64> = std::collections::HashMap::new();
        for p in posts {
            let raw = Self::raw(p);
            let e = max_raw.entry(p.source.clone()).or_insert(0);
            if raw > *e {
                *e = raw;
            }
        }
        Self { max_raw }
    }

    /// Raw engagement score: `likes * 3 + shares * 2 + replies`.
    /// u64 so the well-attested u32 sum can never overflow.
    pub fn raw(p: &FeedPost) -> u64 {
        p.likes_count as u64 * 3 + p.shares_count as u64 * 2 + p.replies_count as u64
    }

    /// Normalized engagement in 0.0..=1.0: `raw / max raw` within this
    /// post's source. `0.0` when the source pool's max is 0 (all-zero).
    pub fn norm(&self, p: &FeedPost) -> f64 {
        let max = self.max_raw.get(&p.source).copied().unwrap_or(0);
        if max == 0 {
            0.0
        } else {
            Self::raw(p) as f64 / max as f64
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortMode {
    Popular,
    Chronological,
    New,
}

impl SortMode {
    /// Parse from query parameter.
    pub fn from_query(raw: Option<&str>) -> Self {
        match raw.unwrap_or("popular") {
            "chronological" => SortMode::Chronological,
            "new" => SortMode::New,
            _ => SortMode::Popular,
        }
    }

    /// Returns the SQL ORDER BY clause for AppView DB queries.
    pub fn order_by(&self) -> &'static str {
        match self {
            SortMode::Popular => "(COALESCE(like_count,0) * 3 + COALESCE(repost_count,0) * 2 + COALESCE(reply_count,0) * 1) DESC, created_at DESC NULLS LAST, uri DESC NULLS LAST",
            // `New` differs from Chronological only in source coverage;
            // both order by created_at so the in-memory sort and the SQL
            // order agree (keyset cursor pages compare (created_at, uri)).
            SortMode::Chronological | SortMode::New => "created_at DESC NULLS LAST, uri DESC NULLS LAST",
        }
    }

    /// Returns the time filter SQL fragment for AppView DB queries.
    /// `POPULAR_WINDOW_HOURS` and this fragment describe the same window —
    /// see `apply_time_window_memory` for the in-memory twin.
    pub fn time_filter(&self) -> &'static str {
        match self {
            SortMode::Popular => "AND created_at > now() - interval '24 hours'",
            _ => "",
        }
    }

    /// Sort posts in-memory by the selected mode.
    ///
    /// The Popular arm uses the normalized scoring model documented at the
    /// top of this file: per-source max normalization over `posts`.
    pub fn sort_posts(&self, posts: &mut [FeedPost]) {
        match self {
            SortMode::Popular => {
                let norms = SourceNorms::from_posts(posts);
                posts.sort_by(|a, b| {
                    norms
                        .norm(b)
                        .total_cmp(&norms.norm(a))
                        .then_with(|| b.created_at.cmp(&a.created_at))
                        // Stable total order: id breaks score/time ties so
                        // cursor pages never skip or repeat a boundary pair.
                        .then_with(|| b.id.cmp(&a.id))
                });
            }
            SortMode::Chronological | SortMode::New => {
                posts.sort_by(|a, b| {
                    b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id))
                });
            }
        }
    }

    /// Like `sort_posts`, but the Popular arm multiplies each post's
    /// normalized score by its rank-side demotion weight. Non-Popular arms
    /// behave identically to `sort_posts`. Demotion is multiplicative
    /// ranking only — a demoted post stays in the feed; its score just
    /// shrinks.
    pub fn sort_posts_ranked(
        &self,
        posts: &mut [FeedPost],
        demotions: &PopularDemotions,
    ) {
        match self {
            SortMode::Popular => {
                let norms = SourceNorms::from_posts(posts);
                posts.sort_by(|a, b| {
                    let score_a = norms.norm(a) * demotions.weight(&a.id);
                    let score_b = norms.norm(b) * demotions.weight(&b.id);
                    score_b
                        .total_cmp(&score_a)
                        .then_with(|| b.created_at.cmp(&a.created_at))
                        // Stable total order — see `sort_posts`.
                        .then_with(|| b.id.cmp(&a.id))
                });
            }
            SortMode::Chronological | SortMode::New => {
                posts.sort_by(|a, b| {
                    b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id))
                });
            }
        }
    }

    /// In-memory twin of `time_filter`'s SQL `POPULAR_WINDOW_HOURS`
    /// window, for directly fetched candidates that never touch the SQL
    /// scan (issue #81: equivalent DB/direct time windows).
    ///
    /// Only `Popular` floors: it is the only mode with a SQL time window.
    /// Mirrors `filter::apply_time_window`: no upper bound (future-dated
    /// rows pass SQL too); rows whose `created_at` fails to parse drop,
    /// because unparseable rows never exist in SQL to be selected.
    pub fn apply_time_window_memory(
        &self,
        posts: &mut Vec<FeedPost>,
        now: chrono::DateTime<chrono::Utc>,
    ) {
        if *self != SortMode::Popular {
            return;
        }
        let cutoff = now - chrono::Duration::hours(POPULAR_WINDOW_HOURS);
        posts.retain(|p| {
            // Own imported history is exempt from the freshness floor: the
            // viewer's linked archive must stay visible regardless of age
            // (visibility contract from fix(import) d4b1496f — the same
            // own-or-import predicate the feed's own-post retain uses).
            if p.is_own == Some(true)
                && p.matched_sources.iter().any(|m| m.kind == "import")
            {
                return true;
            }
            chrono::DateTime::parse_from_rfc3339(&p.created_at)
                .map(|t| t.with_timezone(&chrono::Utc) > cutoff)
                .unwrap_or(false)
        });
    }
}

/// Rank-side demotion weights for the Popular sort, keyed by post URI.
/// Posts absent from the map keep weight 1.0; this never excludes a post
/// from the feed.
#[derive(Debug, Clone, Default)]
pub struct PopularDemotions {
    weights: std::collections::HashMap<String, f64>,
}

impl PopularDemotions {
    /// Record (or overwrite) a post's multiplicative weight.
    pub fn insert(&mut self, uri: &str, weight: f64) {
        self.weights.insert(uri.to_string(), weight);
    }

    /// Chainable builder — mostly for tests.
    pub fn with_weight(mut self, uri: &str, weight: f64) -> Self {
        self.insert(uri, weight);
        self
    }

    /// Weight for one post; posts absent from the map keep 1.0.
    pub fn weight(&self, uri: &str) -> f64 {
        self.weights.get(uri).copied().unwrap_or(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::feed::group_scope_filter_tests;

    fn post(id: &str, source: &str, created_at: &str, likes: u32) -> FeedPost {
        FeedPost {
            id: id.to_string(),
            source: source.to_string(),
            created_at: created_at.to_string(),
            likes_count: likes,
            ..group_scope_filter_tests::sample("sort-unit")
        }
    }

    fn ids(posts: &[FeedPost]) -> Vec<&str> {
        posts.iter().map(|p| p.id.as_str()).collect()
    }

    /// Issue #81's core fixture: a network with a smaller raw audience
    /// must not be buried by a network with a bigger raw audience. Raw
    /// ordering would be [big, small, b]; normalized orders the 1.0 tie
    /// (big, b) by recency, then the 0.5 post.
    #[test]
    fn cross_network_raw_size_does_not_dominate_rank() {
        let mut posts = vec![
            post("netA-big", "bluesky", "2026-01-01T00:00:00Z", 100),   // raw 300
            post("netA-small", "bluesky", "2026-01-03T00:00:00Z", 50), // raw 150
            post("netB", "mastodon", "2026-01-02T00:00:00Z", 10),      // raw 30
        ];
        SortMode::Popular.sort_posts(&mut posts);
        assert_eq!(
            ids(&posts),
            vec!["netB", "netA-big", "netA-small"],
            "netB (raw 30) ranks above netA-small (raw 150): cross-network rank is relative to each source's own pool, not raw audience size"
        );
    }

    /// Within one source, normalization is monotone in raw score, so the
    /// single-network ordering is unchanged by the fix.
    #[test]
    fn single_source_order_stays_raw_monotone() {
        let mut posts = vec![
            post("a", "bluesky", "2026-01-01T00:00:00Z", 100),
            post("b", "bluesky", "2026-01-02T00:00:00Z", 50),
            post("c", "bluesky", "2026-01-03T00:00:00Z", 10),
        ];
        SortMode::Popular.sort_posts(&mut posts);
        assert_eq!(
            ids(&posts),
            vec!["a", "b", "c"],
            "within a source, normalization is monotone: raw order preserved"
        );
    }

    /// All-zero engagement pool: every norm is 0.0, so order falls through
    /// to created_at DESC (then id DESC) — the documented degenerate case.
    #[test]
    fn zero_engagement_pool_ranks_by_recency() {
        let mut posts = vec![
            post("old", "bluesky", "2026-01-01T00:00:00Z", 0),
            post("new", "bluesky", "2026-01-03T00:00:00Z", 0),
            post("mid", "bluesky", "2026-01-02T00:00:00Z", 0),
        ];
        SortMode::Popular.sort_posts(&mut posts);
        assert_eq!(
            ids(&posts),
            vec!["new", "mid", "old"],
            "all-zero pool: norms tie at 0.0, recency decides"
        );
    }

    /// Demotion weights multiply the *normalized* score, so a demoted
    /// source-top post can rank below a non-demotion mid-pool post.
    #[test]
    fn demotion_applies_after_normalization() {
        let mut posts = vec![
            post("a1", "bluesky", "2026-01-01T00:00:00Z", 100), // norm 1.0
            post("a2", "bluesky", "2026-01-02T00:00:00Z", 50),  // norm 0.5
            post("b1", "mastodon", "2026-01-03T00:00:00Z", 10), // norm 1.0
        ];
        let demotions = PopularDemotions::default().with_weight("a1", 0.4);
        SortMode::Popular.sort_posts_ranked(&mut posts, &demotions);
        assert_eq!(
            ids(&posts),
            vec!["b1", "a2", "a1"],
            "a1: 1.0 * 0.4 = 0.4 < a2: 0.5 * 1.0 = 0.5 < b1: 1.0 * 1.0"
        );
    }

    /// Issue #81: equivalent DB/direct time windows. The in-memory floor
    /// drops rows outside `POPULAR_WINDOW_HOURS` under Popular, is a
    /// no-op for recency sorts, and the SQL fragment describes the same
    /// window.
    #[test]
    fn popular_time_floor_matches_db_window() {
        let now = chrono::Utc::now();
        let hours_ago = |h: i64| (now - chrono::Duration::hours(h)).to_rfc3339();
        let fresh = post("fresh", "bluesky", &hours_ago(1), 5);
        let stale = post("stale", "bluesky", &hours_ago(25), 99);
        let unparseable = post("badts", "bluesky", "", 5);

        let mut posts = vec![fresh.clone(), stale.clone(), unparseable.clone()];
        SortMode::Popular.apply_time_window_memory(&mut posts, now);
        assert_eq!(
            ids(&posts),
            vec!["fresh"],
            "25h-old row drops under Popular's floor; unparseable created_at drops (never selectable in SQL)"
        );

        let mut chrono_posts = vec![fresh, stale, unparseable];
        SortMode::Chronological.apply_time_window_memory(&mut chrono_posts, now);
        assert_eq!(
            chrono_posts.len(),
            3,
            "recency sorts have no SQL time window: the floor is a no-op"
        );

        assert_eq!(POPULAR_WINDOW_HOURS, 24);
        assert!(
            SortMode::Popular
                .time_filter()
                .contains(&format!("interval '{} hours'", POPULAR_WINDOW_HOURS)),
            "SQL time_filter window == in-memory floor window (both {} h)",
            POPULAR_WINDOW_HOURS
        );
    }

    /// fix(import): the viewer's own imported archive keeps its visibility
    /// contract under Popular — a 30-day-old own Mastodon history row must
    /// survive the popularity freshness floor, while non-own rows still drop.
    #[test]
    fn popular_floor_exempts_own_imported_history() {
        let now = chrono::Utc::now();
        let hours_ago = |h: i64| (now - chrono::Duration::hours(h)).to_rfc3339();
        let mut stale_own = post("own-import", "mastodon", &hours_ago(30 * 24), 0);
        stale_own.is_own = Some(true);
        stale_own.matched_sources.push(crate::api::feed::SourceMatch {
            label: "Imported history".to_string(),
            kind: "import".to_string(),
            rank: 1,
        });
        let stale_network = post("stale-network", "bluesky", &hours_ago(25), 99);

        let mut posts = vec![stale_own, stale_network];
        SortMode::Popular.apply_time_window_memory(&mut posts, now);
        assert_eq!(
            ids(&posts),
            vec!["own-import"],
            "own imported history survives the floor; network rows keep the 24h cutoff"
        );
    }
}

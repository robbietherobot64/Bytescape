//! Sort modes for the feed.
//!
//! Each sort mode is a different ORDER BY, not a different code path.

use super::FeedPost;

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
    pub fn time_filter(&self) -> &'static str {
        match self {
            SortMode::Popular => "AND created_at > now() - interval '24 hours'",
            _ => "",
        }
    }

    /// Sort posts in-memory by the selected mode.
    pub fn sort_posts(&self, posts: &mut [FeedPost]) {
        match self {
            SortMode::Popular => {
                posts.sort_by(|a, b| {
                    let score_a = a.likes_count * 3 + a.shares_count * 2 + a.replies_count;
                    let score_b = b.likes_count * 3 + b.shares_count * 2 + b.replies_count;
                    score_b
                        .cmp(&score_a)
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

    /// Like `sort_posts`, but the Popular arm multiplies each post's raw
    /// score by its rank-side demotion weight. Non-Popular arms behave
    /// identically to `sort_posts`. Demotion is multiplicative ranking only
    /// — a demoted post stays in the feed; its score just shrinks.
    pub fn sort_posts_ranked(
        &self,
        posts: &mut [FeedPost],
        demotions: &PopularDemotions,
    ) {
        match self {
            SortMode::Popular => {
                posts.sort_by(|a, b| {
                    let score_a = (a.likes_count * 3 + a.shares_count * 2 + a.replies_count)
                        as f64
                        * demotions.weight(&a.id);
                    let score_b = (b.likes_count * 3 + b.shares_count * 2 + b.replies_count)
                        as f64
                        * demotions.weight(&b.id);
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

//! Cursor-based pagination for the feed.
//!
//! Cursors are base64-encoded JSON: `{"ca":"<created_at>","uri":"<uri>"}`
//! plus `{"s":<score>}` when the boundary was taken under the Popular
//! sort — the demoted score is part of that sort's total order, so the
//! next page can resume exactly where the previous one stopped.

use super::FeedPost;
use std::cmp::Ordering;

#[derive(Debug, Clone)]
pub struct Cursor {
    pub created_at: String,
    pub uri: String,
    /// Boundary score under Popular's ranked ordering; `None` for
    /// recency cursors (and for legacy cursors that predate scores).
    pub score: Option<f64>,
}

impl Cursor {
    /// Decode a base64 cursor from the query string.
    pub fn decode(raw: Option<&str>) -> Result<Option<Self>, crate::error::AppError> {
        let Some(raw) = raw else {
            return Ok(None);
        };
        use base64::Engine;
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(raw)
            .map_err(|_| crate::error::AppError::BadRequest("Invalid cursor encoding".into()))?;
        let obj: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|_| crate::error::AppError::BadRequest("Invalid cursor JSON".into()))?;
        let ca = obj
            .get("ca")
            .and_then(|v| v.as_str())
            .ok_or_else(|| crate::error::AppError::BadRequest("Cursor missing 'ca'".into()))?;
        let uri = obj
            .get("uri")
            .and_then(|v| v.as_str())
            .ok_or_else(|| crate::error::AppError::BadRequest("Cursor missing 'uri'".into()))?;
        // Optional: legacy cursors and recency cursors carry no score.
        let score = obj
            .get("s")
            .and_then(|v| v.as_f64());
        Ok(Some(Cursor {
            created_at: ca.to_string(),
            uri: uri.to_string(),
            score,
        }))
    }

    /// Encode cursor to base64 for the response.
    pub fn encode(&self) -> Option<String> {
        let payload = match self.score {
            Some(s) => serde_json::json!({"ca": self.created_at, "uri": self.uri, "s": s}),
            None => serde_json::json!({"ca": self.created_at, "uri": self.uri}),
        };
        use base64::Engine;
        Some(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload.to_string()))
    }

    /// Build a cursor from the boundary post — the last post in the list
    /// under its final served order. `boundary_score` is the post's
    /// demoted score when serving Popular (the cursor only carries a
    /// score for that sort); pass `None` for recency sorts.
    pub fn from_last(posts: &[FeedPost], boundary_score: Option<f64>) -> Option<Self> {
        let boundary = posts.last()?;
        Some(Cursor {
            created_at: boundary.created_at.clone(),
            uri: boundary.id.clone(),
            score: boundary_score,
        })
    }

    /// Keyset retain for the post-sort candidate list: keep only posts
    /// that sort strictly *after* this cursor under `sort`'s total order
    /// (`normalized score` DESC → `created_at` DESC → `id` DESC for Popular;
    /// `created_at` DESC → `id` DESC for recency sorts). Called AFTER
    /// sorting so the boundary comparison matches the served order —
    /// dropping the overlap here guarantees pages never repeat.
    ///
    /// Popular's comparison must use the same per-source-normalized score
    /// as `sort_posts_ranked` (issue #81), so norms are rebuilt from the
    /// candidate pool passed in. The stored `self.score` was computed over
    /// the previous page's pool; see the pool-drift note in `sort.rs`.
    pub fn keep_after(&self, sort: super::SortMode, posts: &mut Vec<FeedPost>, demotions: &super::sort::PopularDemotions) {
        match sort {
            super::SortMode::Popular => {
                let boundary_score = self.score.unwrap_or(f64::NEG_INFINITY);
                let norms = super::sort::SourceNorms::from_posts(posts);
                posts.retain(|p| {
                    let score = norms.norm(p) * demotions.weight(&p.id);
                    match score.total_cmp(&boundary_score) {
                        Ordering::Less => true,
                        Ordering::Greater => false,
                        Ordering::Equal => match p.created_at.as_str().cmp(self.created_at.as_str()) {
                            Ordering::Less => true,
                            Ordering::Greater => false,
                            Ordering::Equal => p.id.as_str() < self.uri.as_str(),
                        },
                    }
                });
            }
            super::SortMode::Chronological | super::SortMode::New => {
                posts.retain(|p| {
                    (p.created_at.as_str(), p.id.as_str())
                        < (self.created_at.as_str(), self.uri.as_str())
                });
            }
        }
    }

    /// SQL condition for cursor-based pagination.
    pub fn sql_condition(&self) -> String {
        format!(
            "AND (created_at, uri) < ('{}'::timestamptz, '{}')",
            self.created_at.replace('\'', "''"),
            self.uri.replace('\'', "''")
        )
    }
}

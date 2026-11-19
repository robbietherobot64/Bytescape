-- migration name: counts_refreshed_at (count reconciliation freshness stamp)
-- purpose: the refresh-on-view reconciler (ap/public_feed.rs
--   `refresh_counts_for_posts`) re-fetches vote/comment counts from a post's
--   home instance, but it could not tell which posts it had already
--   reconciled. Every served page re-fetched the same head of the feed while
--   posts past the per-call budget NEVER reconciled (owner: a group post kept
--   showing 4 upvotes / 0 comments while its home instance had 36 / 11).
--   This stamp lets the reconciler skip recently-refreshed rows and spend its
--   budget on the most-stale ones first, so every served post converges.
--
-- Rebuildable: additive column + IF NOT EXISTS; re-running is a no-op.

ALTER TABLE appview_posts ADD COLUMN IF NOT EXISTS counts_refreshed_at TIMESTAMPTZ;

-- Eligibility scan for the reconciler: unreconciled rows first, then the
-- stalest reconciled ones.
CREATE INDEX IF NOT EXISTS idx_appview_posts_counts_refreshed
    ON appview_posts (counts_refreshed_at NULLS FIRST)
    WHERE reply_parent IS NULL;
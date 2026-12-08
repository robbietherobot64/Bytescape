-- Sweep Tier A support index (rewrite/v2, two-tier candidate query).
--
-- Tier A's author heuristic (posts whose author already has a labeled post)
-- built its hashed set with a parallel seq scan over all 4.24M rows on every
-- tick: measured 64.7s / 1.13M buffers inside the ~65-80s candidate query,
-- dominating the sweep cycle (prod EXPLAIN ANALYZE, 2026-12-01). The partial
-- index reduces that set build to an index-only scan of labeled rows alone.
-- Idempotent: run_migrations re-runs the whole batch on every boot, and a
-- fresh or missing index costs one write-blocking build, once (067 precedent).
CREATE INDEX IF NOT EXISTS idx_appview_posts_labeled_author
    ON appview_posts (author_did)
    INCLUDE (uri)
    WHERE labels IS NOT NULL
      AND NOT labels = '[]'::jsonb
      AND uri LIKE 'at://did:%/app.bsky.feed.post/%';

-- Query plans over appview_posts order by `created_at DESC NULLS LAST`; the
-- previous indexes declared plain `DESC`, which in Postgres means NULLS
-- FIRST. The order mismatch kept the planner in scan+sort mode (measured:
-- 29-33s statements; feeds are early-stop walks only when the index order
-- matches the ORDER BY exactly).
DROP INDEX IF EXISTS idx_appview_posts_created_uri;
CREATE INDEX IF NOT EXISTS idx_appview_posts_created_uri
    ON appview_posts (created_at DESC NULLS LAST, uri DESC NULLS LAST)
    WHERE (reply_parent IS NULL AND text IS NOT NULL AND text <> '');

DROP INDEX IF EXISTS idx_appview_posts_created;
CREATE INDEX IF NOT EXISTS idx_appview_posts_created
    ON appview_posts (created_at DESC NULLS LAST);

DROP INDEX IF EXISTS idx_appview_posts_author_did_created;
CREATE INDEX IF NOT EXISTS idx_appview_posts_author_did_created
    ON appview_posts (author_did, created_at DESC NULLS LAST)
    WHERE (reply_parent IS NULL AND text IS NOT NULL AND text <> '');

-- Resolver lookup (handle-missing posts) must be an index, never a scan.
CREATE INDEX IF NOT EXISTS idx_appview_posts_unresolved
    ON appview_posts (author_did)
    WHERE (author_handle IS NULL AND author_did IS NOT NULL);

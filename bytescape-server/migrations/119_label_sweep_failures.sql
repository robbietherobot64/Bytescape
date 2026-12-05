-- Label sweep failure tracking + label-firehose cursor (rewrite/v2).
--
-- 1. label_check_attempts / label_dead: getPosts failures previously left a
--    row labels IS NULL forever with no record of the failure. Attempts bump
--    per sweep tick a row stays unresolved (absent from a 200/4xx getPosts
--    answer); at 8 the row is marked dead and excluded from the sweep so one
--    permanently-bad row can never churn the candidate window again.
--    Idempotent: run_migrations re-runs the whole batch on every boot.
ALTER TABLE appview_posts
    ADD COLUMN IF NOT EXISTS label_check_attempts INT NOT NULL DEFAULT 0;
ALTER TABLE appview_posts
    ADD COLUMN IF NOT EXISTS label_dead BOOLEAN NOT NULL DEFAULT false;

-- 2. Sweep candidate index: the sweep predicate (NULL labels, live rows,
--    at:// posts) over a 3.67M-row table with no 7-day cap. Partial index
--    keeps only pending rows; shrinks toward empty as the backlog drains.
CREATE INDEX IF NOT EXISTS idx_appview_posts_label_sweep
    ON appview_posts (created_at DESC)
    WHERE labels IS NULL
      AND NOT label_dead
      AND uri LIKE 'at://did:%/app.bsky.feed.post/%';

-- 3. Label-firehose cursor (com.atproto.sync.subscribeLabels): same shape as
--    appview_cursor — single fixed row, id = 1.
CREATE TABLE IF NOT EXISTS appview_label_cursor (
    id SMALLINT PRIMARY KEY CHECK (id = 1),
    cursor BIGINT NOT NULL DEFAULT 0,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
INSERT INTO appview_label_cursor (id) VALUES (1) ON CONFLICT DO NOTHING;

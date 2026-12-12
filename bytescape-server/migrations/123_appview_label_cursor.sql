-- Label-firehose cursor for the appview label consumer (issues #8/#101).
--
-- The consumer (appview/label_consumer.rs) resumes the label event stream
-- from the position stored here. Single-row table, row id = 1; the consumer
-- reads it with `unwrap_or(0)` and only ever UPDATEs `WHERE id = 1`, so the
-- row must exist for the cursor to ever advance past a restart.
CREATE TABLE IF NOT EXISTS appview_label_cursor (
    id SMALLINT PRIMARY KEY,
    cursor BIGINT NOT NULL DEFAULT 0,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
INSERT INTO appview_label_cursor (id, cursor)
VALUES (1, 0)
ON CONFLICT (id) DO NOTHING;

-- Migration 014: Import pipeline — content-hash dedupe + progress stats.
--
-- FR-1 (Facebook Archive Import): imported posts are deduplicated by a
-- content hash so re-importing the same archive skips duplicates. Import
-- sessions track skipped/media/error counters, and per-item errors are
-- persisted for the SSE progress stream and partial-import recovery.

-- ============================================================================
-- archive_posts: add content_hash column + dedupe index.
-- ============================================================================
ALTER TABLE archive_posts ADD COLUMN IF NOT EXISTS content_hash TEXT;

-- One imported post per (author, content hash). NULL hashes (records written
-- by other paths without a hash) are excluded from the uniqueness constraint.
CREATE UNIQUE INDEX IF NOT EXISTS idx_archive_posts_content_hash
    ON archive_posts(author_did, content_hash)
    WHERE content_hash IS NOT NULL;

-- ============================================================================
-- import_sessions: add skipped/media/error counters.
-- ============================================================================
ALTER TABLE import_sessions ADD COLUMN IF NOT EXISTS skipped_posts INT NOT NULL DEFAULT 0;
ALTER TABLE import_sessions ADD COLUMN IF NOT EXISTS media_count INT NOT NULL DEFAULT 0;
ALTER TABLE import_sessions ADD COLUMN IF NOT EXISTS error_count INT NOT NULL DEFAULT 0;

-- ============================================================================
-- import_errors: per-item import errors (surfaced in the SSE error list).
-- ============================================================================
CREATE TABLE IF NOT EXISTS import_errors (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    session_id  UUID NOT NULL,
    item_key    TEXT NOT NULL,        -- archive item identifier (post timestamp / media uri)
    message     TEXT NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_import_errors_session
    ON import_errors(session_id);

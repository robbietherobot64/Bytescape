-- Migration 005: Archive Import
-- Creates: archive_posts, import_sessions
-- archive_posts indexes com.bytescape.archive.post records (imported FB/IG content).
-- import_sessions tracks archive upload progress.

-- ============================================================================
-- archive_posts: Imported Facebook/Instagram/Threads posts.
-- From com.bytescape.archive.post records in the user's PDS.
-- ============================================================================
CREATE TABLE IF NOT EXISTS archive_posts (
    uri              TEXT PRIMARY KEY,            -- AT URI
    cid              TEXT NOT NULL,
    author_did       TEXT NOT NULL,
    source_platform  TEXT NOT NULL,               -- 'facebook' | 'instagram' | 'threads'
    content_text     TEXT,
    content_html     TEXT,                        -- original HTML (for rich display)
    media_urls       TEXT[],                      -- references to imported media blobs
    original_ts      TIMESTAMPTZ,                 -- when originally posted on FB/IG
    original_url     TEXT,                        -- link to original post
    import_batch_id  TEXT,                        -- groups posts from same import
    created_at       TIMESTAMPTZ NOT NULL,        -- when PDS record was created
    indexed_at       TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_archive_posts_author_did
    ON archive_posts(author_did, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_archive_posts_source_platform
    ON archive_posts(source_platform);

-- ============================================================================
-- import_sessions: Archive import tracking.
-- Not a PDS record — Bytescape-internal tracking.
-- ============================================================================
CREATE TABLE IF NOT EXISTS import_sessions (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_did        TEXT NOT NULL,
    source          TEXT NOT NULL,                -- 'facebook' | 'instagram' | 'threads'
    status          TEXT NOT NULL DEFAULT 'in_progress',  -- 'in_progress'|'completed'|'failed'
    total_posts     INT NOT NULL DEFAULT 0,
    imported_posts  INT NOT NULL DEFAULT 0,
    error_message   TEXT,
    started_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    completed_at    TIMESTAMPTZ,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_import_sessions_user_did ON import_sessions(user_did);
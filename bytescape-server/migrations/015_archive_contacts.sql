-- Migration 015: Archive import — contacts (FR-2/FR-3/FR-4) + session contact stats.
--
-- Instagram and Threads archives carry the user's follower/following lists.
-- Contacts are extracted during import and persisted for social graph
-- reconstruction (FR-4: mutual archive import matching). Import sessions gain
-- a contacts counter surfaced in the SSE progress stream.

-- ============================================================================
-- archive_contacts: contacts extracted from imported archives.
-- One row per (author, platform, username); re-imports upsert in place.
-- ============================================================================
CREATE TABLE IF NOT EXISTS archive_contacts (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    author_did      TEXT NOT NULL,
    source_platform TEXT NOT NULL,                -- 'instagram' | 'threads'
    username        TEXT NOT NULL,
    relationship    TEXT NOT NULL DEFAULT 'follower',  -- 'follower' | 'following'
    contact_ts      TIMESTAMPTZ,                 -- when the relationship was recorded
    import_batch_id TEXT,                        -- groups contacts from same import
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (author_did, source_platform, username, relationship)
);

CREATE INDEX IF NOT EXISTS idx_archive_contacts_author
    ON archive_contacts(author_did);
CREATE INDEX IF NOT EXISTS idx_archive_contacts_username
    ON archive_contacts(username);

-- ============================================================================
-- import_sessions: add contacts counter.
-- ============================================================================
ALTER TABLE import_sessions ADD COLUMN IF NOT EXISTS contacts_count INT NOT NULL DEFAULT 0;

-- Migration 004: AppView Core Index
-- Creates: appview_did_handle, appview_profiles, appview_posts,
--          appview_likes, appview_follows
-- These are denormalized indexes of PDS records, optimized for specific queries.
-- Populated by the firehose consumer.

-- ============================================================================
-- appview_did_handle: DID ↔ handle resolution cache.
-- Indexes ALL DIDs in the network (not just Bytescape users).
-- ============================================================================
CREATE TABLE IF NOT EXISTS appview_did_handle (
    did            TEXT PRIMARY KEY,             -- 'did:web:...' or 'did:plc:...'
    handle         TEXT NOT NULL,                -- e.g., 'alice.bsky.social'
    pds_endpoint   TEXT,                         -- PDS URL from DID document
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Handle lookups (resolveHandle, resolveHandles endpoints)
CREATE UNIQUE INDEX IF NOT EXISTS idx_appview_did_handle_handle
    ON appview_did_handle(handle);

-- ============================================================================
-- appview_profiles: Denormalized profile index.
-- From app.bsky.actor.profile records where rkey = 'self'.
-- ============================================================================
CREATE TABLE IF NOT EXISTS appview_profiles (
    did            TEXT PRIMARY KEY,
    handle         TEXT,
    display_name   TEXT,
    description    TEXT,
    avatar_url     TEXT,                          -- blob CID reference
    banner_url     TEXT,
    created_at     TIMESTAMPTZ,
    indexed_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- ============================================================================
-- appview_posts: Denormalized post index.
-- From app.bsky.feed.post records. Main feed table.
-- ============================================================================
CREATE TABLE IF NOT EXISTS appview_posts (
    uri             TEXT PRIMARY KEY,             -- 'at://did/collection/rkey'
    cid             TEXT NOT NULL,
    author_did      TEXT NOT NULL,
    author_handle   TEXT,                        -- denormalized for fast queries
    text            TEXT NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL,         -- from the record's createdAt
    embeds          JSONB,                        -- images, videos, links, quote posts
    reply_parent    TEXT,                        -- URI of parent post (if reply)
    reply_root      TEXT,                        -- URI of root post (if reply in thread)
    like_count      INT NOT NULL DEFAULT 0,
    repost_count    INT NOT NULL DEFAULT 0,
    reply_count     INT NOT NULL DEFAULT 0,
    labels          TEXT[],                      -- content labels
    indexed_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_appview_posts_author_did_created
    ON appview_posts(author_did, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_appview_posts_created_at
    ON appview_posts(created_at DESC);

-- ============================================================================
-- appview_likes: Denormalized like index.
-- From app.bsky.feed.like records.
-- ============================================================================
CREATE TABLE IF NOT EXISTS appview_likes (
    uri          TEXT PRIMARY KEY,               -- AT URI
    cid          TEXT NOT NULL,
    actor_did    TEXT NOT NULL,
    subject_uri  TEXT NOT NULL,                   -- post URI
    subject_cid  TEXT NOT NULL,                   -- post CID at time of like
    created_at   TIMESTAMPTZ NOT NULL,
    indexed_at   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(actor_did, subject_uri)
);

CREATE INDEX IF NOT EXISTS idx_appview_likes_actor_did ON appview_likes(actor_did);
CREATE INDEX IF NOT EXISTS idx_appview_likes_subject_uri ON appview_likes(subject_uri);

-- ============================================================================
-- appview_follows: Denormalized follow index.
-- From app.bsky.graph.follow records.
-- ============================================================================
CREATE TABLE IF NOT EXISTS appview_follows (
    uri          TEXT PRIMARY KEY,               -- AT URI
    cid          TEXT NOT NULL,
    actor_did    TEXT NOT NULL,                   -- who followed
    subject_did  TEXT NOT NULL,                   -- who was followed
    created_at   TIMESTAMPTZ NOT NULL,
    indexed_at   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(actor_did, subject_did)
);

CREATE INDEX IF NOT EXISTS idx_appview_follows_actor_did ON appview_follows(actor_did);
CREATE INDEX IF NOT EXISTS idx_appview_follows_subject_did ON appview_follows(subject_did);
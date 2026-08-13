-- Migration 019: Engagement (BYTES-59 — FR-15)
-- Creates: appview_reposts, post_reactions, post_comments
--
-- appview_reposts mirrors appview_likes: the denormalized index of
-- `app.bsky.feed.repost` records (federates; drives `repost_count`).
--
-- post_reactions holds Bytescape-local emoji reactions. ❤️ is the canonical
-- like (an `app.bsky.feed.like` record indexed in appview_likes); the other
-- emojis have no AT lexicon and live here as a Bytescape feature (feed spec
-- §6.4 / OQ-4). One reaction per user per post — switching emoji replaces,
-- clicking the current emoji removes (toggle behavior, FR-15).
--
-- post_comments stores comment threads on posts. `parent_id` gives one-level
-- (and deeper) threading; replies render indented under their parent.

-- ============================================================================
-- appview_reposts: Denormalized repost index.
-- From app.bsky.feed.repost records.
-- ============================================================================
CREATE TABLE IF NOT EXISTS appview_reposts (
    uri          TEXT PRIMARY KEY,               -- AT URI (at://did/app.bsky.feed.repost/rkey)
    cid          TEXT NOT NULL,
    actor_did    TEXT NOT NULL,                   -- who reposted
    subject_uri  TEXT NOT NULL,                   -- post URI
    subject_cid  TEXT NOT NULL,                   -- post CID at time of repost
    created_at   TIMESTAMPTZ NOT NULL,
    indexed_at   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(actor_did, subject_uri)
);

CREATE INDEX IF NOT EXISTS idx_appview_reposts_actor_did ON appview_reposts(actor_did);
CREATE INDEX IF NOT EXISTS idx_appview_reposts_subject_uri ON appview_reposts(subject_uri);

-- ============================================================================
-- post_reactions: Bytescape-local emoji reactions (FR-15).
-- One row per (actor, post); switching emoji updates the row in place.
-- ============================================================================
CREATE TABLE IF NOT EXISTS post_reactions (
    uri          TEXT PRIMARY KEY,               -- reaction record uri
    cid          TEXT NOT NULL,
    actor_did    TEXT NOT NULL,
    post_uri     TEXT NOT NULL,                   -- subject post
    emoji        TEXT NOT NULL,                   -- one of the FR-15 set (excl. ❤️)
    created_at   TIMESTAMPTZ NOT NULL,
    indexed_at   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(actor_did, post_uri)
);

CREATE INDEX IF NOT EXISTS idx_post_reactions_post_uri ON post_reactions(post_uri);
CREATE INDEX IF NOT EXISTS idx_post_reactions_actor_did ON post_reactions(actor_did);

-- ============================================================================
-- post_comments: Bytescape comment threads (FR-15).
-- ============================================================================
CREATE TABLE IF NOT EXISTS post_comments (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    post_uri      TEXT NOT NULL,                  -- root post being commented
    parent_id     UUID REFERENCES post_comments(id) ON DELETE CASCADE,
    author_did    TEXT NOT NULL,
    author_handle TEXT,
    text          TEXT NOT NULL,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_post_comments_post_uri ON post_comments(post_uri, created_at);
CREATE INDEX IF NOT EXISTS idx_post_comments_parent_id ON post_comments(parent_id);

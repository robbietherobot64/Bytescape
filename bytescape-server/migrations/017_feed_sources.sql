-- Migration 017: Feed Sources (BYTES-56)
-- Creates: feed_sources
--
-- Persists the user's per-source feed subscriptions for the three
-- non-follow source categories (FR-10): Feeds, Hashtags, Subscriptions.
-- "Following" is derived from appview_follows and is never stored here.
--
--   source_type:   'feed'          — custom feed (target = author DID the feed
--                                    is keyed to; generator evaluation (OQ-6)
--                                    will extend this)
--                  'hashtag'       — target = normalized hashtag name (no '#')
--                  'subscription'  — target = DID of the subscribed account
--
-- Feed content is aggregated server-side from these rows; one dead source
-- never blanks the timeline (feed spec §5.4).

CREATE TABLE IF NOT EXISTS feed_sources (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id     UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    source_type TEXT NOT NULL CHECK (source_type IN ('feed', 'hashtag', 'subscription')),
    target      TEXT NOT NULL,
    label       TEXT NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(user_id, source_type, target)
);

CREATE INDEX IF NOT EXISTS idx_feed_sources_user
    ON feed_sources(user_id);

-- Migration 022: Extend feed_sources CHECK to allow 'rss' source type
-- Required by the RSS subscription endpoints (A3).
-- Uses IF NOT EXISTS for idempotency (ALTER TABLE ADD CONSTRAINT IF NOT EXISTS
-- is not supported for CHECK constraints, so we drop-and-recreate).

ALTER TABLE feed_sources DROP CONSTRAINT IF EXISTS feed_sources_source_type_check;
ALTER TABLE feed_sources ADD CONSTRAINT feed_sources_source_type_check
    CHECK (source_type IN ('feed', 'hashtag', 'subscription', 'rss'));

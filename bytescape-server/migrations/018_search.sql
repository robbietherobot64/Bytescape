-- Migration 018: Cross-lexicon search indexes (FR-29 / BYTES-57)
--
-- GET /api/search matches with `ILIKE '%term%'`, which a btree index cannot
-- serve. pg_trgm GIN indexes turn those scans into trigram index probes, which
-- keeps a standard query well inside the §8 performance budget (3s p95).
-- Every searchable text column gets one. Idempotent like the other
-- migrations (`CREATE EXTENSION IF NOT EXISTS`, `CREATE INDEX IF NOT EXISTS`).

CREATE EXTENSION IF NOT EXISTS pg_trgm;

-- Posts: app.bsky.feed.post
CREATE INDEX IF NOT EXISTS idx_search_appview_posts_text
    ON appview_posts USING GIN (text gin_trgm_ops);

-- Profiles: app.bsky.actor.profile
CREATE INDEX IF NOT EXISTS idx_search_appview_profiles_handle
    ON appview_profiles USING GIN (handle gin_trgm_ops);
CREATE INDEX IF NOT EXISTS idx_search_appview_profiles_display_name
    ON appview_profiles USING GIN (display_name gin_trgm_ops);
CREATE INDEX IF NOT EXISTS idx_search_appview_profiles_description
    ON appview_profiles USING GIN (description gin_trgm_ops);

-- Events: community.lexicon.calendar.event
CREATE INDEX IF NOT EXISTS idx_search_events_title
    ON events USING GIN (title gin_trgm_ops);
CREATE INDEX IF NOT EXISTS idx_search_events_description
    ON events USING GIN (description gin_trgm_ops);

-- Archive: com.bytescape.archive.post
CREATE INDEX IF NOT EXISTS idx_search_archive_content_text
    ON archive_posts USING GIN (content_text gin_trgm_ops);

-- Marketplace: com.bytescape.exchange.listing
CREATE INDEX IF NOT EXISTS idx_search_exchange_title
    ON exchange_listings USING GIN (title gin_trgm_ops);
CREATE INDEX IF NOT EXISTS idx_search_exchange_description
    ON exchange_listings USING GIN (description gin_trgm_ops);

-- Group chat: space.bytescape.message
CREATE INDEX IF NOT EXISTS idx_search_room_messages_content
    ON room_messages USING GIN (content gin_trgm_ops);

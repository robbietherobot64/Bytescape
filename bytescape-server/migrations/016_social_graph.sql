-- Migration 016: Social graph reconstruction (FR-4) + vault content types (FR-5).
--
-- FR-4: archive_contacts already persists extracted contacts; matching runs
-- against users / appview_did_handle / appview_profiles at query time, so no
-- new tables are needed. This migration only adds the vault content-type
-- column (FR-5: browse by content type) used by the vault type filter.

-- ============================================================================
-- archive_posts: content type for vault type filtering (FR-5).
-- Values: 'text' | 'image' | 'video' | 'mixed'. Populated at import time from
-- the sniffed media MIME types; firehose-indexed rows fall back to a
-- media-presence heuristic in the vault query.
-- ============================================================================
ALTER TABLE archive_posts ADD COLUMN IF NOT EXISTS content_type TEXT;

CREATE INDEX IF NOT EXISTS idx_archive_posts_content_type
    ON archive_posts(content_type);

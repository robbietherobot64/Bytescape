-- migration name: video_rail_idx (video-rail-idx-109 marker)
-- purpose: the stories-rail video lookup (fetch_interest_video_posts) chose
--   a full seq scan over the ~3.2M-row appview_posts table — EXPLAIN ANALYZE
--   on the test DB: 17.7s execution, jsonb_array_elements evaluated
--   1,795,558 times (one call per scanned row) with a top-N sort over 446k
--   estimated matches. The video-ness predicate is a per-row JSON walk, so no
--   plain index can serve it; the fix is an IMMUTABLE helper carrying the
--   exact predicate plus a partial index over it. The rail query then walks
--   the partial index newest-first and applies the viewer scope on the small
--   candidate set. Additive / idempotent: safe on every boot.
--
-- appview_has_video is a pure function of its input (JSON walk + regex), so
-- the IMMUTABLE marker is truthful; sqlx trusts it for the index predicate.

CREATE OR REPLACE FUNCTION appview_has_video(embeds jsonb)
RETURNS boolean
LANGUAGE sql
IMMUTABLE
AS $$
  SELECT EXISTS (
    SELECT 1
    FROM jsonb_array_elements(COALESCE(embeds, '[]'::jsonb)) e
    WHERE e->>'type' = 'video'
       OR e->>'url' ~* '\.(mp4|webm|mov|m4v|m3u8)([?#].*)?$'
  )
$$;

CREATE INDEX IF NOT EXISTS idx_appview_posts_video_recent
    ON appview_posts (created_at DESC NULLS LAST)
    INCLUDE (uri, author_did)
    WHERE reply_parent IS NULL AND appview_has_video(embeds);

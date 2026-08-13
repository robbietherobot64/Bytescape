-- Migration 020: Notifications v2 + wall promote (BYTES-60 — FR-24/FR-25)
--
-- * notifications.subject_text — the like/repost/reply/mention insert path
--   (api/feed.rs notify_subject_author) already writes this column; it was
--   never added to the schema, so those inserts failed silently. Adding it
--   makes the FR-25 notifications actually persist.
-- * wall_posts.promoted_uri — track promote-to-post (FR-24): the recipient
--   promotes a wall entry to an app.bsky.feed.post; the URI of the promoted
--   post is stored so the UI can show "Promoted" and prevent double-promotion.
-- * Seed wall_posts from the v1 visitor-counter comments (FR-24: "the
--   visitor_counter widget's comments provide the seed data"). One-time
--   backfill — guarded so it only runs when the wall is still empty.

-- ============================================================================
-- notifications: subject_text (the notification feed renders the quoted text)
-- ============================================================================
ALTER TABLE notifications
    ADD COLUMN IF NOT EXISTS subject_text TEXT;

-- ============================================================================
-- wall_posts: promoted_uri (promote-to-post, FR-24)
-- ============================================================================
ALTER TABLE wall_posts
    ADD COLUMN IF NOT EXISTS promoted_uri TEXT;

-- ============================================================================
-- Seed the wall from existing visitor-counter comments (FR-24).
-- Runs only when no wall entries exist yet; wall_posts has no unique key, so
-- the guard is what keeps re-runs idempotent.
-- ============================================================================
INSERT INTO wall_posts (profile_id, author_id, text, media_urls, created_at)
SELECT c.profile_id, c.author_id, c.text, c.media_urls, c.created_at
FROM profile_comments c
WHERE NOT EXISTS (SELECT 1 FROM wall_posts);

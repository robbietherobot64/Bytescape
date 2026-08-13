-- Migration 011: Profile v2 — visitor counter, theme_app_wide, comments, wall
-- Bytescape-internal tables (not PDS records) per the 2026-08-09 decisions:
--   * visitor counter counts every profile page load (owner included), server-side
--   * wall posts are app-DB records (FR-24, launch scope)
--   * profile comments are the wall's seed data (same storage family)

-- ============================================================================
-- users: new profile columns
-- ============================================================================
ALTER TABLE users
    ADD COLUMN IF NOT EXISTS theme_app_wide BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN IF NOT EXISTS visitor_count BIGINT NOT NULL DEFAULT 0;

-- ============================================================================
-- profile_comments: visitor-counter comments (6.8) + wall seed data.
-- Login-required posting; owner-deletable; owner notified (profile_comment).
-- ============================================================================
CREATE TABLE IF NOT EXISTS profile_comments (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    profile_id  UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    author_id   UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    text        TEXT NOT NULL,
    media_urls  TEXT[],
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_profile_comments_profile_created
    ON profile_comments(profile_id, created_at DESC);

-- ============================================================================
-- wall_posts: FR-24 wall posts. App-DB records; visible only on the
-- recipient's profile. Login-required posting, owner-delete, owner notified.
-- ============================================================================
CREATE TABLE IF NOT EXISTS wall_posts (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    profile_id  UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    author_id   UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    text        TEXT NOT NULL,
    media_urls  TEXT[],
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_wall_posts_profile_created
    ON wall_posts(profile_id, created_at DESC);

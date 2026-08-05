-- Migration 001: Users and Authentication
-- Creates: users, refresh_tokens, email_verifications, invite_codes

-- ============================================================================
-- users: Central account table. Every Bytescape user has a row here.
-- Links to PDS identity via `did` column.
-- ============================================================================
CREATE TABLE IF NOT EXISTS users (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    username        TEXT UNIQUE NOT NULL,
    display_name    TEXT,
    email           TEXT UNIQUE,
    password_hash   TEXT,              -- NULL for OAuth-only accounts
    did             TEXT UNIQUE,        -- Links to pds_accounts.did or appview_did_handle.did
    user_type       TEXT NOT NULL DEFAULT 'bytescape',  -- 'bytescape' | 'bluesky'
    bio             TEXT,
    avatar_url      TEXT,
    header_url      TEXT,
    theme           JSONB,              -- Widget theme config
    custom_css      TEXT,
    location        TEXT,
    website         TEXT,
    pronouns        TEXT,
    birthday        TEXT,
    interests       TEXT[],             -- Array of interest tags
    widget_layout   JSONB,              -- Grid layout config
    widget_themes   JSONB,              -- Per-widget theme overrides
    custom_profile_fields JSONB,        -- User-defined fields
    status          TEXT NOT NULL DEFAULT 'pending',  -- 'pending' | 'active' | 'deleted'
    deleted_at      TIMESTAMPTZ,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- ============================================================================
-- refresh_tokens: JWT refresh token rotation with family-based detection.
-- When a token is used, all tokens in its family are revoked and a new one
-- is created. If a stolen token is used after the legitimate user refreshed,
-- the entire family gets invalidated — detecting token theft.
-- ============================================================================
CREATE TABLE IF NOT EXISTS refresh_tokens (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id         UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash      TEXT NOT NULL,      -- SHA-256 hash of the raw token
    family_id       UUID NOT NULL,      -- Groups tokens for rotation detection
    expires_at      TIMESTAMPTZ NOT NULL,
    revoked         BOOLEAN NOT NULL DEFAULT FALSE,
    revoked_at      TIMESTAMPTZ,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_refresh_tokens_user_id ON refresh_tokens(user_id);
CREATE INDEX IF NOT EXISTS idx_refresh_tokens_family_id ON refresh_tokens(family_id);
CREATE INDEX IF NOT EXISTS idx_refresh_tokens_token_hash ON refresh_tokens(token_hash);

-- ============================================================================
-- email_verifications: 6-digit codes for email verification on signup.
-- 10-minute expiry, max 5 attempts before the code is invalidated.
-- ============================================================================
CREATE TABLE IF NOT EXISTS email_verifications (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email           TEXT NOT NULL,
    code            TEXT NOT NULL,      -- 6-digit numeric code
    attempts        INT NOT NULL DEFAULT 0,
    expires_at      TIMESTAMPTZ NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_email_verifications_email ON email_verifications(email);

-- ============================================================================
-- invite_codes: Optional invite-only mode for controlling signup access.
-- 16-char alphanumeric codes with configurable max uses.
-- ============================================================================
CREATE TABLE IF NOT EXISTS invite_codes (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code            TEXT UNIQUE NOT NULL,
    max_uses        INT NOT NULL DEFAULT 1,
    use_count       INT NOT NULL DEFAULT 0,
    is_active       BOOLEAN NOT NULL DEFAULT TRUE,
    created_by      UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
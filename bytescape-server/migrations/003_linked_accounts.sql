-- Migration 003: Linked Accounts
-- Creates: linked_accounts
-- Stores OAuth tokens for Bluesky-hosted users (provider = 'bluesky').

CREATE TABLE IF NOT EXISTS linked_accounts (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id             UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    provider            TEXT NOT NULL,                  -- 'bluesky'
    external_id         TEXT NOT NULL,                  -- DID
    external_username   TEXT,                           -- handle
    access_token        TEXT,
    refresh_token       TEXT,
    token_expires_at    TIMESTAMPTZ,
    dpop_private_key    TEXT,                           -- hex-encoded Ed25519 seed (for DPoP)
    metadata            JSONB,                          -- pds_url, client_id, etc.
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(user_id, provider, external_id)
);

CREATE INDEX IF NOT EXISTS idx_linked_accounts_user_id ON linked_accounts(user_id);
CREATE INDEX IF NOT EXISTS idx_linked_accounts_provider_external ON linked_accounts(provider, external_id);
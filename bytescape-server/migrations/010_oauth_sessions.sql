-- 010_oauth_sessions: OAuth session storage for DPoP + PKCE flows.
-- Idempotent: uses IF NOT EXISTS.
-- Columns match db::oauth::OAuthSessionRow exactly.

CREATE TABLE IF NOT EXISTS oauth_sessions (
    state_param TEXT PRIMARY KEY,
    code_verifier TEXT NOT NULL,
    dpop_private_key TEXT NOT NULL,
    redirect_after TEXT,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_oauth_sessions_expires ON oauth_sessions(expires_at);

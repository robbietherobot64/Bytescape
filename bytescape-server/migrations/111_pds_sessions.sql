-- Migration 111: real PDS session tokens + DPoP session binding.
--
-- Replace the forgeable `pds_token_<did>_<ts>` placeholders: access tokens
-- are stored as SHA-256 hashes (same posture as refresh_tokens), carry
-- issued-at/expiry metadata, and are revoked with the account.
--
-- oauth_sessions additionally needs the issuance-side DPoP proof key
-- thumbprint (jkt) so resource requests can be checked against the key the
-- token was issued to; the historical `dpop_jkt` column carried a literal
-- placeholder string and is left untouched (no live sessions predate this).

CREATE TABLE IF NOT EXISTS pds_sessions (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    did               TEXT NOT NULL,
    user_id           UUID REFERENCES users(id) ON DELETE CASCADE,
    access_hash       TEXT NOT NULL UNIQUE,
    refresh_hash      TEXT NOT NULL UNIQUE,
    access_expires_at TIMESTAMPTZ NOT NULL,
    refresh_expires_at TIMESTAMPTZ NOT NULL,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    revoked           BOOLEAN NOT NULL DEFAULT FALSE,
    revoked_at        TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_pds_sessions_did ON pds_sessions(did);
CREATE INDEX IF NOT EXISTS idx_pds_sessions_user_id ON pds_sessions(user_id);
CREATE INDEX IF NOT EXISTS idx_pds_sessions_access_expires
    ON pds_sessions(access_expires_at) WHERE revoked = FALSE;

-- DPoP proof-of-possession binding per access token. NULL = token was issued
-- before binding existed or without a proof (legacy); non-NULL = every
-- resource request must present a valid proof whose JWK thumbprint matches.
ALTER TABLE oauth_sessions ADD COLUMN IF NOT EXISTS access_jkt TEXT;

-- Nonce use must be exactly-once: the verifier deletes the row it consumed.
CREATE UNIQUE INDEX IF NOT EXISTS idx_oauth_dpop_nonces_nonce ON oauth_dpop_nonces(nonce);

-- Proof replay table: a verified proof's `jti` is burned here (RFC 9449 §11.1
-- single use). Rows age out with the iat window (verifier prunes >10 min).
CREATE TABLE IF NOT EXISTS oauth_dpop_jti_seen (
    jti     TEXT PRIMARY KEY,
    seen_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_oauth_dpop_jti_seen_at ON oauth_dpop_jti_seen(seen_at);

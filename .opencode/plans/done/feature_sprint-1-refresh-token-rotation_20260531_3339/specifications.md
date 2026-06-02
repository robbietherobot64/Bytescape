# Specifications

Implement refresh token rotation for Bytescape auth system

## Functional Requirements

- Access tokens are short-lived (15 minutes)
- Refresh tokens are long-lived (30 days) and stored in database
- Refresh tokens are rotated on every use (old token revoked, new token issued)
- Token reuse attacks are detected via family_id grouping
- POST /api/auth/refresh issues new access token + new refresh token
- POST /api/auth/login returns both access_token and refresh_token
- Users can revoke all sessions via logout everywhere

## Non-Functional Requirements

- Token hashes stored (SHA-256), raw tokens never stored
- No Redis dependency — DB-only for Phase 1
- Existing 30-day JWT tokens remain valid until natural expiry

## Acceptance Criteria

- cargo build succeeds with no errors
- cargo test passes
- Signup returns { access_token, refresh_token, expires_in, token_type }
- Refresh with old token issues new pair and invalidates old token
- Re-using an invalidated refresh token returns error

## Out of Scope

- ActivityPub HTTP Signature auth changes
- OAuth-linked account refresh tokens
- Redis-based token storage
- Token blacklisting for individual tokens (family revocation is used instead)
# Implementation Plan

Implement refresh token rotation for Bytescape auth: short-lived JWT access tokens, DB-stored refresh tokens with rotation on use, /api/auth/refresh endpoint

## Database Migration

- [ ] Create migrations/017_refresh_tokens.sql with refresh_tokens table (id, user_id, token_hash, family_id, expires_at, revoked, revoked_at)

## Auth Module Restructure

- [ ] Convert src/auth.rs to src/auth/ module with refresh_token.rs, jwt.rs, password.rs submodules
- [ ] Implement RefreshTokenManager with create, validate, rotate, revoke_all_for_user methods
- [ ] Modify create_token to use 15-min expiry instead of 30-day

## API Endpoints

- [ ] Add POST /api/auth/refresh endpoint
- [ ] Update POST /api/auth/login to return both access + refresh tokens

## Verification

- [ ] Run cargo build and cargo test
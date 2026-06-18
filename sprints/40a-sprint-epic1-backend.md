# Sprint 40a: Epic 1 Onboarding — Backend

**Status:** In Progress
**Epic:** 1 — Onboarding & Account Management
**FRs:** FR-1, FR-1b, FR-2, FR-3, FR-4
**Kanban cards:** BS-138, BS-139, BS-140, BS-141, BS-143

## Target Scope

Backend changes for 5 Epic 1 stories. Covers: email verification codes + rapid delivery, CAPTCHA integration, OAuth-only registration with post-OAuth username picking, OAuth login error handling, and account soft-deletion with 30-day grace period + "delete now" override.

## Background Context

The auth system already has: password hashing (Argon2id), JWT + refresh token rotation, email+password signup/login, Bluesky/Mastodon OAuth linking, OAuth endpoints in `api/oauth.rs`. What's missing: email verification (accounts created immediately), bot resistance (no CAPTCHA), OAuth-only registration (currently requires email), OAuth login error handling (blank screens on failures), and account deletion (no UI or soft-delete).

## Q&A Decisions

- **Anti-bot:** Email verification (Story 1.1) + CAPTCHA on signup screen (Story 1.0) — two layers
- **Email delivery:** Lightweight, rapid. Use SMTP relay (env-configurable via SMTP_HOST/SMTP_PORT/SMTP_USER/SMTP_PASS)
- **OAuth-only username:** User picks a username AFTER successful OAuth flow, before account creation completes
- **Account deletion:** 30-day soft-delete by default, "delete now" option to skip grace period

## Required Changes

### 1. Email Verification System (Story 1.1)

**New table:** `email_verifications` (migration 018)

```sql
CREATE TABLE IF NOT EXISTS email_verifications (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email TEXT NOT NULL,
    code TEXT NOT NULL,
    attempts INTEGER DEFAULT 0,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_email_verifications_email ON email_verifications(email);
```

**New file:** `bytescape-server/src/auth/email_verification.rs`
- `generate_code(email) -> String` — 6-digit numeric code, stored in DB with 10-minute expiry
- `verify_code(email, code) -> Result<(), AppError>` — check code matches, increment attempts, invalidate on 5th failure
- `send_verification_email(email, code)` — SMTP relay via `lettre` crate

**Modify:** `bytescape-server/src/api/auth.rs`
- `POST /api/auth/signup` — after validation, create user in pending state, generate and send verification code, return `{ status: "pending", message: "Check your email" }`
- New: `POST /api/auth/verify-email` — accepts `{ email, code }`, activates user (keypair, DID, actor) if code valid, returns JWT + refresh token
- `POST /api/auth/signup` should also validate CAPTCHA (see #2)

**Modify:** `bytescape-server/src/db/users.rs`
- Add `status` column migration: `ALTER TABLE users ADD COLUMN IF NOT EXISTS status TEXT DEFAULT 'active'` — values: `pending`, `active`, `deleted`
- `create_user` stores with `status = 'pending'`
- `activate_user` sets `status = 'active'`

**New dependency:** `lettre` crate for SMTP

**Rate limiting:** Reuse existing IP rate limiting pattern from `api/oauth.rs`. 10 signup attempts per IP per 5 minutes → 429.

### 2. CAPTCHA Integration (Story 1.0)

Use **mCaptcha** — open-source, no API keys needed, self-hostable. Simplest: just add hCaptcha as a fallback since mCaptcha requires hosting.

Actually simplest approach: **hCaptcha** (free tier, widely supported) with server-side verification via `POST https://hcaptcha.com/siteverify`.

**New env vars:** `HCAPTCHA_SITE_KEY`, `HCAPTCHA_SECRET`

**Modify:** `bytescape-server/src/api/auth.rs`
- `POST /api/auth/signup` — validate `captcha_token` field via hCaptcha verify endpoint before processing
- Reject with 400 if captcha invalid

**New dependency:** None (use existing `reqwest` to call hCaptcha API)

### 3. OAuth-Only Registration (Story 1.2)

**Current problem:** `extract_user_id` requires a valid JWT, so unauthenticated users can't start OAuth flows.

**Modify:** `bytescape-server/src/api/oauth.rs`
- Add `POST /api/auth/oauth-signup/bluesky` — no auth required, starts Bluesky OAuth flow, stores state with `pending_username: None`
- Add `POST /api/auth/oauth-signup/mastodon` — same, for Mastodon
- OAuth callbacks for signup routes: on successful OAuth, return `{ requires_username: true, temp_token: "..." }`
- Add `POST /api/auth/oauth-complete` — accepts `{ temp_token, username }`, creates account with chosen username, links provider, returns JWT + refresh token
- `temp_token` is a short-lived JWT (5 min) that holds the OAuth provider info (provider, external_id, access_token, metadata) but is NOT a login token

**New file:** `bytescape-server/src/auth/oauth_signup.rs`
- `create_temp_token(provider_info) -> String` — short-lived JWT (5 min) encoding provider data
- `consume_temp_token(token, username) -> Result<(User, LinkedAccount)>` — validates temp token, creates account + links provider

### 4. OAuth Login Error Handling (Story 1.3)

**Modify:** `bytescape-server/src/api/oauth.rs`
- All OAuth handlers: wrap errors in structured JSON responses (never blank screens)
- `bluesky_authorize` — return `{ error: "BLUESKY_TOKEN_EXPIRED", message: "..." }` on token expiration
- `mastodon_authorize` — validate instance URL format BEFORE redirect; return `{ error: "INVALID_INSTANCE_URL" }` if bad
- Add `POST /api/auth/oauth-status` — check if a user's linked account token is still valid, return `{ valid: bool, error: "..." }`

**Modify:** `bytescape-server/src/error.rs`
- Add `OAuth(String)` variant to `AppError` with proper HTTP status mapping (400 for bad input, 401 for expired tokens, 502 for upstream failure)

### 5. Account Soft-Deletion (Story 1.4)

**Migration 019:** `ALTER TABLE users ADD COLUMN IF NOT EXISTS deleted_at TIMESTAMPTZ`

**Modify:** `bytescape-server/src/api/accounts.rs`
- `POST /api/account/delete` — accepts `{ immediate: bool }`
  - `immediate: false` (default): sets `deleted_at = NOW() + 30 days`, returns `{ scheduled: "date", override_available: true }`
  - `immediate: true`: runs cascade delete immediately (same as current FR-4 behavior)
- `POST /api/account/restore` — clears `deleted_at` if within grace period, restores account
- Background Tokio task: every hour, query `WHERE deleted_at < NOW()`, cascade-delete those users
- Login check: `extract_user_id` rejects users with `deleted_at IS NOT NULL` with 401 `ACCOUNT_DELETED` error
- Profile endpoint returns 410 Gone for soft-deleted users

**Modify:** `bytescape-server/src/main.rs`
- Spawn deletion task on startup: `tokio::spawn(process_scheduled_deletions(pool))`

## Files to Modify

| File | Change |
|------|--------|
| `migrations/018_email_verifications.sql` | CREATE — email_verifications table |
| `migrations/019_soft_delete.sql` | ALTER — users.deleted_at column + users.status column |
| `src/db/mod.rs` | Register MIGRATIONS_018, MIGRATIONS_019 |
| `src/auth/email_verification.rs` | CREATE — generate, verify, send |
| `src/auth/mod.rs` | Register email_verification module |
| `src/auth/oauth_signup.rs` | CREATE — temp token create/consume |
| `src/api/auth.rs` | Modify signup flow, add verify-email endpoint, add captcha validation |
| `src/api/oauth.rs` | Add oauth-signup routes, error handling improvements |
| `src/api/accounts.rs` | Add delete/restore endpoints |
| `src/db/users.rs` | Add status, deleted_at to UserRow, pending/active/deleted queries |
| `src/error.rs` | Add OAuth error variant |
| `src/main.rs` | Spawn deletion background task |
| `src/config.rs` | Add SMTP_HOST/PORT/USER/PASS, HCAPTCHA_SITE_KEY/SECRET |
| `Cargo.toml` | Add `lettre` dependency |
| `.env` | Add SMTP and hCaptcha vars with dummy defaults |

## Boundaries

**Do NOT:**
- Build any frontend UI changes (that's 40b)
- Implement mCaptcha self-hosted server — use hCaptcha free tier for now
- Build invite code system
- Implement password reset / forgot password
- Change the JWT/refresh token system (already done in Sprint 1)
- Touch Bluesky app password flow

## Verification

```bash
cd bytescape-server
cargo build 2>&1 | grep -E "^error"
cargo test 2>&1 | tail -5
```

**Manual test:**
1. `POST /api/auth/signup` with email+password+captcha_token → returns `{ status: "pending" }`
2. Check email for 6-digit code
3. `POST /api/auth/verify-email` with email+code → returns JWT + refresh_token
4. `POST /api/auth/signup` with invalid captcha → 400 error
5. `POST /api/auth/oauth-signup/mastodon` without auth → redirects to Mastodon
6. OAuth callback → returns `{ requires_username: true, temp_token }`
7. `POST /api/auth/oauth-complete` with temp_token+username → returns JWT + refresh_token
8. `POST /api/account/delete` → returns `{ scheduled: "date" }`
9. Login with deleted account → 401 ACCOUNT_DELETED
10. `POST /api/account/restore` → account active again

## Post-Sprint Handoff

Update ROADMAP.md: add Email Verification, CAPTCHA, OAuth-Only Registration, Account Soft-Delete to Done section.
Move kanban cards BS-138 through BS-143 to Done.

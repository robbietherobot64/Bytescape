# Sprint 2: OAuth Bug Fixes — User Feedback

**Date:** 2026-06-01
**Sprint:** 2 (OAuth Bug Fixes)
**Status:** Complete ✅

---

## What Was Fixed

| Bug | Fix | Status |
|-----|-----|--------|
| Bluesky: `InvalidToken` | `bluesky_client_id` default updated to `https://bytescape.social/oauth/client-metadata.json` | ✅ Fixed |
| Bluesky: hardcoded localhost | `refresh_session` now uses metadata or proper fallback | ✅ Fixed |
| Mastodon: FK constraint | Require valid JWT to link accounts (no more temp UUID) | ✅ Fixed |

---

## What Changed

### `src/config.rs`
- `bluesky_client_id` default: `http://127.0.0.1:8080/...` → `https://bytescape.social/oauth/client-metadata.json`
- `bluesky_redirect_uri` default: `http://127.0.0.1:8080/...` → `https://bytescape.social/api/auth/bluesky/callback`

### `src/oauth/bluesky.rs`
- `refresh_session` no longer uses hardcoded `http://127.0.0.1:8080` — uses `account.metadata.client_id` or fallback

### `src/api/oauth.rs`
- `bluesky_authorize` and `mastodon_authorize` now require valid JWT (was: temp UUID if missing)

---

## Verification

| Check | Result |
|-------|--------|
| `cargo build` | ✅ 0 errors |
| `cargo test` | ✅ 14/14 pass |

---

## Production Deployment Note

After deploying this update, the production `.env` needs:
```
BLUESKY_CLIENT_ID=https://bytescape.social/oauth/client-metadata.json
BLUESKY_REDIRECT_URI=https://bytescape.social/api/auth/bluesky/callback
MASTODON_REDIRECT_URI=https://bytescape.social/api/auth/mastodon/callback
FRONTEND_URL=https://bytescape.social
```

---

## What's Still Todo

| Card | Priority | Description |
|------|----------|-------------|
| 124 | 🔴 Critical | Frontend: handle new token response format (auto-refresh) |
| 125 | High | Sprint 3: Bluesky one-click import |
| 126 | High | Sprint 3: GDPR data archive import |

---

## Feedback Questions

1. What did you think of the result?
2. What should we change about the process?
3. What should the next sprint focus on?
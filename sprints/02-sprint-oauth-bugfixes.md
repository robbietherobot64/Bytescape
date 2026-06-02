# Sprint 2 Post-Mortem: OAuth Bug Fixes

**Date:** 2026-06-01
**Sprint:** 2
**Duration:** Single session
**Agent:** backend-executor

---

## Summary

Fixed two OAuth bugs blocking account linking. Both now resolved.

---

## What Was Built

| Fix | Status | Details |
|-----|--------|---------|
| Bluesky config defaults | ✅ Fixed | `bluesky_client_id` and `bluesky_redirect_uri` now default to `https://bytescape.social` |
| Hardcoded localhost in bluesky.rs | ✅ Fixed | `refresh_session` now uses `account.metadata.client_id` or falls back to `https://bytescape.social/oauth/client-metadata.json` |
| Require auth for account linking | ✅ Fixed | `get_or_temp_user_id` → `extract_user_id` in `bluesky_authorize` and `mastodon_authorize` — users must be logged in to link accounts |
| .env production notes | ✅ Documented | Production needs `BLUESKY_CLIENT_ID`, `BLUESKY_REDIRECT_URI`, `MASTODON_REDIRECT_URI`, `FRONTEND_URL` set to `https://bytescape.social` |

---

## Verification Results

| Check | Result |
|-------|--------|
| `cargo build` | ✅ PASS — 0 errors |
| `cargo test` | ✅ PASS — 14/14 tests |
| Unsafe string slices | ✅ 0 new |
| Regressions | ✅ None |

---

## Root Cause Analysis

**Bluesky:** The `BLUESKY_CLIENT_ID` env var was set to `http://127.0.0.1:8080/oauth/client-metadata.json` on the server, which Bluesky's PAR endpoint rejects. Default was also localhost. Fixed by updating defaults and noting the env var needs updating.

**Mastodon FK:** `get_or_temp_user_id()` returned a random UUID when no JWT was present. The OAuth callback then tried to create `linked_accounts` with this non-existent user. Now requires valid JWT — users must log in first.

---

## Post-Sprint Handoff

Update ROADMAP.md:
- ✅ "Bluesky OAuth PAR" → Fixed
- ✅ "Mastodon OAuth FK" → Fixed
- Cards BS-129 through BS-132 moved to Done
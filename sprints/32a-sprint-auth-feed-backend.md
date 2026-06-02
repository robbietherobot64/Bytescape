# Sprint 32a — Auth & Feed Core Fixes (Backend)

**Target:** `backend-executor` | **Directory:** `bytescape-server/`

## Background

Sprint 30 user audit revealed blockers in core auth flows and feed interaction. Bluesky OAuth signup fails entirely. Mastodon OAuth redirects to backend port (8080) instead of frontend (1420). Google OAuth backend exists but no frontend UI. Interest bootstrap wipes Mastodon-imported hashtags. Media upload is broken. These fixes are highest priority — without them, new users can't sign up via OAuth and existing users lose their Mastodon hashtags on interest selection.

## Required Changes

### 1. Fix Mastodon OAuth redirect port (8080→1420)

The `mastodon_redirect_uri` config default points to `http://localhost:8080/api/auth/mastodon/callback` (the backend). But the OAuth redirect URL given to Mastodon also uses this — and after callback, the final redirect to `frontend_url` is correct, but Mastodon is told to send the user to 8080 first. The issue is in `api/oauth.rs` where `mastodon_redirect_uri` is passed as the `redirect_uri` parameter to `start_oauth_flow` — this is the callback that Mastodon should redirect to, which must be the backend. So the backend redirect URI is correct as-is. The actual bug is likely in `src/config.rs:53` where `FRONTEND_URL` defaults to `http://localhost:5173` but dev server runs on 1420.

**Check/fix in `src/config.rs` line 53:**
```rust
// Change
.unwrap_or_else(|_| "http://localhost:5173".into())
// To
.unwrap_or_else(|_| "http://localhost:1420".into())
```

Also verify the redirect URL passed to Mastodon's OAuth endpoint in `src/api/oauth.rs:218-279` — ensure it uses FRONTEND_URL for the final redirect after callback completes, not the backend callback itself.

### 2. Fix Bluesky OAuth signup

The Bluesky OAuth authorize endpoint at `src/api/oauth.rs` (GET `/api/auth/bluesky/authorize`) constructs an authorize URL pointing to `bsky.social/oauth/authorize`. The issue may be related to the `bluesky_redirect_uri` config — check `src/config.rs:20-21`. The redirect_uri must be a URL that Bluesky will redirect the user back to after authorization. This must point to the backend callback at `/api/auth/bluesky/callback`.

**Check in `src/api/oauth.rs` the Bluesky authorize handler** — ensure:
- PAR (Pushed Authorization Request) is used correctly (Bluesky requires PAR for OAuth)
- The redirect_uri registered in `bluesky_redirect_uri` matches the one in the authorize URL
- The `client_id` in `bluesky_client_id` is correctly formatted (should be `http://localhost:8080/oauth/client-metadata.json`)

**Check `src/oauth/bluesky.rs:60-74`** — DPoP proof generation, code_challenge construction, and PAR endpoint call. The signup flow likely needs the DPoP-bound token exchange step completed.

### 3. Fix interest bootstrap wiping Mastodon hashtags

**File:** `src/api/subscriptions.rs:175-178`

The `bootstrap_subscriptions` handler deletes ALL bootstrap subscriptions first:
```rust
crate::db::subscriptions::SubscriptionRow::delete_bootstrap_subscriptions(&state.db, user_id)
```

This wipes Mastodon hashtags that were imported as subscriptions (they have `subscription_type='hashtag'` and `category='hashtags'`). The fix: change `delete_bootstrap_subscriptions` to only delete interest-sourced subscriptions, not ALL subscriptions. Or better: merge instead of delete+recreate.

**Approach:** Check `src/db/subscriptions.rs` for `delete_bootstrap_subscriptions` implementation. Either:
- (A) Add a `source_filter` parameter — only delete subscriptions with `source = 'interest'` or `source LIKE 'interest:%'`  
- (B) Change the bootstrap to UPSERT — only add new subscriptions, never delete existing ones from other sources

**Recommendation (B):** Change `bootstrap_subscriptions` to skip creating subscriptions that already exist (same `source_id` + `user_id`), rather than deleting first. Remove the `delete_bootstrap_subscriptions` call entirely.

### 4. Add Google OAuth route/endpoint check

**File:** `src/api/auth.rs:154-251`

Backend handler `google_auth` already exists at `POST /api/auth/google`. It accepts a Google ID token, verifies it, and creates/logs in the user. **No backend changes needed** — this is a frontend-only task (add button to LoginFlow.tsx).

### 5. Fix media upload

**Files:** `src/api/posts.rs`, `src/api/media.rs`, `src/db/media.rs`

Check `POST /api/media/upload` — the multipart handler, S3/local storage path, and DB insert. Verify:
- The `S3_BUCKET` env var defaults to `bytescape-media` — MinIO must have this bucket created
- If `S3_BUCKET` is empty, local filesystem storage should work (check `src/api/posts.rs` for the `media_upload` handler fallback)
- The frontend sends multipart form data with the correct field names

Check `src/main.rs` route registration for `/api/media/upload`.

## Files to Modify

| File | Change |
|------|--------|
| `src/config.rs:53` | Fix `frontend_url` default from `5173` to `1420` |
| `src/api/oauth.rs:172-173,218-395` | Verify redirect URLs use FRONTEND_URL correctly for Mastodon final redirect |
| `src/api/oauth.rs` (Bluesky authorize handler) | Investigate Bluesky OAuth PAR flow — verify DPoP, code_challenge, redirect_uri |
| `src/oauth/bluesky.rs:60-74` | Debug OAuth authorize URL construction |
| `src/api/subscriptions.rs:175-178` | Remove `delete_bootstrap_subscriptions` call; change to UPSERT |
| `src/db/subscriptions.rs` | If needed: add `find_by_source_id` method for UPSERT check |
| `src/api/posts.rs` or `src/api/media.rs` | Investigate `/api/media/upload` — verify handler, storage, error logging |

## Verification

```bash
cd bytescape-server
cargo clippy -- -D warnings
cargo test
```

### Manual verification:
1. Set env: `FRONTEND_URL=http://localhost:1420`, `MASTODON_REDIRECT_URI=http://localhost:8080/api/auth/mastodon/callback`
2. Start server, test Mastodon OAuth flow — user should end up at `localhost:1420/?provider=mastodon&success=true`
3. Test Bluesky OAuth signup — should complete without error
4. Link Mastodon account → verify hashtags appear in subscriptions → select interests via bootstrap → verify Mastodon hashtags still exist

## Boundaries

- Do NOT touch the frontend (LoginFlow, PostCard, ComposerModal) — those are Sprint 32b
- Do NOT touch widget grid or events system
- Do NOT modify AP delivery or chat system

## Post-Sprint Handoff

Update ROADMAP.md "Upcoming" with Sprint 32a completed. Update kanban cards BS-82 (Bluesky OAuth), BS-83 (Mastodon port), BS-86 (interest bootstrap), BS-90 (media upload) to Done.

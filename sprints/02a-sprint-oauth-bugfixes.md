# Sprint 2: OAuth Bug Fixes

**Sprint Number:** 2
**Target:** `bytescape-server/src/config.rs`, `bytescape-server/src/oauth/bluesky.rs`, `bytescape-server/src/api/oauth.rs`
**Agent:** backend-executor
**Date:** 2026-06-01

---

## Background Context

Two OAuth bugs are blocking account linking in production:

### Bug 1: Bluesky OAuth — `InvalidToken` error

**Symptom:** `Error: Invalid token: InvalidToken` from Bluesky

**Root cause:** The `bluesky_client_id` defaults to `http://127.0.0.1:8080/oauth/client-metadata.json`. Bluesky's PAR endpoint validates the `client_id` against its allowlist and rejects localhost URLs. Additionally, Rob wants to move away from app password and use full OAuth for Bluesky.

**Files affected:**
- `src/config.rs` line 46: `bluesky_client_id` default is `http://127.0.0.1:8080/...`
- `src/config.rs` line 47-48: `bluesky_redirect_uri` default is `http://127.0.0.1:8080/...`
- `src/oauth/bluesky.rs` line 312: hardcoded `http://127.0.0.1:8080/oauth/client-metadata.json` in `refresh_session`

**Fix:** Update defaults to `https://bytescape.social`, update redirect URI accordingly.

### Bug 2: Mastodon OAuth — FK constraint on `linked_accounts`

**Symptom:** `insert or update on table "linked_accounts" violates foreign key constraint "linked_accounts_user_id_fkey"`

**Root cause:** `get_or_temp_user_id()` in `src/api/oauth.rs` returns a random UUID when no JWT token is present. The OAuth callback then tries to create a `linked_account` with this non-existent user_id. The user never got created in the `users` table.

**Files affected:**
- `src/api/oauth.rs` line 66-68: `get_or_temp_user_id()` returns random UUID for unauthenticated requests
- `src/api/oauth.rs` line 270: `mastodon_authorize` calls `get_or_temp_user_id()`
- `src/api/oauth.rs` line 349: `mastodon_callback` tries to create `LinkedAccountRow` with the temp user_id

**Fix:** Require valid authentication for account linking (return error if no token). Users should log in before linking accounts.

---

## Required Changes

### 1. Fix Bluesky config defaults

**File:** `bytescape-server/src/config.rs`

Change:
```rust
bluesky_client_id: env::var("BLUESKY_CLIENT_ID")
    .unwrap_or_else(|_| "http://127.0.0.1:8080/oauth/client-metadata.json".to_string()),
bluesky_redirect_uri: env::var("BLUESKY_REDIRECT_URI")
    .unwrap_or_else(|_| "http://127.0.0.1:8080/api/auth/bluesky/callback".to_string()),
```

To:
```rust
bluesky_client_id: env::var("BLUESKY_CLIENT_ID")
    .unwrap_or_else(|_| "https://bytescape.social/oauth/client-metadata.json".to_string()),
bluesky_redirect_uri: env::var("BLUESKY_REDIRECT_URI")
    .unwrap_or_else(|_| "https://bytescape.social/api/auth/bluesky/callback".to_string()),
```

### 2. Fix hardcoded client_id in `refresh_session`

**File:** `bytescape-server/src/oauth/bluesky.rs` line 312

Change:
```rust
let client_id = "http://127.0.0.1:8080/oauth/client-metadata.json";
```

To use the config or at minimum use the correct domain. Since this function takes `account` (which has the Bluesky client_id stored in `linked_accounts.metadata`), use that if available, otherwise use the domain from config. Simpler fix — just change to `https://bytescape.social/oauth/client-metadata.json` as fallback:
```rust
let client_id = account.metadata.get("client_id")
    .and_then(|v| v.as_str())
    .unwrap_or("https://bytescape.social/oauth/client-metadata.json");
```

Or if that's too fragile, pass the domain as a parameter.

### 3. Require authentication for account linking

**File:** `bytescape-server/src/api/oauth.rs` line 270

Change `mastodon_authorize` to require a valid JWT:
```rust
async fn mastodon_authorize(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(query): Query<MastodonAuthorizeQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?; // was get_or_temp_user_id
    // ... rest unchanged
}
```

Similarly check `bluesky_authorize` at line 84 — change `get_or_temp_user_id` to `extract_user_id`.

### 4. Add FRONTEND_URL to production .env

The production `.env` on the server needs:
```
BLUESKY_CLIENT_ID=https://bytescape.social/oauth/client-metadata.json
BLUESKY_REDIRECT_URI=https://bytescape.social/api/auth/bluesky/callback
MASTODON_REDIRECT_URI=https://bytescape.social/api/auth/mastodon/callback
FRONTEND_URL=https://bytescape.social
```

---

## Files to Modify

| File | Change |
|------|--------|
| `src/config.rs` | Fix `bluesky_client_id` and `bluesky_redirect_uri` defaults to `https://bytescape.social` |
| `src/oauth/bluesky.rs` | Fix hardcoded `http://127.0.0.1:8080` in `refresh_session` |
| `src/api/oauth.rs` | Change `get_or_temp_user_id` → `extract_user_id` in `bluesky_authorize` and `mastodon_authorize` |
| `.env` (production) | Add `BLUESKY_CLIENT_ID`, `BLUESKY_REDIRECT_URI`, `MASTODON_REDIRECT_URI`, `FRONTEND_URL` |

---

## Verification

```bash
cd bytescape-server && cargo build 2>&1 | grep -E "^error"
cd bytescape-server && cargo test 2>&1 | tail -20
```

Manual tests:
1. Login to Bytescape
2. Try Bluesky OAuth link → should redirect to Bluesky authorize page
3. Try Mastodon OAuth link → should redirect to Mastodon authorize page

---

## Boundaries

**Do NOT:**
- Change the Bluesky app password flow (that's a separate, longer sprint)
- Modify the `linked_accounts` table schema
- Add new OAuth providers

---

## Post-Sprint Handoff

After sprint, update ROADMAP.md Known Issues:
- Move "Bluesky OAuth PAR" from 🟡 High to ✅ Fixed
- Move "Mastodon OAuth FK" from 🟡 High to ✅ Fixed
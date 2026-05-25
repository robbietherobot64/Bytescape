# Sprint 10a — Backend Agent: Profile Resolution Fix & Feed Consolidation

**Target scope:** `bytescape-server/` only  
**Agent role:** Backend Rust agent  
**Estimated effort:** ~250 new/modified lines across 5 files  
**Dependency:** None — can run independently  

---

## Background Context

The credential-based Bluesky linking flow (`POST /api/accounts/link` with app password) works for authentication and profile stats but has a critical performance bug during follow-subscription population.

### The Bug

When a user links their Bluesky account, `link_account_credentials` in `accounts.rs`:

1. Calls `get_follows()` — returns a `Vec<String>` of DIDs (correct, fast, 1 API call)
2. Calls `batch_get_profiles()` — iterates EACH DID and makes **2 individual `getProfile` calls** (one in `get_profile` for stats, one in `get_handle` for the handle). For 200 follows = 400 API calls, all sequential = timeout or rate-limit crash.

**Root cause:** `batch_get_profiles` (bluesky.rs:449-459) does not need to exist at all. The `getFollows` Bluesky API response already contains `handle` and `displayName` per follow entry — we just need to extract them.

### Crash History

The previous version of this code used `&text[..200]` for error truncation, which panicked on short error bodies (like `{"error":"MethodNotImplemented","message":"Method Not Implemented"}` — 73 bytes). That was fixed with a `truncate()` helper. **This sprint eliminates the architectural problem entirely** so no individual `getProfile` calls are made for follows.

---

## Required Changes

### 1. Fix `get_follows()` to return handle + displayName

**File:** `bytescape-server/src/oauth/bluesky.rs`

**Current signature** (line 403):
```rust
pub async fn get_follows(...) -> Result<Vec<String>, String>
```

**New signature:**
```rust
pub async fn get_follows(...) -> Result<Vec<(String, String, String)>, String>
// Returns Vec<(did, handle, display_name)>
```

**Logic:** Each entry in the `follows` JSON array already has `did`, `handle`, and `displayName` fields. Extract all three instead of just `did`.

**Changes:**
- Change `let mut all: Vec<String>` → `let mut all: Vec<(String, String, String)>`
- Inside the loop, extract `f["did"]`, `f["handle"]`, `f["displayName"]` from each follow object
- Push `(did, handle, display_name_or_empty)` tuples
- Update all callers' type expectations

### 2. Eliminate `batch_get_profiles()` entirely

**File:** `bytescape-server/src/oauth/bluesky.rs`

**Action:** Delete the `batch_get_profiles` function (lines 449-459) and the `get_handle` helper function (lines 461-469).

**Why:** Both exist solely to resolve follow DIDs into handles/display names — but `getFollows` already provides that data. No caller needs full profile resolution for follows anymore.

### 3. Update `link_account_credentials()` — Bluesky arm

**File:** `bytescape-server/src/api/accounts.rs`  

**Current flow (lines 154-192):**
```
get_follows(&http, &did, &access_token, &pds_url)
  → Vec<String> (DIDs only)
  → batch_get_profiles(&http, &follow_dids, &access_token, &pds_url)
  → for each (did, handle, display) → SubscriptionRow::create(...)
```

**New flow:**
```
get_follows(&http, &did, &access_token, &pds_url)
  → Vec<(did, handle, display_name)>  (handle + display already included)
  → for each (did, handle, display) → SubscriptionRow::create(...)
```

**Changes:**
- Remove the `batch_get_profiles` call entirely
- Use the handle + display_name directly from the `get_follows` tuples
- The `prof_did` variable is unused in the current create subscription — this is fine, keep the same subscription creation but pass `prof_handle` directly
- **Add a hard limit of 50 follows** populated at link time to keep response time under 3s. Log a warning if more exist. They can refresh via `POST /api/accounts/refresh-follows`.

### 4. Update `refresh_follows()` — same pattern

**File:** `bytescape-server/src/api/accounts.rs` (lines 333-390)

**Same change as #3:** Remove the `batch_get_profiles` call, iterate `get_follows` tuples directly.

**Also add the 50-follow limit here** to match the link-time behavior.

### 5. Update `mutual_friends()` — fix mutual profile resolution

**File:** `bytescape-server/src/api/accounts.rs` (lines 294-326)

The `mutual_friends` function calls `get_follows` (returns DIDs), `get_followers` (returns DIDs), computes intersection, then calls `batch_get_profiles` for display names.

**Changes:**
- Change `get_followers` to return `Vec<(String, String, String)>` as well (extract `did`, `handle`, `displayName` from the `followers` array — same pattern as getFollows)
- Compute mutuals by DID intersection
- Use handle/displayName directly from the `get_followers` result instead of calling `batch_get_profiles`
- Set the `avatar` field from `f["avatar"]` in `get_followers` — pass it through the tuple or through a dedicated struct

**Alternative simpler approach:** Keep `mutual_friends` as-is conceptually but:
- Make `get_followers` also return `(did, handle, display_name)`
- Build a `HashMap<did, (handle, display_name)>` from the followers list
- Use it to populate the mutual list without any extra API calls

### 6. Add combined feed endpoint

**File:** `bytescape-server/src/api/feed.rs`

**Current state:** 
- `GET /api/feed/interests?ids=...` — interest-based public content + linked-account timeline (merged)
- `GET /api/feed` — linked-account timelines only (falls back to discover)
- Frontend `loadFeed()` calls interests first, then aggregated, then discover — too many round trips

**Add a new endpoint:**
```
GET /api/feed/combined?ids=...  (ids = interest IDs, optional)
```

**Logic:**
1. Parse interest IDs from query param (optional)
2. If interest IDs provided, fetch interest-based public content (same as interest_feed's sections 1-3)
3. If user is authenticated AND has linked Bluesky account, fetch timeline (same as section 4, max 20 posts)
4. Merge, deduplicate by post ID, sort by created_at desc, limit 100
5. Return FeedResponse

**Why separate from interest_feed?** Cleaner semantics. `interest_feed` stays as pure interest-based content. `combined` is the "everything" feed the frontend should use.

**Register the route** in the `routes()` function.

### 7. Token refresh for credential-linked Bluesky sessions

**File:** `bytescape-server/src/oauth/bluesky.rs`

**Problem:** Credential-linked Bluesky sessions use the JWT from `createSession` as a Bearer token. These JWTs expire after ~2 hours. Once expired, timeline fetches (`getTimeline`) and profile fetches (`getProfile`) will return 401/403 errors with no automatic recovery.

**Solution:** Add a `refresh_session` function that re-authenticates using stored credentials.

**New function to add:**
```rust
/// Refresh an expiring Bluesky session. Uses stored app-password credentials
/// to call createSession again and obtain a fresh JWT.
/// Returns (new_access_token, new_did, new_handle).
pub async fn refresh_session(
    http: &reqwest::Client,
    identifier: &str,
    password: &str,
    pds_url: &str,
) -> Result<(String, String, String), String>
```

**Note:** This requires storing the app-password credential at link time. Currently, `link_account_credentials` does NOT store the password — only the session JWT.

**Decision required:**
- Option A: Store the app password (encrypted) in a new column `credential_secret` on `linked_accounts` — allows automatic refresh.
- Option B: Store nothing extra; when timeline fetch fails, return an error to the frontend and prompt the user to re-link.

**For this sprint, implement Option B** (simpler): When `fetch_bluesky_timeline` detects a 401/403 from the timeline endpoint, return a specific error that the frontend can surface as "Session expired — please re-link your Bluesky account in Settings."

**Changes:**
- Add a `SessionStatus` enum or error variant to distinguish "session expired" from "network error"
- In `fetch_bluesky_timeline` (feed.rs:702-766), after the Bearer auth path returns a 401/403, log a specific warning and return `Err("Session expired")` instead of `Err("Bluesky timeline error (401): ...")`
- The frontend can check for "Session expired" in the error message and show a "Re-link Bluesky" button

**Alternative — Session health endpoint:**
Add `GET /api/accounts/health` that pings `getProfile` for each linked account and returns `{ "bluesky": "ok" | "expired", "mastodon": "ok" | "expired" }`. The frontend calls this on startup and shows warnings for expired sessions.

### 8. Mastodon follow subscription population

**Files:** `bytescape-server/src/api/accounts.rs`, `bytescape-server/src/oauth/mastodon.rs`, `bytescape-server/src/api/oauth.rs`

**Current state:** 
- The Mastodon arm of `link_account_credentials` (lines 205-243) logs in, creates a linked account row, but does NOT fetch Mastodon follows or create subscriptions for them. Only Bluesky got follow subscription population.
- The Mastodon OAuth callback `mastodon_callback` (oauth.rs:282-334) also does NOT populate follow subscriptions.
- The frontend only uses the OAuth path for Mastodon (not credential-based `login_with_password`), so the credential-arm fix alone won't reach users.

**Changes:**

**a) Add `get_follows` to Mastodon API client** (mastodon.rs):

```rust
/// Fetch accounts this user follows (paginated).
pub async fn get_follows(&self, limit: u32) -> Result<Vec<(String, String, String)>, String> {
    let result = self.api_call(
        "/api/v1/accounts/verify_credentials",  // first get own ID
        vec![],
    ).await?;
    let my_id = result["id"].as_str().ok_or("No ID")?;
    
    let follows_result = self.api_call(
        &format!("/api/v1/accounts/{}/following", my_id),
        vec![("limit", &limit.to_string())],
    ).await?;
    
    let arr = follows_result.as_array().ok_or("Expected array")?;
    Ok(arr.iter().map(|f| {
        let did = f["id"].as_str().unwrap_or("").to_string();
        let handle = f["acct"].as_str().unwrap_or("").to_string();
        let display = f["display_name"].as_str().unwrap_or("").to_string();
        (did, handle, display)
    }).collect())
}
```

**b) Add follow population to Mastodon arm** (accounts.rs):

After the Mastodon login and account creation succeeds (around line 231), add:
```rust
// Populate follow subscriptions from linked Mastodon account
let masto_client = oauth::mastodon::MastodonApiClient::new(&access_token, instance);
if let Ok(follows) = masto_client.get_follows(50).await {
    for (_id, handle, display) in &follows {
        let label = if display.is_empty() { handle } else { display };
        let _ = crate::db::subscriptions::SubscriptionRow::create(
            &state.db,
            user_id,
            "mastodon",
            handle,
            label,
            "👤",
            "follows",
        ).await;
    }
    tracing::info!("Populated {} follow subscriptions from linked Mastodon account", follows.len());
}
```

**Note:** `access_token` and `instance` are bound variables inside the Mastodon arm. Use those directly — they are already `String` types.

**c) Add follow population to Mastodon OAuth callback** (oauth.rs, after account creation succeeds around line 327):

```rust
// Populate follow subscriptions from linked Mastodon account
let masto_client = oauth::mastodon::MastodonApiClient::new(&token.access_token, &pending.instance);
if let Ok(follows) = masto_client.get_follows(&external_id, 50).await {
    for (_id, handle, display, _avatar) in &follows {
        let label = if display.is_empty() { handle } else { display };
        let _ = crate::db::subscriptions::SubscriptionRow::create(
            &state.db,
            pending.user_id,
            "mastodon",
            handle,
            label,
            "👤",
            "follows",
        ).await;
    }
}
```

**Critical path:** The frontend `AccountsScreen.tsx` only uses OAuth for Mastodon linking (not credential-based). If only the credential arm gets follow population, Mastodon users will never see follows in sidebar.

**d) Add Mastodon credential-based linking to the frontend** (AccountsScreen.tsx)

**Problem:** The current frontend's Mastodon linking section only offers OAuth (redirect-based). Many Mastodon instances block API app registration (`POST /api/v1/apps`), causing the `mastodon_authorize` endpoint to fail before the user even reaches the OAuth consent page. The user reports: "screen reloads and takes you to the feed on the 'Welcome' interest picker screen" — the OAuth error gets caught and the user is left on the feed with no Mastodon connection.

**Solution:** Add a credential-based Mastodon linking option in `AccountsScreen.tsx`, similar to the Bluesky credential form:

- When user picks Mastodon, show TWO options: "Link with email + password" (credential) or "Link with OAuth" (redirect)
- The credential form uses `accountApi.linkWithCredentials({ provider: 'mastodon', identifier: email, password, instance })` — this calls the existing `link_account_credentials` Mastodon arm which already uses `oauth::mastodon::login_with_password`.
- The OAuth option stays as fallback for instances where password grant is disabled.

**Why credential-based over OAuth for Mastodon?**
- OAuth app registration fails on many instances (indiweb.social, etc.)
- Credential-based linking works universally where the Mastodon API is accessible
- Backend already has the full implementation in `link_account_credentials` (accounts.rs:198-266)
- Same pattern as the working Bluesky credential flow — validated UX

**e) Fix hardcoded redirect URI in `login_with_password`** (mastodon.rs:296-297):

The redirect URI is hardcoded as `"http://localhost:8080/oauth/mastodon/callback"`. Replace with `state.config.mastodon_redirect_uri` to make it configurable and support production deployments. This prevents app registration failures on instances that require HTTPS callback URLs.

---

## Files to Modify

| File | Changes |
|------|---------|
| `bytescape-server/src/oauth/bluesky.rs` | `get_follows` → return tuples; `get_followers` → return tuples with avatar; delete `batch_get_profiles`; delete `get_handle`; audit string slicing; add `refresh_session` stub |
| `bytescape-server/src/oauth/mastodon.rs` | Add `get_follows(limit)` method to `MastodonApiClient`; fix hardcoded redirect_uri in `login_with_password` to use config |
| `bytescape-server/src/api/accounts.rs` | `link_account_credentials`: remove batch_get_profiles in Bluesky arm, use follows tuples directly; add follow population in Mastodon arm; add 50-follow limit to both; `refresh_follows`: same; `mutual_friends`: use followers tuples directly |
| `bytescape-server/src/api/oauth.rs` | `mastodon_callback`: add follow subscription population matching the credential-arm pattern (uses `token.access_token`, `pending.instance`, `external_id`) |
| `bytescape-server/src/api/feed.rs` | Add `GET /api/feed/combined` route + handler; `fetch_bluesky_timeline`: detect 401/403 → return "Session expired" error; register combined route in `routes()` |
| `bytescape-frontend/src/screens/AccountsScreen.tsx` | Add Mastodon credential-based linking option (email + password) alongside existing OAuth option. Use `accountApi.linkWithCredentials()` — backend already supports it via `login_with_password`. This is a frontend-only change; no new backend endpoint needed. |

---

## Verification

1. `cargo build` must pass with no new warnings (existing 51 pre-existing warnings are fine)
2. `cargo test` must pass
3. Manual test sequence:
   ```
   POST /api/auth/login → get JWT
   POST /api/accounts/link {"provider":"bluesky","identifier":"handle.bsky.social","password":"app-password"}
     → must return within 10s (NOT 60+s)
     → must create subscription rows for at least first 50 follows
   GET /api/subscriptions → must show "follows" category subscriptions
   GET /api/friends → must return mutual follows with handles + display names
   ```
4. Mastodon follows test:
   ```
   POST /api/accounts/link {"provider":"mastodon","identifier":"email","password":"password","instance":"mastodon.social"}
     → must create linked account + follow subscriptions
   ```
5. `rg '&text\[\.\.'` must return zero matches across the entire server crate
6. `rg 'batch_get_profiles'` must return zero matches (function deleted)

---

## Boundaries / What to NOT Do

- **Do not** write new error types or restructure error handling
- **Do not** modify the DB schema or write new migrations (unless storing credential_secret for token refresh, which is deferred)
- **Do not** remove or rename the `truncate` function
- **Do not** implement full OAuth flows for either platform (credential-based only)
- **Do not** add Mastodon timeline refresh in `refresh_follows` (that endpoint is Bluesky-only for now)
- **Known limitation:** Some Mastodon instances block API app registration (`POST /api/v1/apps`). The `mastodon_authorize` endpoint will return "Mastodon app registration failed" for these instances. This is an upstream limitation, not a code bug. A future sprint could add a manual app registration fallback.

---

## Post-Sprint Handoff

After completion, update ROADMAP.md "Done" section with:
- `get_follows` returns (did, handle, display_name) tuples
- `get_followers` returns (did, handle, display_name, avatar) tuples
- `batch_get_profiles` and `get_handle` removed
- Follow subscription population uses handle/display_name from getFollows response directly (no extra API calls)
- Hard limit of 50 follows populated at link time for both Bluesky and Mastodon
- `GET /api/feed/combined` endpoint added that merges interest content + linked-account timelines
- Bluesky session expiry detection: fetch_bluesky_timeline returns "Session expired" on 401/403
- Mastodon follow subscription population added to both credential arm and OAuth callback
- Mastodon `login_with_password` redirect_uri now uses config instead of hardcoded value
- Mastodon credential-based linking added to AccountsScreen (alongside OAuth)
- All `&text[..N]` patterns eliminated in server crate

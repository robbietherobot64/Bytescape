# Sprint 11a — Backend: Generic ActivityPub Account Linking

**Target:** `bytescape-server/` (backend-executor sub-agent)

---

## Target Scope

Build a platform-detection system and wire credential-based linking for Mastodon, Pixelfed, and Lemmy. Fix remaining Mastodon bugs (hardcoded redirect_uri, missing OAuth follow import). Add followed-hashtag import.

---

## Background Context

### Current state
- **Mastodon credential linking** works in the backend (`oauth/mastodon.rs::login_with_password`, line 283) but has a hardcoded redirect_uri at line 296.
- **Mastodon OAuth callback** (`api/oauth.rs::mastodon_callback`, line 282) creates the LinkedAccountRow but never populates follows — that block is completely missing (line 315-328: DB create, then immediate redirect).
- **`link_account_credentials`** already handles `provider: "mastodon"` at `api/accounts.rs:302-370` — calls `login_with_password`, creates account row, populates follows via `get_follows(external_id, 50)`. This WORKS, but is limited to 50 and doesn't import hashtags.
- **No support for Lemmy, Pixelfed, PeerTube, PieFed** — they need their own OAuth modules.
- **`refresh_follows`** (accounts.rs:432) is Bluesky-only.
- The Mastodon OAuth `register_app` calls `POST /api/v1/apps` which fails on restrictive instances — this is the reason OAuth doesn't work for some servers. Credential-based login (password grant) bypasses this entirely.

### Platform APIs
| Platform | Login | Follows endpoint | Timeline endpoint | Hashtags endpoint |
|----------|-------|-----------------|-------------------|-------------------|
| Mastodon | `POST /oauth/token` (password grant) | `GET /api/v1/accounts/{id}/following` | `GET /api/v1/timelines/home` | `GET /api/v1/followed_tags` |
| Pixelfed | Same as Mastodon | Same | Same | Same |
| Lemmy | `POST /api/v3/user/login` → JWT | `GET /api/v3/community/list?type_=Subscribed` | `GET /api/v3/post/list?type_=Subscribed` | N/A (use communities as feeds) |

### Auto-detection via nodeinfo
- Probe `GET {instance}/.well-known/nodeinfo` → returns JSON with `links` array
- Follow the `rel="http://nodeinfo.diaspora.software/ns/schema/2.0"` link
- Parse `software.name` field → "mastodon", "pixelfed", "lemmy", etc.

---

## Required Changes

### 1. Fix `login_with_password` hardcoded redirect_uri
**File:** `src/oauth/mastodon.rs:283-355`

Change the function signature to accept `redirect_uri: &str`:
```
pub async fn login_with_password(
    http: &reqwest::Client,
    instance: &str,
    email: &str,
    password: &str,
    redirect_uri: &str,   // ← NEW parameter
) -> Result<(String, String, String, String), String> {
```

Replace line 296:
```
// BEFORE:
("redirect_uris", "http://localhost:8080/oauth/mastodon/callback"),
// AFTER:
("redirect_uris", redirect_uri),
```

**Update caller** in `accounts.rs:308-311`:
```
let (access_token, handle, display_name, external_id) =
    oauth::mastodon::login_with_password(
        &http, instance, &req.identifier, &req.password,
        &state.config.mastodon_redirect_uri,
    )
```

---

### 2. Add follow (and hashtag) population to Mastodon OAuth callback
**File:** `src/api/oauth.rs:315-328`

After the `LinkedAccountRow::create()` block (line 315-328), add:

```rust
// Populate follow subscriptions from newly linked Mastodon account
let client = oauth::mastodon::MastodonApiClient::new(&token.access_token, &pending.instance);
match client.get_follows(external_id, 0).await {
    Ok(follows) => {
        let mut count = 0usize;
        for (_id, fhandle, fdisplay, _favatar) in &follows {
            let label = if fdisplay.is_empty() { fhandle } else { fdisplay };
            let _ = crate::db::subscriptions::SubscriptionRow::create(
                &state.db, pending.user_id,
                "mastodon", fhandle, label, "👤", "follows",
            ).await;
            count += 1;
        }
        tracing::info!("OAuth callback: populated {} mastodon follows", count);
    }
    Err(e) => { tracing::warn!("OAuth callback: failed fetch mastodon follows: {}", e); }
}

// Import followed hashtags
match client.get_followed_hashtags().await {
    Ok(tags) => {
        for tag in &tags {
            let _ = crate::db::subscriptions::SubscriptionRow::create(
                &state.db, pending.user_id,
                "hashtag", &format!("mastodon:{}", tag), &format!("#{}", tag), "#", "hashtags",
            ).await;
        }
        tracing::info!("OAuth callback: imported {} mastodon hashtags", tags.len());
    }
    Err(e) => { tracing::warn!("OAuth callback: failed fetch mastodon hashtags: {}", e); }
}
```

Note: `get_follows(external_id, 0)` — passing 0 for limit means "all" (change the existing function to interpret 0 as no limit, or pass a large number like 999).

---

### 3. Add `get_followed_hashtags` to MastodonApiClient
**File:** `src/oauth/mastodon.rs` (inside `impl MastodonApiClient`, after `get_hashtag_timeline` at line 257)

```rust
pub async fn get_followed_hashtags(&self) -> Result<Vec<String>, String> {
    let url = format!("{}/api/v1/followed_tags", self.instance);
    let resp = self.http.get(&url)
        .header("Authorization", format!("Bearer {}", self.access_token))
        .send().await.map_err(|e| format!("Followed tags failed: {}", e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("Read: {}", e))?;
    if !status.is_success() { return Err(format!("Followed tags error ({}): {}", status.as_u16(), text)); }
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("JSON: {}", e))?;
    let mut tags = Vec::new();
    if let Some(arr) = json.as_array() {
        for tag in arr {
            if let Some(name) = tag["name"].as_str() {
                tags.push(name.trim_start_matches('#').to_string());
            }
        }
    }
    Ok(tags)
}
```

Also **update `get_follows`** to accept 0 as "no limit" (or change limit parameter to `Option<u32>`):

```rust
pub async fn get_follows(&self, account_id: &str, limit: u32) -> Result<Vec<(String, String, String, Option<String>)>, String> {
    let effective_limit = if limit == 0 { 80u32 } else { limit };
    // ... use effective_limit in the URL ...
}
```

---

### 4. Create `oauth/nodeinfo.rs` — Platform Detection
**File:** NEW: `src/oauth/nodeinfo.rs`

```rust
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq)]
pub enum FediversePlatform {
    Mastodon,
    Pixelfed,
    Lemmy,
    PeerTube,
    Unknown,
}

/// Detect the Fediverse platform from an instance URL.
pub async fn detect_platform(http: &reqwest::Client, instance: &str) -> Result<FediversePlatform, String> {
    let base = instance.trim_end_matches('/');
    let base = if !base.starts_with("http") { format!("https://{}", base) } else { base.to_string() };

    // Step 1: Get well-known nodeinfo link
    let wk_url = format!("{}/.well-known/nodeinfo", base);
    let resp = http.get(&wk_url).send().await.map_err(|e| format!("nodeinfo request failed: {}", e))?;
    let status = resp.status();
    if !status.is_success() {
        // No nodeinfo — try Mastodon API as best-effort fallback
        return Ok(FediversePlatform::Mastodon);
    }
    let wk: serde_json::Value = resp.json().await.map_err(|e| format!("nodeinfo parse: {}", e))?;

    // Step 2: Find nodeinfo 2.0 link
    let links = wk["links"].as_array().ok_or("No links in nodeinfo well-known")?;
    let ni_2_0 = links.iter().find(|l| {
        l["rel"].as_str() == Some("http://nodeinfo.diaspora.software/ns/schema/2.0")
    });
    let ni_href = ni_2_0.and_then(|l| l["href"].as_str()).ok_or("No nodeinfo 2.0 link")?;

    // Step 3: Fetch nodeinfo data
    let ni_url = if ni_href.starts_with("http") { ni_href.to_string() } else { format!("{}{}", base, ni_href) };
    let ni_resp = http.get(&ni_url).send().await.map_err(|e| format!("nodeinfo 2.0 request: {}", e))?;
    let ni: serde_json::Value = ni_resp.json().await.map_err(|e| format!("nodeinfo 2.0 parse: {}", e))?;

    let software = ni["software"]["name"].as_str().unwrap_or("").to_lowercase();
    match software.as_str() {
        "mastodon" => Ok(FediversePlatform::Mastodon),
        "pixelfed" => Ok(FediversePlatform::Pixelfed),
        "lemmy" => Ok(FediversePlatform::Lemmy),
        "peertube" => Ok(FediversePlatform::PeerTube),
        _ => Ok(FediversePlatform::Unknown),
    }
}
```

**Register in `src/oauth/mod.rs`:**
```rust
pub mod nodeinfo;
```

---

### 5. Create `oauth/lemmy.rs` — Lemmy API Module
**File:** NEW: `src/oauth/lemmy.rs`

Implement two key functions:

**`login(http, instance, email, password)`**:
- POST `{instance}/api/v3/user/login` with `{ username_or_email, password }` as JSON
- Returns `(jwt, username, user_id)`

**`get_communities(http, instance, jwt, limit)`**:
- GET `{instance}/api/v3/community/list?type_=Subscribed&limit={limit}`
- Auth: `Authorization: Bearer {jwt}`
- Returns `Vec<(community_id, name, title)>`

Example skeleton:

```rust
pub async fn login(http: &reqwest::Client, instance: &str, email: &str, password: &str) -> Result<(String, String, i64), String> {
    let base = normalize_instance(instance);
    let url = format!("{}/api/v3/user/login", base);
    let body = serde_json::json!({ "username_or_email": email, "password": password });
    let resp = http.post(&url).json(&body).send().await.map_err(|e| format!("Lemmy login: {}", e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("Read: {}", e))?;
    if !status.is_success() { return Err(format!("Lemmy login ({}): {}", status.as_u16(), text)); }
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("JSON: {}", e))?;
    let jwt = json["jwt"].as_str().ok_or("No jwt")?.to_string();
    let name = json["local_user_view"]["person"]["name"].as_str().unwrap_or("").to_string();
    let id = json["local_user_view"]["person"]["id"].as_i64().unwrap_or(0);
    Ok((jwt, name, id))
}

pub async fn get_communities(http: &reqwest::Client, instance: &str, jwt: &str, limit: u32) -> Result<Vec<(i64, String, String)>, String> {
    let base = normalize_instance(instance);
    let url = format!("{}/api/v3/community/list?type_=Subscribed&limit={}", base, limit);
    let resp = http.get(&url).header("Authorization", format!("Bearer {}", jwt)).send().await.map_err(|e| format!("Lemmy communities: {}", e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("Read: {}", e))?;
    if !status.is_success() { return Err(format!("Lemmy communities ({}): {}", status.as_u16(), text)); }
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("JSON: {}", e))?;
    let mut communities = Vec::new();
    if let Some(arr) = json["communities"].as_array() {
        for c in arr {
            let cid = c["community"]["id"].as_i64().unwrap_or(0);
            let name = c["community"]["name"].as_str().unwrap_or("").to_string();
            let title = c["community"]["title"].as_str().unwrap_or(&name).to_string();
            communities.push((cid, name, title));
        }
    }
    Ok(communities)
}

fn normalize_instance(instance: &str) -> String {
    let b = instance.trim_end_matches('/');
    if !b.starts_with("http") { format!("https://{}", b) } else { b.to_string() }
}
```

**Register in `src/oauth/mod.rs`:**
```rust
pub mod lemmy;
```

---

### 6. Wire generic linking in `link_account_credentials`
**File:** `src/api/accounts.rs` (in the `link_account_credentials` function)

Add a new provider arm before the existing "mastodon" and "bluesky" arms:

```rust
"fediverse" | "auto" => {
    let instance = req.instance.as_deref()
        .ok_or_else(|| AppError::BadRequest("Instance URL required".into()))?;

    let platform = oauth::nodeinfo::detect_platform(&http, instance).await
        .unwrap_or(oauth::nodeinfo::FediversePlatform::Mastodon);

    match platform {
        oauth::nodeinfo::FediversePlatform::Mastodon |
        oauth::nodeinfo::FediversePlatform::Pixelfed => {
            // Use existing Mastodon credential flow
            let (access_token, handle, display_name, external_id) =
                oauth::mastodon::login_with_password(
                    &http, instance, &req.identifier, &req.password,
                    &state.config.mastodon_redirect_uri,
                ).await.map_err(|e| AppError::Internal(format!("Mastodon login failed: {}", e)))?;

            // ... create LinkedAccountRow (same as existing mastodon arm) ...
            // ... import follows (same as existing, but use DID as source_id like Bluesky) ...
            // ... import followed hashtags (from MastodonApiClient::get_followed_hashtags) ...
        }
        oauth::nodeinfo::FediversePlatform::Lemmy => {
            let (jwt, username, user_id) = oauth::lemmy::login(
                &http, instance, &req.identifier, &req.password,
            ).await.map_err(|e| AppError::Internal(format!("Lemmy login failed: {}", e)))?;

            // ... create LinkedAccountRow (provider="lemmy") ...
            // Store jwt as access_token, user_id in metadata

            // Import communities as feeds
            match oauth::lemmy::get_communities(&http, instance, &jwt, 500).await {
                Ok(communities) => {
                    for (_cid, name, title) in &communities {
                        let _ = crate::db::subscriptions::SubscriptionRow::create(
                            &state.db, user_id,
                            "lemmy_community",
                            name, title, "📡", "feeds",
                        ).await;
                    }
                }
                Err(e) => { tracing::warn!("Failed to fetch Lemmy communities: {}", e); }
            }
        }
        _ => {
            return Err(AppError::BadRequest("Unsupported Fediverse platform".into()));
        }
    }
}
```

**Also update the existing `"mastodon"` arm** (line 302): 
- Remove the `limit=50` from `get_follows` call (pass 0 for "all")
- Use the DID-based source_id pattern (like we did for Bluesky) instead of handle: the Mastodon `get_follows` returns `(id, acct, display_name, avatar)` — use `id` as `source_id` instead of `acct`
- Add followed hashtag import (call `get_followed_hashtags`)

---

### 7. Update `refresh_follows` to support Mastodon
**File:** `src/api/accounts.rs:432` (current `refresh_follows` function)

Currently Bluesky-only — loops over `find_by_provider(&state.db, user_id, "bluesky")`.

**Either:**
- Rename to `refresh_bluesky` and create a new `refresh_mastodon` function
- **Or** (simpler) make `refresh_follows` handle both providers by checking `acct.provider`

Add a mastodon branch inside the loop:
```rust
for acct in &accounts {
    match acct.provider.as_str() {
        "bluesky" => { /* existing bluesky refresh code */ }
        "mastodon" => {
            let instance = acct.metadata["instance"].as_str().unwrap_or("mastodon.social");
            let client = oauth::mastodon::MastodonApiClient::new(&acct.access_token, instance);
            match client.get_follows(&acct.external_id, 0).await {
                Ok(follows) => { /* create follow subscriptions with mastodon source */ }
                Err(e) => { tracing::warn!(...); }
            }
        }
        _ => {}
    }
}
```

Add a new endpoint for generic refresh, or update the existing route.

---

### 8. Export new modules
**File:** `src/oauth/mod.rs`
```rust
pub mod nodeinfo;
pub mod lemmy;
```

---

## Files to Modify

| File | Changes |
|------|---------|
| `src/oauth/mastodon.rs` | Fix redirect_uri param, add `get_followed_hashtags`, update `get_follows` to accept 0=all |
| `src/oauth/nodeinfo.rs` | **NEW** — `detect_platform()` using nodeinfo well-known |
| `src/oauth/lemmy.rs` | **NEW** — `login()`, `get_communities()` for Lemmy |
| `src/oauth/mod.rs` | Export `nodeinfo`, `lemmy` modules |
| `src/api/oauth.rs` | Add follow+hashtag import to `mastodon_callback` |
| `src/api/accounts.rs` | Add `"fediverse"` provider arm, update Mastodon arm (DID source_id, remove 50 limit, hashtag import), update `refresh_follows` for Mastodon |

---

## Verification

```bash
cd bytescape-server
cargo check  # must pass cleanly (pre-existing 49 warnings OK)
cargo test    # run existing tests
```

### Manual test sequence
1. **Mastodon credential linking**: POST `/api/accounts/link` with `{ provider: "mastodon", identifier: "email@example.com", password: "xxx", instance: "mastodon.social" }` — verify account row created, follows imported, hashtags imported
2. **OAuth callback**: Link via OAuth on a Mastodon instance that allows app registration — verify follows and hashtags are imported after callback
3. **Nodeinfo detection**: POST with `{ provider: "fediverse", identifier: "email", password: "xxx", instance: "lemmy.world" }` — verify it detects Lemmy and uses Lemmy login
4. **Pixelfed detection**: Same with `instance: "pixelfed.social"` — verify it uses Mastodon API path
5. **Unknown instance**: Try an instance without nodeinfo — verify it falls back to Mastodon API

---

## Boundaries

- Do NOT modify the Bluesky import logic (it's working)
- Do NOT touch the frontend code
- Do NOT implement PeerTube, PieFed, or other platforms beyond Mastodon/Pixelfed/Lemmy
- Do NOT add full Lemmy timeline import — just community subscriptions for now
- Do NOT modify the ActivityPub federation module (`activitypub/`)
- Keep the `"mastodon"` explicit provider working alongside `"fediverse"` auto-detect
- Pixelfed reuses the Mastodon API module entirely — no separate Pixelfed code needed

---

## Post-Sprint Handoff

Update `ROADMAP.md`:
- Mark "Mastodon OAuth linking broken" as fixed
- Mark "Mastodon OAuth callback follow population" as fixed
- Mark "Mastodon login_with_password hardcoded redirect_uri" as fixed
- Add "Lemmy credential linking" as done
- Add "Platform auto-detection via nodeinfo" as done
- Add "Mastodon followed hashtags import" as done

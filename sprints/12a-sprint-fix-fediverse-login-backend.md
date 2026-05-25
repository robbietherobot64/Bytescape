# Sprint 12a — Backend: Fix Fediverse Login (Mastodon OAuth, Lemmy Detection, PieFed Support)

**Target:** `bytescape-server/` (backend-executor sub-agent)

---

## Target Scope

Fix the broken Fediverse login approach from Sprint 11a. Mastodon password grant is dead (removed in 4.3+), platform detection silently falls back to Mastodon (breaking Lemmy), and PieFed is unsupported.

---

## Background Context

### What broke and why

**Mastodon/Pixelfed**: `login_with_password` (`oauth/mastodon.rs:292-365`) uses `grant_type: "password"` which was removed from Mastodon 4.3+. The error:
```
{"error":"unsupported_grant_type","error_description":"The authorization grant type is not supported by the authorization server."}
```
OAuth is the ONLY option for Mastodon/Pixelfed. The OAuth flow already exists (`register_app` → `authorize_url` → `exchange_code`) but the credential path is dead.

**Lemmy**: `detect_platform` (`oauth/nodeinfo.rs:19-21`) silently falls back to Mastodon when nodeinfo request fails:
```rust
if !status.is_success() {
    return Ok(FediversePlatform::Mastodon); // ← WRONG: Lemmy instances get routed to Mastodon login
}
```
The error "Mastodon login failed: App parse failed" means a Lemmy instance received a `POST /api/v1/apps` request (Mastodon endpoint) which returns HTML, not JSON.

**PieFed**: Not in the detection match list at all. Returns `Unknown` → "Unsupported Fediverse platform".

### Current code state
- `oauth/mastodon.rs:292-365` — `login_with_password` is dead code for modern instances
- `oauth/mastodon.rs:62-105` — `register_app` works but fails on restrictive instances
- `oauth/mastodon.rs:108-178` — `authorize_url` + `exchange_code` work fine (OAuth flow)
- `oauth/nodeinfo.rs:12-42` — `detect_platform` silently falls back to Mastodon on any error
- `oauth/lemmy.rs:6-19` — Lemmy JWT login works (tested independently)
- `api/accounts.rs:302-407` — `"fediverse"` arm routes through broken detection + dead credential path

---

## Required Changes

### 1. Fix `detect_platform` — no silent fallback, add PieFed, better error handling

**File:** `src/oauth/nodeinfo.rs`

Replace the entire `detect_platform` function:

```rust
pub async fn detect_platform(http: &reqwest::Client, instance: &str) -> Result<FediversePlatform, String> {
    let base = instance.trim_end_matches('/');
    let base = if !base.starts_with("http") { format!("https://{}", base) } else { base.to_string() };

    // Step 1: Get well-known nodeinfo link
    let wk_url = format!("{}/.well-known/nodeinfo", base);
    let resp = http.get(&wk_url).send().await
        .map_err(|e| format!("Could not reach {} for platform detection. Check the URL and try again.", instance))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("Instance {} does not expose platform info (nodeinfo). Please specify the platform type manually.", instance));
    }
    let wk: serde_json::Value = resp.json().await.map_err(|e| format!("Failed to parse nodeinfo response: {}", e))?;

    // Step 2: Find nodeinfo 2.0 link
    let links = wk["links"].as_array().ok_or("No links in nodeinfo well-known")?;
    let ni_2_0 = links.iter().find(|l| {
        l["rel"].as_str() == Some("http://nodeinfo.diaspora.software/ns/schema/2.0")
            || l["rel"].as_str() == Some("http://nodeinfo.diaspora.software/ns/schema/2.1")
    });
    let ni_href = ni_2_0.and_then(|l| l["href"].as_str()).ok_or("No nodeinfo link found")?;

    // Step 3: Fetch nodeinfo data
    let ni_url = if ni_href.starts_with("http") { ni_href.to_string() } else { format!("{}{}", base, ni_href) };
    let ni_resp = http.get(&ni_url).send().await.map_err(|e| format!("Failed to fetch nodeinfo data: {}", e))?;
    let ni: serde_json::Value = ni_resp.json().await.map_err(|e| format!("Failed to parse nodeinfo data: {}", e))?;

    let software = ni["software"]["name"].as_str().unwrap_or("").to_lowercase();
    match software.as_str() {
        "mastodon" => Ok(FediversePlatform::Mastodon),
        "pixelfed" => Ok(FediversePlatform::Pixelfed),
        "lemmy" => Ok(FediversePlatform::Lemmy),
        "peertube" => Ok(FediversePlatform::PeerTube),
        "piefed" | "piefederation" => Ok(FediversePlatform::PieFed),
        "friendica" => Ok(FediversePlatform::Mastodon), // Friendica has Mastodon-compatible API
        "akkoma" | "pleroma" => Ok(FediversePlatform::Mastodon), // Akkoma/Pleroma have Mastodon-compatible API
        _ => Ok(FediversePlatform::Unknown),
    }
}
```

**Key changes:**
- No silent fallback to Mastodon — return a clear error instead
- Support nodeinfo 2.1 in addition to 2.0
- Add PieFed, Friendica, Akkoma, Pleroma to detection list
- Better error messages that tell the user what went wrong

---

### 2. Add `start_oauth_flow` function for Mastodon/Pixelfed

**File:** `src/oauth/mastodon.rs`

Add a new function that starts the OAuth flow (register app + build authorize URL) and returns the URL + state token:

```rust
pub async fn start_oauth_flow(
    http: &reqwest::Client,
    instance: &str,
    user_id: uuid::Uuid,
    redirect_uri: &str,
) -> Result<(String, String), String> {
    let app = register_app(http, instance, redirect_uri, "read write follow").await?;
    let state = register_pending(user_id, instance, &app.client_id, &app.client_secret);
    let auth_url = authorize_url(instance, &app.client_id, redirect_uri, &state, "read write follow");
    Ok((auth_url, state))
}
```

This replaces the credential-based login for Mastodon/Pixelfed. The frontend will redirect the user to the returned URL.

---

### 3. Add new API endpoint for starting OAuth flow

**File:** `src/api/oauth.rs`

Add a new endpoint `POST /api/auth/fediverse/authorize` that:
1. Accepts `{ instance: String }`
2. Calls `detect_platform` to determine the platform
3. For Mastodon/Pixelfed: calls `start_oauth_flow` and returns `{ auth_url: String, platform: String }`
4. For Lemmy: returns `{ platform: "lemmy", requires_credentials: true }` (frontend shows credential form)
5. For unsupported: returns error

```rust
#[derive(Deserialize)]
struct FediverseAuthorizeReq {
    instance: String,
}

#[derive(Serialize)]
struct FediverseAuthorizeResponse {
    auth_url: Option<String>,
    platform: String,
    requires_credentials: bool,
}

async fn fediverse_authorize(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<FediverseAuthorizeReq>,
) -> Result<Json<FediverseAuthorizeResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let http = reqwest::Client::new();

    let platform = oauth::nodeinfo::detect_platform(&http, &req.instance).await
        .map_err(|e| AppError::BadRequest(e))?;

    match platform {
        oauth::nodeinfo::FediversePlatform::Mastodon |
        oauth::nodeinfo::FediversePlatform::Pixelfed => {
            let (auth_url, _state) = oauth::mastodon::start_oauth_flow(
                &http, &req.instance, user_id, &state.config.mastodon_redirect_uri,
            ).await.map_err(|e| AppError::Internal(format!("OAuth setup failed: {}", e)))?;
            Ok(Json(FediverseAuthorizeResponse {
                auth_url: Some(auth_url),
                platform: "mastodon".into(),
                requires_credentials: false,
            }))
        }
        oauth::nodeinfo::FediversePlatform::Lemmy => {
            Ok(Json(FediverseAuthorizeResponse {
                auth_url: None,
                platform: "lemmy".into(),
                requires_credentials: true,
            }))
        }
        oauth::nodeinfo::FediversePlatform::PieFed => {
            // PieFed has Mastodon-compatible API, try OAuth
            let (auth_url, _state) = oauth::mastodon::start_oauth_flow(
                &http, &req.instance, user_id, &state.config.mastodon_redirect_uri,
            ).await.map_err(|e| AppError::Internal(format!("OAuth setup failed: {}", e)))?;
            Ok(Json(FediverseAuthorizeResponse {
                auth_url: Some(auth_url),
                platform: "piefed".into(),
                requires_credentials: false,
            }))
        }
        _ => Err(AppError::BadRequest(format!("Unsupported platform. Please try a different instance."))),
    }
}
```

**Register the route** in `src/api/oauth.rs` `pub fn routes()`:
```rust
.route("/api/auth/fediverse/authorize", post(fediverse_authorize))
```

---

### 4. Update `link_account_credentials` `"fediverse"` arm

**File:** `src/api/accounts.rs:302-407`

The `"fediverse"` arm currently tries credential-based login for all platforms. Change it to:
- **Mastodon/Pixelfed/PieFed**: Return an error telling the user to use OAuth instead (the frontend will handle this via the new `/api/auth/fediverse/authorize` endpoint)
- **Lemmy**: Keep the existing JWT credential login (it works)

```rust
"fediverse" | "auto" => {
    let instance = req
        .instance
        .as_deref()
        .ok_or_else(|| AppError::BadRequest("Instance URL required".into()))?;

    let platform = oauth::nodeinfo::detect_platform(&http, instance).await
        .map_err(|e| AppError::BadRequest(e))?;

    match platform {
        oauth::nodeinfo::FediversePlatform::Mastodon |
        oauth::nodeinfo::FediversePlatform::Pixelfed |
        oauth::nodeinfo::FediversePlatform::PieFed => {
            // Password grant is dead on Mastodon 4.3+. Use OAuth instead.
            Err(AppError::BadRequest(
                "This instance requires OAuth authorization. Please use the 'Authorize' button instead of credential login.".into()
            ))
        }
        oauth::nodeinfo::FediversePlatform::Lemmy => {
            // Keep existing Lemmy JWT login — it works
            let (jwt, username, user_id_num) = oauth::lemmy::login(
                &http, instance, &req.identifier, &req.password,
            )
            .await
            .map_err(|e| AppError::Internal(format!("Lemmy login failed: {}", e)))?;
            // ... existing Lemmy account creation + community import ...
        }
        _ => {
            Err(AppError::BadRequest("Unsupported Fediverse platform. Try a different instance.".into()))
        }
    }
}
```

---

### 5. Export new modules

**File:** `src/oauth/mod.rs`

Ensure all modules are exported:
```rust
pub mod bluesky;
pub mod mastodon;
pub mod nodeinfo;
pub mod lemmy;
```

---

## Files to Modify

| File | Changes |
|------|---------|
| `src/oauth/nodeinfo.rs` | Remove silent Mastodon fallback, add PieFed/Friendica/Akkoma/Pleroma detection, support nodeinfo 2.1, better error messages |
| `src/oauth/mastodon.rs` | Add `start_oauth_flow` function |
| `src/api/oauth.rs` | Add `POST /api/auth/fediverse/authorize` endpoint |
| `src/api/accounts.rs` | Update `"fediverse"` arm to reject Mastodon/Pixelfed credentials (redirect to OAuth), keep Lemmy JWT login |
| `src/oauth/mod.rs` | Verify all modules exported |

---

## Verification

```bash
cd bytescape-server
cargo check  # must pass cleanly
cargo test    # run existing tests
```

### Manual test sequence
1. **Mastodon OAuth flow**: `POST /api/auth/fediverse/authorize` with `{ instance: "mastodon.social" }` → verify returns `auth_url` with OAuth URL
2. **Lemmy credential flow**: `POST /api/accounts/link` with `{ provider: "fediverse", identifier: "email", password: "xxx", instance: "lemmy.world" }` → verify detection works, account created, communities imported
3. **PieFed detection**: Test with a PieFed instance → verify detected as PieFed, returns OAuth URL
4. **Unknown instance**: Test with an instance that has no nodeinfo → verify clear error message (not silent fallback)
5. **Mastodon credential rejection**: `POST /api/accounts/link` with `{ provider: "fediverse", identifier: "email", password: "xxx", instance: "mastodon.social" }` → verify returns error telling user to use OAuth

---

## Boundaries

- Do NOT modify the Bluesky import logic
- Do NOT touch the frontend code (Phase B handles that)
- Do NOT modify the ActivityPub federation module (`activitypub/`)
- Do NOT remove the existing Mastodon OAuth callback — it still works
- Keep the explicit `"mastodon"` provider arm working (for backward compatibility)
- The `login_with_password` function can remain in `mastodon.rs` but won't be called from the `"fediverse"` arm

---

## Post-Sprint Handoff

Update `ROADMAP.md`:
- Mark "Mastodon password grant deprecated" as fixed (switched to OAuth)
- Mark "Lemmy platform detection broken" as fixed (no silent fallback)
- Mark "PieFed unsupported" as fixed
- Add "Fediverse OAuth start endpoint" as done

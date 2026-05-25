# Sprint 13a — Backend: Fix Mastodon OAuth, Lemmy Subscriptions, PieFed Support

**Target:** `bytescape-server/` (backend-executor sub-agent)

---

## Target Scope

Fix three concrete failures from Sprint 12 user testing:
1. Mastodon/Pixelfed OAuth silent failure (app registration fails, no error shown)
2. Lemmy login works but subscriptions don't appear
3. PieFed returns 404 on app registration

---

## Background Context

### Failure 1: Mastodon/Pixelfed silent failure
**Symptom**: User enters instance URL, clicks "Continue", gets redirected back to feed with interest picker — no OAuth login screen, no error message.

**Root cause**: `start_oauth_flow` (`mastodon.rs:128-138`) calls `register_app` which does `POST /api/v1/apps`. On many instances this fails (403/404). The error is returned as `AppError::Internal` from `fediverse_authorize` (`oauth.rs:447-449`). The frontend catches it and calls `setFormError(e.message)`, but the error message contains the full server error text which may be HTML or may not display properly.

Additionally, even if `register_app` succeeds and the OAuth flow starts, the callback (`mastodon_callback` at `oauth.rs:284-372`) redirects to `{frontend_url}/?provider=mastodon&success=true` which lands on the root URL (FeedLayout), not the AccountsScreen. The AccountsScreen's success-detection useEffect only fires when the AccountsScreen is mounted.

**Fix needed**:
1. Better error handling in `fediverse_authorize` — detect app registration failure and return a clear `BadRequest` error with actionable message
2. Add server-side logging to trace the OAuth flow

### Failure 2: Lemmy login works but no subscriptions
**Symptom**: Lemmy credential login succeeds (account appears in linked accounts list), but no community subscriptions show up in sidebar or feed.

**Root cause**: The `get_communities` function (`lemmy.rs:21-38`) calls `GET /api/v3/community/list?type_=Subscribed&limit=500`. Possible issues:
- The Lemmy API might return communities in a different response format
- The user might have zero subscribed communities
- The JWT auth header format might be wrong (Lemmy might use `?auth=JWT` query param instead of `Authorization: Bearer`)
- The `SubscriptionRow::create` might be failing silently (the `let _ =` swallows errors)

**Fix needed**:
1. Add tracing/logging to `get_communities` to see the actual API response
2. Check Lemmy API docs for correct auth method — Lemmy typically uses `?auth=JWT` query param, not `Authorization: Bearer` header
3. Log subscription creation failures instead of swallowing them

### Failure 3: PieFed 404 on app registration
**Symptom**: "OAuth setup failed: App registration failed (404): Ooops, something is broken!"

**Root cause**: PieFed doesn't support `POST /api/v1/apps` for dynamic app registration. Unlike Mastodon, PieFed requires pre-registered client credentials.

**Fix needed**:
- Remove PieFed from the OAuth flow in `fediverse_authorize`
- Return a clear error: "PieFed requires pre-registered OAuth credentials. Please use a Mastodon or Lemmy instance instead."
- OR: Support PieFed via credential-based login if it supports password grant (unlikely)

---

## Required Changes

### 1. Fix `fediverse_authorize` error handling for Mastodon/Pixelfed

**File:** `src/api/oauth.rs:433-475`

Wrap the `start_oauth_flow` call with better error detection:

```rust
oauth::nodeinfo::FediversePlatform::Mastodon |
oauth::nodeinfo::FediversePlatform::Pixelfed => {
    match oauth::mastodon::start_oauth_flow(
        &http, &req.instance, user_id, &state.config.mastodon_redirect_uri,
    ).await {
        Ok((auth_url, _state)) => {
            Ok(Json(FediverseAuthorizeResponse {
                auth_url: Some(auth_url),
                platform: "mastodon".into(),
                requires_credentials: false,
            }))
        }
        Err(e) => {
            // Check if it's an app registration failure
            if e.contains("App registration failed") || e.contains("403") || e.contains("404") {
                Err(AppError::BadRequest(format!(
                    "This instance ({}) does not allow third-party app registration. \
                     Try a different instance, or use Mastodon's built-in OAuth if available.",
                    req.instance
                )))
            } else {
                Err(AppError::BadRequest(format!("OAuth setup failed: {}", e)))
            }
        }
    }
}
```

### 2. Fix Lemmy authentication — use query param instead of header

**File:** `src/oauth/lemmy.rs`

Lemmy uses `?auth=JWT` query parameter for authentication, NOT `Authorization: Bearer` header. Update both `get_communities` and any other API calls:

```rust
pub async fn get_communities(http: &reqwest::Client, instance: &str, jwt: &str, limit: u32) -> Result<Vec<(i64, String, String)>, String> {
    let base = normalize_instance(instance);
    let url = format!("{}/api/v3/community/list?type_=Subscribed&limit={}&auth={}", base, limit, jwt);
    let resp = http.get(&url).send().await.map_err(|e| format!("Lemmy communities: {}", e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("Read: {}", e))?;
    
    tracing::info!("Lemmy communities response (first 500 chars): {}", &text[..text.len().min(500)]);
    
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
    tracing::info!("Lemmy: fetched {} communities", communities.len());
    Ok(communities)
}
```

### 3. Fix Lemmy subscription creation — log failures

**File:** `src/api/accounts.rs:384-391`

Change the `let _ =` to log failures:

```rust
if let Ok(communities) = oauth::lemmy::get_communities(&http, instance, &jwt, 500).await {
    tracing::info!("Lemmy: importing {} communities as subscriptions", communities.len());
    for (_cid, name, title) in &communities {
        match crate::db::subscriptions::SubscriptionRow::create(
            &state.db, user_id,
            "lemmy_community", name, title, "📡", "feeds",
        ).await {
            Ok(_) => {},
            Err(e) => tracing::warn!("Failed to create Lemmy community subscription for {}: {}", name, e),
        }
    }
}
```

### 4. Remove PieFed from OAuth flow

**File:** `src/api/oauth.rs:463-472`

Replace the PieFed arm with a clear error:

```rust
oauth::nodeinfo::FediversePlatform::PieFed => {
    Err(AppError::BadRequest(format!(
        "PieFed does not support third-party app registration. \
         Please use a Mastodon or Lemmy instance instead."
    )))
}
```

### 5. Add tracing to `start_oauth_flow`

**File:** `src/oauth/mastodon.rs:128-138`

Add logging:

```rust
pub async fn start_oauth_flow(
    http: &reqwest::Client,
    instance: &str,
    user_id: uuid::Uuid,
    redirect_uri: &str,
) -> Result<(String, String), String> {
    tracing::info!("Starting OAuth flow for instance: {}", instance);
    let app = register_app(http, instance, redirect_uri, "read write follow").await?;
    tracing::info!("App registered successfully for instance: {}", instance);
    let state = register_pending(user_id, instance, &app.client_id, &app.client_secret);
    let auth_url = authorize_url(instance, &app.client_id, redirect_uri, &state, "read write follow");
    tracing::info!("OAuth auth_url generated for instance: {}", instance);
    Ok((auth_url, state))
}
```

---

## Files to Modify

| File | Changes |
|------|---------|
| `src/api/oauth.rs` | Better error handling for Mastodon/Pixelfed app registration failure, remove PieFed OAuth |
| `src/oauth/lemmy.rs` | Fix auth to use `?auth=JWT` query param instead of `Authorization: Bearer` header, add tracing |
| `src/api/accounts.rs` | Log Lemmy subscription creation failures |
| `src/oauth/mastodon.rs` | Add tracing to `start_oauth_flow` |

---

## Verification

```bash
cd bytescape-server
cargo check
cargo test
```

### Manual test sequence
1. **Mastodon on restrictive instance**: Try an instance that blocks app registration → verify clear error message (not silent failure)
2. **Mastodon on permissive instance**: Try an instance that allows app registration → verify OAuth flow starts, user can authorize, account is linked
3. **Lemmy**: Login with Lemmy credentials → verify communities appear in sidebar Feeds section
4. **PieFed**: Try a PieFed instance → verify clear error message about unsupported platform

---

## Boundaries

- Do NOT modify the Bluesky import logic
- Do NOT touch the frontend code (Phase B handles that)
- Do NOT modify the ActivityPub federation module
- Keep the existing Mastodon OAuth callback working

---

## Post-Sprint Handoff

Update `ROADMAP.md`:
- Mark "Mastodon OAuth error handling" as fixed
- Mark "Lemmy community subscriptions" as fixed
- Mark "PieFed unsupported" as handled (clear error message)

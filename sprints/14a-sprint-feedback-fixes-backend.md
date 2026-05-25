# Sprint 14a — Backend: Bug Fixes from User Feedback

**Target:** `bytescape-server/` (backend-executor)

---

## Target Scope

Fix backend bugs surfaced in user feedback: Lemmy username still `@unknown`, Lemmy profile stats all zero, Mastodon/Bluesky OAuth broken during signup (no JWT), Pixelfed token exchange fails.

---

## Required Changes

### 1. Fix Lemmy username — `fetch_site_profile` still returns `unknown`

**File:** `src/oauth/lemmy.rs`

The `fetch_site_profile` function calls `GET /api/v3/site?auth=JWT` but gets `name=unknown, id=0`. The JSON path `json["my_user"]["local_user_view"]["person"]["name"]` doesn't match this instance. Instead of guessing, extract the user ID from the JWT `sub` claim and use `GET /api/v3/user?person_id={id}&auth={jwt}` which directly returns the user profile.

```rust
async fn fetch_site_profile(http: &reqwest::Client, base: &str, jwt: &str) -> Result<(String, i64, u64), String> {
    // Extract user ID from JWT sub claim
    let user_id: i64 = decode_jwt_sub(jwt).unwrap_or(0);
    
    // Try GET /api/v3/user first (most reliable)
    let url = format!("{}/api/v3/user?person_id={}&auth={}", base, user_id, jwt);
    let resp = http.get(&url).send().await.map_err(|e| format!("user request: {}", e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("read: {}", e))?;
    eprintln!("[lemmy:userdump] {}", &text[..text.len().min(1000)]);
    
    if status.is_success() {
        let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("JSON: {}", e))?;
        let person = &json["local_user_view"]["person"];
        let name = person["name"].as_str().unwrap_or("unknown").to_string();
        let id = person["id"].as_i64().unwrap_or(user_id);
        let posts = json["local_user_view"]["counts"]["post_count"].as_u64().unwrap_or(0);
        if name != "unknown" {
            return Ok((name, id, posts));
        }
    }
    
    // Fallback: GET /api/v3/site
    let url2 = format!("{}/api/v3/site?auth={}", base, jwt);
    let resp2 = http.get(&url2).send().await.map_err(|e| format!("site: {}", e))?;
    let text2 = resp2.text().await.map_err(|e| format!("read: {}", e))?;
    eprintln!("[lemmy:sitedump] {}", &text2[..text2.len().min(1000)]);
    let json2: serde_json::Value = serde_json::from_str(&text2).map_err(|e| format!("JSON: {}", e))?;
    let person2 = &json2["my_user"]["local_user_view"]["person"];
    let name2 = person2["name"].as_str().unwrap_or("unknown").to_string();
    let id2 = person2["id"].as_i64().unwrap_or(user_id);
    let posts2 = json2["my_user"]["local_user_view"]["counts"]["post_count"].as_u64().unwrap_or(0);
    
    Ok((name2, id2, posts2))
}

fn decode_jwt_sub(jwt: &str) -> Option<i64> {
    let payload = jwt.split('.').nth(1)?;
    let decoded = base64_url_decode(payload)?;
    let json: serde_json::Value = serde_json::from_str(&decoded).ok()?;
    json["sub"].as_str()?.parse().ok()
}
```

This also needs a `base64_url_decode` helper. Add it to lemmy.rs.

### 2. Fix Lemmy profile stats — zeros across the board

**File:** `src/api/accounts.rs` (Lemmy linked account creation)

The `posts_count` from the login function shows 0 because communities are inactive. As a fallback, count the number of imported community subscriptions instead, or fetch the user's post count from the `counts.post_count` + `counts.comment_count` total.

Actually, the best approach: after importing communities, also fetch the user's total post+comment count from the site endpoint (which was already loaded during login). The post_count from the site endpoint IS the user's total posts. If it's zero, then the user genuinely has zero posts.

Add a note in the account card that stats are "from Lemmy profile" to set expectations, or track "communities" count as a substitute stat.

### 3. Fix Mastodon/Bluesky OAuth during signup — no JWT

**File:** `src/api/oauth.rs`

The `fediverse_authorize`, `mastodon_authorize`, and `bluesky_authorize` endpoints all call `extract_user_id` which requires a Bearer token. During signup flow, the user has no JWT yet, so these fail with "Missing or invalid Authorization header".

Fix: Allow these endpoints to work without auth by making `extract_user_id` optional. When no user is authenticated, create a temporary anonymous session or require the frontend to pass a pending user identifier.

Simplest fix: Add an optional auth path. If Authorization header is present, extract user_id. If not, generate a temporary ID.

```rust
fn extract_user_id_optional(headers: &axum::http::HeaderMap, secret: &str) -> Option<Uuid> {
    let auth = headers.get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))?;
    let claims = auth::validate_token(auth, secret).ok()?;
    Uuid::parse_str(&claims.sub).ok()
}
```

For `fediverse_authorize`: if no user_id, still detect the platform and return the OAuth URL. Store the pending auth with a session token that the frontend can use later to claim the linked account after signup completes.

### 4. Fix Pixelfed token exchange — `invalid type: string`

**File:** `src/oauth/mastodon.rs::exchange_code`

The `MastodonTokenResponse` struct expects fields:
```rust
pub struct MastodonTokenResponse {
    pub access_token: String,
    pub token_type: String,
    pub scope: String,
    pub created_at: i64,
}
```

Pixelfed might return `created_at` as a string instead of an integer, or might return different field names. Make the deserialization more lenient:

```rust
pub struct MastodonTokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub token_type: String,
    #[serde(default)]
    pub scope: String,
    #[serde(default, deserialize_with = "flexible_i64")]
    pub created_at: i64,
}
```

And add a helper:
```rust
fn flexible_i64<'de, D>(d: D) -> Result<i64, D::Error> where D: serde::Deserializer<'de> {
    let v: serde_json::Value = serde::Deserialize::deserialize(d)?;
    match v {
        serde_json::Value::Number(n) => n.as_i64().ok_or_else(|| serde::de::Error::custom("not i64")),
        serde_json::Value::String(s) => s.parse().map_err(serde::de::Error::custom),
        _ => Ok(0),
    }
}
```

---

## Files to Modify

| File | Changes |
|------|---------|
| `src/oauth/lemmy.rs` | Rewrite `fetch_site_profile` to try `/api/v3/user` first, add JWT sub decoding |
| `src/api/accounts.rs` | Add note about Lemmy stats source |
| `src/api/oauth.rs` | Make authorize endpoints work without auth (signup flow) |
| `src/oauth/mastodon.rs` | Make `MastodonTokenResponse.created_at` accept string or int |

---

## Verification

```bash
cd bytescape-server
cargo check
cargo test
```

### Manual tests
1. **Lemmy username**: Re-link Lemmy on lemmy.zip → username should show actual name, not `@unknown`
2. **Signup OAuth**: Start signup → select Mastodon → enter instance → should get OAuth redirect, not "Missing Authorization header"
3. **Pixelfed**: Link Pixelfed → token exchange should succeed, not "invalid type: string"

---

## Boundaries

- Do NOT modify frontend code
- Do NOT change existing working Bluesky/Mastodon linking from Accounts screen
- Lemmy profile stats: if user has zero posts, accept that as correct data

# Sprint 21a — Bluesky Like/Unlike (Backend)

## Target Scope
`bytescape-server` — Rust backend changes for Bluesky reaction handling

## Background

Bluesky emoji reactions in Bytescape currently have two critical bugs:

1. **Like fails silently**: `like_post()` extracts "CID" from the AT URI by splitting on `/` and taking the last segment. That yields the **TID** (timestamp ID), not the content CID. Bluesky's `com.atproto.repo.createRecord` requires the real CID in `subject.cid`.

2. **Unlike is a no-op**: `perform_platform_unreact()` logs "Bluesky unlike not implemented yet" and does nothing. We need to store the created like record's key and call `deleteRecord` on toggle-off.

3. **Profile handle formatting**: `format_handle()` defaults unknown handles to `@handle@mastodon.social` even for Bluesky. It should use `@handle.bsky.social` when `source == "bluesky"`.

### Relevant Files

| File | Lines | Purpose |
|------|-------|---------|
| `bytescape-server/src/api/feed.rs` | 26–232 | `FeedPost` struct, `format_handle`, `normalize_bluesky_post`, `post_reaction`, `perform_platform_react`, `perform_platform_unreact` |
| `bytescape-server/src/oauth/bluesky.rs` | 586–614 | `like_post()` standalone function |
| `bytescape-server/src/db/reactions.rs` | all | Reaction DB ops |
| `bytescape-server/src/db/mod.rs` | 31–34 | Migration includes |
| `bytescape-server/migrations/007_reactions.sql` | all | `reactions` table schema |

## Required Changes

### 1. Add `cid` to `FeedPost` (backend)

In `bytescape-server/src/api/feed.rs` line ~26:

**`FeedPost` struct** — add field:
```rust
pub struct FeedPost {
    pub id: String,
    pub source: String,
    pub author: AuthorInfo,
    pub content: String,
    pub content_type: String,
    pub media: Vec<MediaAttachment>,
    pub embeds: Vec<EmbedInfo>,
    pub likes_count: u32,
    pub shares_count: u32,
    pub replies_count: u32,
    pub created_at: String,
    pub url: Option<String>,
    pub thread_id: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub location: Option<String>,
    pub reaction_counts: Option<std::collections::HashMap<String, i32>>,
    pub user_reaction: Option<String>,
    pub cid: Option<String>,        // NEW: Bluesky content CID for like/unlike
    pub author_url: Option<String>,   // NEW: direct link to author's profile on their platform
}
```

Also add `cid` to **all** existing `FeedPost { ... }` constructors in `feed.rs`. Use `None` for non-Bluesky sources.

### 2. Capture real CID in `normalize_bluesky_post`

Change line ~229 in `normalize_bluesky_post`:

```rust
let author_url = format!("https://bsky.app/profile/{}", raw_handle);

Some(FeedPost {
    id: uri.unwrap_or(cid).to_string(),
    source: "bluesky".to_string(),
    // ... other fields ...
    cid: Some(cid.to_string()),    // WAS: omitted
    author_url: Some(author_url),  // NEW
})
```

Also add `author_url` to `normalize_mastodon_post`:
```rust
let author_url = account["url"].as_str().map(|s| s.to_string());
```
And include `author_url` in the `FeedPost { ... }` constructor for Mastodon.

### 3. Fix `format_handle` for Bluesky

Change `format_handle` to accept `source` param:

```rust
fn format_handle(raw_handle: &str, source: &str) -> String {
    if raw_handle.starts_with('@') {
        raw_handle.to_string()
    } else if raw_handle.contains('@') {
        format!("@{}", raw_handle)
    } else {
        match source {
            "bluesky" => format!("@{}@bsky.social", raw_handle),   // WAS: @{}@mastodon.social
            _ => format!("@{}@mastodon.social", raw_handle),
        }
    }
}
```

Update **all call sites** in `feed.rs` (lines 134, 246, and any others) to pass `source`.

### 4. Accept `cid` in `post_reaction` body + pass to reactor

In the `post_reaction` handler:
- Deserialize `cid` from `body`
- Pass `cid` into `perform_platform_react` and `perform_platform_unreact`

### 5. Fix `like_post` to accept real CID and return rkey

In `bytescape-server/src/oauth/bluesky.rs`:

```rust
pub async fn like_post(
    http: &reqwest::Client,
    pds_url: &str,
    access_token: &str,
    did: &str,
    post_uri: &str,
    post_cid: &str,        // NEW: actual CID, not derived from URI
) -> Result<String, String> {   // NEW: returns like record rkey
    let url = format!("{}/xrpc/com.atproto.repo.createRecord", pds_url);
    let body = serde_json::json!({
        "repo": did,
        "collection": "app.bsky.feed.like",
        "record": {
            "subject": {
                "uri": post_uri,
                "cid": post_cid,    // WAS: last segment of URI (wrong)
            },
            "createdAt": chrono::Utc::now().to_rfc3339(),
        }
    });
    let resp = http.post(&url)
        .header("Authorization", format!("Bearer {}", access_token))
        .json(&body)
        .send().await
        .map_err(|e| format!("Bluesky like failed: {}", e))?;

    if !resp.status().is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("Like failed ({}): {}", resp.status().as_u16(), &text[..text.len().min(200)]));
    }

    let json: serde_json::Value = resp.json().await
        .map_err(|e| format!("Like response parse failed: {}", e))?;

    let rkey = json["uri"].as_str()
        .and_then(|uri| uri.rsplit('/').next())
        .unwrap_or("")
        .to_string();

    Ok(rkey)
}
```

### 6. Implement `delete_like` in Bluesky module

Add to `bytescape-server/src/oauth/bluesky.rs`:

```rust
pub async fn delete_like(
    http: &reqwest::Client,
    pds_url: &str,
    access_token: &str,
    did: &str,
    rkey: &str,
) -> Result<(), String> {
    let url = format!("{}/xrpc/com.atproto.repo.deleteRecord", pds_url);
    let body = serde_json::json!({
        "repo": did,
        "collection": "app.bsky.feed.like",
        "rkey": rkey,
    });
    let resp = http.post(&url)
        .header("Authorization", format!("Bearer {}", access_token))
        .json(&body)
        .send().await
        .map_err(|e| format!("Bluesky unlike failed: {}", e))?;

    if !resp.status().is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("Unlike failed ({}): {}", resp.status().as_u16(), &text[..text.len().min(200)]));
    }
    Ok(())
}
```

### 7. Store like rkey in reactions table + migrate schema

**Migration** — `migrations/011_reactions_metadata.sql`:
```sql
ALTER TABLE reactions ADD COLUMN IF NOT EXISTS metadata JSONB DEFAULT '{}';
```

**DB ops** — in `bytescape-server/src/db/reactions.rs`:
- Update `upsert` / `update` to accept optional `metadata: serde_json::Value`
- Add `find_by_user_post_platform` returning the full row including metadata
- Add `delete` that takes user_id + post_id + platform

### 8. Wire up `perform_platform_react` and `perform_platform_unreact`

In `feed.rs`:

**`perform_platform_react`** for Bluesky:
```rust
"bluesky" | "bsky" => {
    if let Some(acct) = accounts.iter().find(|a| a.provider == "bluesky") {
        let pds = acct.metadata["instance"].as_str().unwrap_or("https://bsky.social");
        let did = acct.metadata["did"].as_str().unwrap_or(&acct.external_id);
        let http = reqwest::Client::new();
        if !is_negative {
            match oauth::bluesky::like_post(&http, pds, &acct.access_token, did, post_id, cid.unwrap_or("")).await {
                Ok(rkey) => {
                    tracing::info!("Bluesky like OK: {}", post_id);
                    // Store rkey in reactions metadata for future unlike
                    let _ = crate::db::reactions::update_metadata(
                        &state.db, user_id, post_id, "bluesky",
                        serde_json::json!({"bluesky_like_rkey": rkey})
                    ).await;
                }
                Err(e) => tracing::warn!("Bluesky like FAILED: {} — {}", post_id, e),
            }
        }
    }
}
```

**`perform_platform_unreact`** for Bluesky:
```rust
"bluesky" | "bsky" => {
    if let Some(acct) = accounts.iter().find(|a| a.provider == "bluesky") {
        let pds = acct.metadata["instance"].as_str().unwrap_or("https://bsky.social");
        let did = acct.metadata["did"].as_str().unwrap_or(&acct.external_id);
        // Look up stored rkey
        if let Ok(reaction) = crate::db::reactions::find_by_user_post_platform(user_id, post_id, "bluesky").await {
            if let Some(rkey) = reaction.metadata["bluesky_like_rkey"].as_str() {
                let http = reqwest::Client::new();
                if let Err(e) = oauth::bluesky::delete_like(&http, pds, &acct.access_token, did, rkey).await {
                    tracing::warn!("Bluesky unlike FAILED: {} — {}", post_id, e);
                } else {
                    tracing::info!("Bluesky unlike OK: {}", post_id);
                }
            }
        }
    }
}
```

Note: `perform_platform_react` and `perform_platform_unreact` currently take `accounts` and `post_id` but don't have access to the DB pool. We need to either:
- Add `db: &DbPool` parameter to both functions
- Or do the DB operations from the caller (`post_reaction` handler)

**Preferred approach**: add `state: &AppState` or `db: &DbPool` parameter to both functions. This is the cleanest.

## Files to Modify

| File | Change |
|------|--------|
| `bytescape-server/src/api/feed.rs` | Add `cid` + `author_url` to `FeedPost`, fix `format_handle`, pass `cid` in reaction flow, wire up Bluesky unlike + metadata storage |
| `bytescape-server/src/oauth/bluesky.rs` | Fix `like_post` signature + return rkey; add `delete_like` |
| `bytescape-server/src/db/reactions.rs` | Add metadata support, `find_by_user_post_platform`, update ops |
| `bytescape-server/src/db/mod.rs` | Include migration 011 |
| `bytescape-server/migrations/011_reactions_metadata.sql` | Add `metadata JSONB` column to `reactions` |

## Verification

1. `cargo check` ✅
2. `cargo build` ✅
3. Start server with `RUST_LOG=info`
4. Click ❤️ on a Bluesky post → server log shows `Bluesky like OK: at://...`
5. Click ❤️ again → log shows `Bluesky unlike OK: at://...`
6. Verify the like appears on the actual Bluesky post in bsky.app

## Boundaries (what NOT to do)

- **Do NOT** implement DPoP auth for OAuth-linked Bluesky accounts. App-password Bearer auth only for this sprint.
- **Do NOT** add new frontend UI elements. Frontend sprint 21b handles the profile link.
- **Do NOT** change Mastodon/Lemmy reaction logic. This sprint is Bluesky-only.
- **Do NOT** create a separate Bluesky-specific reaction table. Use the generic `metadata` JSONB column.

## Post-Sprint Handoff

Update `ROADMAP.md` Completed section:
```markdown
| Bluesky like/unlike | Fixed CID usage, implemented deleteRecord for toggle-off, stored rkey in metadata |
| Bluesky handle formatting | `format_handle` now defaults `.bsky.social` for Bluesky |
```

Then present user-feedback questions and wait for answers before next sprint.

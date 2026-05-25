# Sprint 22a — Post Composer (Backend)

## Target Scope
`bytescape-server` — Core posting infrastructure + cross-platform publishing

## Background

Bytescape currently has a **read-only** feed — no way for users to create posts. The user wants a composer that can:
1. Publish to Bytescape's own feed
2. Cross-post simultaneously to linked Bluesky, Mastodon, and Lemmy accounts
3. Support text, media (images/video), mentions, hashtags, and link cards
4. Set visibility (public / followers / friends)
5. Select which platforms to post to (default: all)

**Existing Infrastructure We Can Reuse:**
- `db/posts.rs` — `PostRow` struct with `content` (JSONB), `visibility`, `reply_parent_id`, etc.
- `handle_image_upload` in `profile.rs` — multipart upload to S3 or local storage (max 5MB, images only currently)
- `oauth::bluesky::like_post` — shows how to call `com.atproto.repo.createRecord`
- `oauth::mastodon::MastodonApiClient` — has `api_call`, `favourite`, `unfavourite`

## Required Changes

### 1. New `POST /api/posts/create` endpoint

In `bytescape-server/src/api/feed.rs` (or new `posts.rs`):

```rust
#[derive(Deserialize)]
struct CreatePostRequest {
    content: String,              // plain text with optional markdown
    visibility: String,          // "public", "followers", "friends"
    media_ids: Vec<String>,      // UUIDs of uploaded media blobs
    platforms: Vec<String>,      // ["bluesky", "mastodon", "lemmy"] — empty = none
    link_url: Option<String>,    // extracted from text
    reply_to: Option<String>,    // post_id to reply to (out of scope for this sprint)
}
```

**Validation:**
- Content max 300 chars (Bluesky limit) or 500 chars (Mastodon limit)? Use platform MIN.
- Media max 4 images for Bluesky, configurable for Mastodon
- At least one target platform selected

### 2. Media upload endpoint (`POST /api/media/upload`)

Reuse `handle_image_upload` pattern from `profile.rs` but:
- Accept both images AND videos
- Increase max size (10MB for images, 100MB for videos)
- Return media URL + mime_type + dimensions
- Store media metadata in a new `media` row linked to user_id

### 3. Store post in Bytescape DB

Use existing `PostRow::create()`:
```rust
let content_json = serde_json::json!({
    "text": req.content,
    "mentions": [],      // extracted @handles
    "hashtags": [],       // extracted #tags
    "links": []           // extracted URLs
});

PostRow::create(
    &state.db, user_id, "bytescape", None, None,
    &content_json, "short", None, None,
    chrono::Utc::now(), false, None
).await?;
```

Update `PostRow::create` to accept `visibility` parameter (currently missing from the method signature but the field exists in the struct).

### 4. Cross-post to Bluesky

New function in `oauth/bluesky.rs`:

```rust
pub async fn create_post(
    http: &reqwest::Client,
    pds_url: &str,
    access_token: &str,
    did: &str,
    text: &str,
    media_urls: &[String],
    link_url: Option<&str>,
) -> Result<String, String> {
    let url = format!("{}/xrpc/com.atproto.repo.createRecord", pds_url);
    
    // Build facets for mentions and hashtags
    let facets = build_bluesky_facets(text);
    
    // Build embed for link card or images
    let embed = if !media_urls.is_empty() {
        // Upload images to Bluesky first, get blob refs
        build_image_embed(http, pds_url, access_token, media_urls).await?
    } else if let Some(link) = link_url {
        build_link_embed(http, link).await?
    } else {
        serde_json::Value::Null
    };
    
    let body = serde_json::json!({
        "repo": did,
        "collection": "app.bsky.feed.post",
        "record": {
            "$type": "app.bsky.feed.post",
            "text": text,
            "facets": facets,
            "embed": embed,
            "createdAt": chrono::Utc::now().to_rfc3339(),
        }
    });
    
    let resp = http.post(&url)
        .header("Authorization", format!("Bearer {}", access_token))
        .json(&body)
        .send().await
        .map_err(|e| format!("Bluesky post failed: {}", e))?;
    
    if !resp.status().is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("Post failed ({}): {}", resp.status().as_u16(), &text[..text.len().min(200)]));
    }
    
    let json: Value = resp.json().await
        .map_err(|e| format!("Post response parse failed: {}", e))?;
    
    // Return the AT URI of the created post
    Ok(json["uri"].as_str().unwrap_or("").to_string())
}
```

### 5. Cross-post to Mastodon

New function in `oauth/mastodon.rs`:

```rust
pub async fn post_status(
    &self,
    text: &str,
    media_ids: Vec<String>,  // Mastodon media IDs from upload
    visibility: &str,        // "public", "unlisted", "private", "direct"
) -> Result<String, String> {
    let url = format!("{}/api/v1/statuses", self.instance);
    
    let body = serde_json::json!({
        "status": text,
        "media_ids": media_ids,
        "visibility": visibility,
    });
    
    let resp = self.http.post(&url)
        .header("Authorization", format!("Bearer {}", self.access_token))
        .json(&body)
        .send().await
        .map_err(|e| format!("Mastodon post failed: {}", e))?;
    
    if !resp.status().is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("Post failed ({}): {}", resp.status().as_u16(), &text[..text.len().min(200)]));
    }
    
    let json: Value = resp.json().await
        .map_err(|e| format!("Post response parse failed: {}", e))?;
    
    // Return the status URL
    Ok(json["url"].as_str().unwrap_or("").to_string())
}
```

**Mastodon media upload** (new function):
```rust
pub async fn upload_media(
    &self,
    file_bytes: Vec<u8>,
    description: Option<&str>,
) -> Result<String, String> {
    // POST /api/v1/media → returns media_id
}
```

### 6. Link card extraction

Simple URL detection + metadata fetch:

```rust
pub async fn extract_link_card(url: &str) -> Result<LinkCard, String> {
    let resp = reqwest::get(url).await
        .map_err(|e| format!("Fetch failed: {}", e))?;
    
    let html = resp.text().await
        .map_err(|e| format!("Read failed: {}", e))?;
    
    // Extract <title>, <meta property="og:title">, <meta property="og:description">, <meta property="og:image">
    let title = extract_meta(&html, "og:title").or_else(|| extract_title(&html));
    let description = extract_meta(&html, "og:description");
    let image = extract_meta(&html, "og:image");
    
    Ok(LinkCard { title, description, image, url: url.to_string() })
}
```

### 7. Visibility model

Map Bytescape visibility to platform-specific values:

| Bytescape | Bluesky | Mastodon | Lemmy |
|-----------|---------|----------|-------|
| public | public | public | public |
| followers | public (Bluesky has no follower-only) | private | subscribed |
| friends | public (no equivalent) | private | subscribed |

For now, store Bytescape visibility in DB, map to platform defaults for cross-posting.

## Files to Modify

| File | Change |
|------|--------|
| `bytescape-server/src/api/feed.rs` | Add `POST /api/posts/create` route and handler |
| `bytescape-server/src/oauth/bluesky.rs` | Add `create_post`, `upload_media_to_bluesky`, `build_link_embed`, `build_image_embed` |
| `bytescape-server/src/oauth/mastodon.rs` | Add `post_status`, `upload_media` |
| `bytescape-server/src/db/posts.rs` | Update `PostRow::create` to accept `visibility` param |
| `bytescape-server/src/db/mod.rs` | New migration 015 for any schema changes |
| `bytescape-server/src/api/mod.rs` | Wire up new route |

## Verification

1. `cargo check` ✅
2. `cargo build` ✅
3. Start server
4. Create a post with text → appears in user's public feed
5. Create a post with linked Bluesky account → appears on bsky.app
6. Create a post with linked Mastodon account → appears on instance timeline
7. Upload image → post includes image on both platforms

## Boundaries (What NOT to do)

- **Do NOT** implement polls in this sprint (separate schema + platform-specific APIs)
- **Do NOT** implement scheduled posts (requires background job scheduler)
- **Do NOT** implement quote posts (requires reference handling + UI)
- **Do NOT** implement post replies/threading (requires parent post tracking)
- **Do NOT** implement custom circles (requires new DB schema for circles + membership)
- **Do NOT** implement "go live" / camera recording (requires WebRTC + streaming infrastructure)
- **Do NOT** implement Lemmy cross-posting (can be added in follow-up sprint)
- **Do NOT** implement emoji picker (frontend-only, can be added later)
- **Do NOT** implement advanced mention/hashtag typeahead (basic @ and # parsing only)

## Post-Sprint Handoff

Update `ROADMAP.md`:
```markdown
| Post composer (core) | Text, media, link cards, cross-posting to Bluesky + Mastodon |
```

Then present user-feedback questions.

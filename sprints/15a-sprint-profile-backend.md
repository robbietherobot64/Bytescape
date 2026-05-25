# Sprint 15a — Backend: Profile API + AP Follow + Upload

**Target:** `bytescape-server/` (backend-executor)

---

## Target Scope

Implement all profile API endpoints (currently stubs), add ActivityPub follow/unfollow, and add avatar/header image upload to S3. Build the foundation for the full profile screen.

---

## Background Context

The DB schema is complete — `users` table has `bio`, `display_name`, `avatar_url`, `header_url`, `theme`, `custom_css`. DB operations (`update_profile`, `set_avatar`, `find_by_*`) all work. `PostRow::feed()` and `PostRow::public_feed()` return paginated user posts. `FollowRow` exists for storing outgoing follows. `activities::follow()` builds an AP Follow activity. The S3 SDK (`aws-sdk-s3`, `aws-config`) is already in `Cargo.toml`.

**But all profile endpoints are stubs** — `api/profile.rs:14-17` returns `"TODO"`. No follow/unfollow API. No image upload infrastructure. No `set_header_url` DB method.

---

## Required Changes

### 1. Add `set_header_url` to `UserRow`

**File:** `src/db/users.rs`

Mirrors existing `set_avatar` (line 130-141):

```
pub async fn set_header_url(pool: &PgPool, id: Uuid, url: &str) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET header_url = $1 WHERE id = $2")
        .bind(url).bind(id).execute(pool).await?;
    Ok(())
}
```

### 2. Extend `update_profile` to accept `avatar_url` and `header_url`

**File:** `src/db/users.rs` (line 76-99)

The current `update_profile` updates `display_name`, `bio`, `theme`, `custom_css` but NOT `avatar_url` or `header_url`. Add optional parameters using COALESCE so they only update when Some:

```
pub async fn update_profile(
    pool: &PgPool, id: Uuid,
    display_name: &str, bio: &str, theme: &str, custom_css: &str,
    avatar_url: Option<&str>, header_url: Option<&str>,
) -> Result<Self, sqlx::Error> {
    sqlx::query_as(
        "UPDATE users SET display_name=$1, bio=$2, theme=$3, custom_css=$4, \
         avatar_url=COALESCE($5, avatar_url), header_url=COALESCE($6, header_url), \
         updated_at=NOW() WHERE id=$7 RETURNING *"
    )
    .bind(display_name).bind(bio).bind(theme).bind(custom_css)
    .bind(avatar_url).bind(header_url).bind(id)
    .fetch_one(pool).await
}
```

### 3. Implement `GET /api/profile/me`

**File:** `src/api/profile.rs`

Returns the authenticated user's full profile. Requires Bearer token.

Response shape:
```
struct ProfileResponse {
    id: String,
    username: String,
    display_name: String,
    bio: String,
    avatar_url: Option<String>,
    header_url: Option<String>,
    theme: String,
    created_at: String,
    posts_count: i64,
    followers_count: i64,
    following_count: i64,
    is_own_profile: bool,       // always true here
    is_following: bool,          // always false here
}
```

Handler: extract user_id from JWT (`extract_user_id` from auth.rs) -> load `UserRow` via `find_by_id` -> count posts via `PostRow::public_feed_count` -> get follower/following counts from `ap_actors` table (query `ap_actors` for this user_id) -> return JSON.

### 4. Implement `GET /api/profile/{username}`

**File:** `src/api/profile.rs`

Public profile view. Optionally authenticated (if Bearer token present, include `is_following` boolean). Same response shape as `GET /api/profile/me`.

Handler: find user by username -> load counts -> if auth header present, check `FollowRow` for existing follow from viewing user to this user -> return JSON with `is_own_profile` = (viewer_id == profile_user.id), `is_following` = (if authed).

### 5. Implement `PUT /api/profile/me`

**File:** `src/api/profile.rs`

Update profile fields. Request body:
```
struct UpdateProfileRequest {
    display_name: Option<String>,
    bio: Option<String>,
    theme: Option<String>,
    avatar_url: Option<String>,
    header_url: Option<String>,
}
```

Handler: extract user_id from JWT -> load current UserRow -> merge provided fields over current values -> call extended `UserRow::update_profile` -> return updated ProfileResponse.

### 6. Implement `GET /api/profile/{username}/feed`

**File:** `src/api/profile.rs`

Paginated posts authored by or imported for this user. Query params: `limit` (default 20), `offset` (default 0).

Handler: find user by username -> load `PostRow::public_feed(user_id, limit, offset)` -> convert each PostRow to FeedPost format -> return `{ items: FeedPost[], has_more: bool }`.

Write a helper `post_row_to_feed_post(row: &PostRow, author_info: &AuthorInfo) -> FeedPost` that extracts text from the `content` JSONB column (try `content.as_str()`, fall back to `content.to_string()`). Reuse the `AuthorInfo` struct from `api/feed.rs`. For has_more, query `count(*)` and check if offset + returned_count < total.

### 7. Add image upload endpoints

**File:** `src/api/profile.rs` (or new `src/api/upload.rs` module)

**Dependency changes to `Cargo.toml`:**
- Add `tokio-util = { version = "0.7", features = ["io"] }` for streaming multipart
- Use axum's built-in `Multipart` extractor (from `axum-extra` feature `multipart`)
- Add `mime_guess = "2"` (already present) for mime validation

Two endpoints:
- `POST /api/profile/me/avatar` — multipart form, field named `file`
- `POST /api/profile/me/header` — multipart form, field named `file`

Both follow the same flow:
1. Extract user_id from JWT
2. Parse multipart to get file bytes and original filename
3. Validate content-type is image (image/jpeg, image/png, image/gif, image/webp)
4. Limit file size: 5MB for avatar, 10MB for header
5. Generate S3 key: `avatars/{user_id}/{uuid}.{ext}` or `headers/{user_id}/{uuid}.{ext}`
6. Upload to S3 if configured, otherwise save to local `./uploads/` directory
7. Construct full URL from config (e.g., `{public_url_base}/{key}`)
8. Update `users.avatar_url` or `users.header_url` via the new DB methods
9. Return `{ url: String }`

**S3 config**: Add `s3_bucket` and `s3_endpoint_url` and `s3_public_base_url` fields to `AppConfig` struct. Read from env vars `S3_BUCKET`, `S3_ENDPOINT`, `S3_PUBLIC_BASE_URL`. If bucket is empty string, use local filesystem fallback.

For local fallback: create `./uploads/{avatars,headers}/` dirs on startup, serve them via `tower_http::services::ServeDir` mounted at `/uploads` in the router.

### 8. Add follow/unfollow endpoints

**File:** `src/api/profile.rs`

#### `POST /api/profile/{username}/follow`

Requires auth. Steps:
1. Extract viewer user_id from JWT
2. Find target user by username (404 if not found)
3. Find target's AP actor from `ap_actors` table (404 if no actor)
4. Build target actor URL: `https://bytescape.social/@{target_username}`
5. Store follow in DB: `FollowRow::create(pool, viewer_id, &target_actor_url, "native", None)`
6. Build AP Follow activity: `activities::follow(&viewer_actor_url, &target_actor_url)`
7. Deliver to target's inbox: use existing AP deliverer (from `activitypub/` module — find the function that sends activities to remote inboxes. Check `activitypub/deliverer.rs` or `inbox.rs` for `send_activity` pattern)
8. Return `{ status: "pending" }` or `{ status: "accepted" }` depending on delivery result

If the target is a local Bytescape user (actor's domain is bytescape.social), skip the AP delivery — just store directly in followers table and set status to "accepted".

#### `POST /api/profile/{username}/unfollow`

Requires auth. Steps:
1. Extract viewer user_id from JWT
2. Find target user by username
3. Find existing FollowRow from viewer to target
4. Delete follow row: `FollowRow::delete(pool, follow_id, viewer_id)`
5. Send Undo(Follow) AP activity to target's inbox (if remote)
6. Remove from followers table if local
7. Return `{ status: "unfollowed" }`

### 9. Add `GET /api/profile/relationships` (batch check)

**File:** `src/api/profile.rs`

Optional but highly useful for the frontend — batch check if the current user follows a list of usernames.

Query param: `usernames=alice,bob,charlie`

Handler: extract user_id from JWT -> for each username, check if a FollowRow exists from user_id to that user's actor URL -> return `{ username: bool }` map.

This avoids N+1 requests when rendering a feed with many authors.

### 10. Register all new routes

**File:** `src/api/profile.rs` — update `routes()` function

Current routes (lines 8-11):
```
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/profile/me", get(get_profile).put(update_profile))
        .route("/api/profile/{username}", get(public_profile))
        .route("/api/profile/{username}/feed", get(public_feed))
}
```

New routes — add:
```
.route("/api/profile/me/avatar", post(upload_avatar))
.route("/api/profile/me/header", post(upload_header))
.route("/api/profile/{username}/follow", post(follow_user))
.route("/api/profile/{username}/unfollow", post(unfollow_user))
.route("/api/profile/relationships", get(relationships))
```

Also add `tower_http::services::ServeDir` for `/uploads` in `main.rs` or `api/mod.rs` when local uploads are enabled.

---

## Files to Modify

| File | Changes |
|------|---------|
| `src/db/users.rs` | Add `set_header_url`, extend `update_profile` with avatar/header params |
| `src/api/profile.rs` | Replace all stubs with real handlers; add follow/unfollow/upload/relationships routes |
| `Cargo.toml` | Add `axum-extra` with multipart feature if needed |
| `src/main.rs` or `src/config.rs` | Add S3 config fields, serve `/uploads` static dir when local mode |
| `src/api/mod.rs` | If upload routes go in separate module, merge it; add ServeDir for /uploads |

---

## Verification

```bash
cd bytescape-server
cargo check
cargo test
```

### Manual API tests (with curl or test script):

1. **GET /api/profile/me** — with valid Bearer token, returns full profile with counts
2. **GET /api/profile/{username}** — returns public profile (works without auth)
3. **GET /api/profile/{username}** — with auth, includes `is_following: true/false`
4. **PUT /api/profile/me** — update bio and display_name, verify response
5. **GET /api/profile/{username}/feed?limit=5** — returns paginated posts
6. **POST /api/profile/{username}/follow** — creates follow, returns success
7. **POST /api/profile/{username}/unfollow** — removes follow, returns success
8. **GET /api/profile/relationships?usernames=a,b,c** — returns follow status map
9. **POST /api/profile/me/avatar** — upload image, returns URL, check DB updated
10. **POST /api/profile/me/header** — upload image, returns URL, check DB updated

---

## Boundaries

- Do NOT modify frontend code
- Do NOT change existing profile stub route paths (keep them as-is, just fill in the handlers)
- Do NOT change the auth system or JWT format
- Do NOT implement wall/comment wall backend (that's a separate sprint)
- S3 integration: if S3 env vars aren't set, use local filesystem fallback — don't crash
- Follow delivery: if remote inbox is unreachable, still store the follow in DB with status "pending"
- Do NOT add a new migration — schema is already complete for this sprint

---

## Post-Sprint Handoff

Update `ROADMAP.md`:
- Move "User Profiles" from Upcoming to Done
- Add "Profile API endpoints implemented, follow/unfollow, image upload" under Done
- If any limitations remain, add to Known Issues

# Sprint 16a — Backend: Profile Fields, Wall, Following/Friends

**Target:** `bytescape-server/` (backend-executor)

---

## Target Scope

Add new profile fields (location, website, pronouns, relationship_status, birthday, occupation, interests), create a persistent wall table with mutual-follows-only posting, and add endpoints for following lists and mutual friends (friends). Extend all existing profile endpoints to include the new fields.

---

## Background Context

The backend already has a complete profile API in `src/api/profile.rs` with endpoints for get, update, public view, feed, upload, follow, unfollow, and relationships. The `users` table has bio, display_name, avatar_url, header_url, theme, custom_css. `UserRow::update_profile` accepts these plus avatar_url and header_url as optional params.

**What is missing for the rebuild:**
- No location, website, pronouns, relationship_status, birthday, occupation, or interests fields
- No wall persistence — wall is frontend-only local state
- No endpoint to list who a user follows (for the right sidebar)
- No endpoint to list mutual follows / friends (for the left sidebar)
- No birthday-to-events integration

---

## Required Changes

### 1. Add new profile fields migration

**New file:** `migrations/005_profile_fields.sql`

```sql
-- Add extended profile fields to users table
ALTER TABLE users ADD COLUMN IF NOT EXISTS location TEXT;
ALTER TABLE users ADD COLUMN IF NOT EXISTS website TEXT;
ALTER TABLE users ADD COLUMN IF NOT EXISTS pronouns TEXT;
ALTER TABLE users ADD COLUMN IF NOT EXISTS relationship_status TEXT;
ALTER TABLE users ADD COLUMN IF NOT EXISTS birthday DATE;
ALTER TABLE users ADD COLUMN IF NOT EXISTS occupation TEXT;
ALTER TABLE users ADD COLUMN IF NOT EXISTS interests TEXT[] DEFAULT '{}';
```

All fields are nullable (except interests which defaults to empty array). This allows users to add/remove fields at will.

### 2. Add wall table migration

**New file:** `migrations/006_wall.sql`

```sql
-- Wall posts (guestbook style)
CREATE TABLE IF NOT EXISTS wall_posts (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    profile_user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    author_user_id  UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    content         TEXT NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_wall_posts_profile ON wall_posts(profile_user_id, created_at DESC);
```

### 3. Register new migrations in db/mod.rs

**File:** `src/db/mod.rs`

Add after MIGRATIONS_004:
```
const MIGRATIONS_005: &str = include_str!("../../migrations/005_profile_fields.sql");
const MIGRATIONS_006: &str = include_str!("../../migrations/006_wall.sql");
```

And in `run_migrations`, add:
```
sqlx::raw_sql(MIGRATIONS_005)
    .execute(pool)
    .await
    .expect("Migration 005 failed");
sqlx::raw_sql(MIGRATIONS_006)
    .execute(pool)
    .await
    .expect("Migration 006 failed");
```

### 4. Extend UserRow with new fields

**File:** `src/db/users.rs`

Add to `UserRow` struct (after `custom_css`):
```rust
pub location: Option<String>,
pub website: Option<String>,
pub pronouns: Option<String>,
pub relationship_status: Option<String>,
pub birthday: Option<chrono::NaiveDate>,
pub occupation: Option<String>,
pub interests: Vec<String>,
```

Note: `interests` uses `Vec<String>` which sqlx maps from `TEXT[]`. If sqlx doesn't support `Vec<String>` directly for `TEXT[]`, use `Vec<String>` with `#[sqlx(default)]` or use a custom type. Actually, sqlx supports `Vec<String>` for `TEXT[]` in Postgres.

### 5. Extend update_profile with new fields

**File:** `src/db/users.rs` (line 76, `update_profile` function)

Change signature to accept all new fields as `Option<String>` (except interests which is `Option<Vec<String>>`):

```rust
pub async fn update_profile(
    pool: &PgPool,
    id: Uuid,
    display_name: &str,
    bio: &str,
    theme: &str,
    custom_css: &str,
    avatar_url: Option<&str>,
    header_url: Option<&str>,
    location: Option<&str>,
    website: Option<&str>,
    pronouns: Option<&str>,
    relationship_status: Option<&str>,
    birthday: Option<chrono::NaiveDate>,
    occupation: Option<&str>,
    interests: Option<&[String]>,
) -> Result<Self, sqlx::Error> {
```

And update the SQL to set all new fields using COALESCE for optional image fields, and direct set for the others:
```sql
UPDATE users
SET display_name = $1, bio = $2, theme = $3, custom_css = $4,
    avatar_url = COALESCE($6, avatar_url),
    header_url = COALESCE($7, header_url),
    location = $8,
    website = $9,
    pronouns = $10,
    relationship_status = $11,
    birthday = $12,
    occupation = $13,
    interests = $14,
    updated_at = NOW()
WHERE id = $5
RETURNING *
```

For `interests`, if `None` is passed, we should keep existing. Use `COALESCE($14, interests)`.

### 6. Add WallPostRow DB operations

**New file:** `src/db/wall.rs`

```rust
//! Wall post database operations.

use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct WallPostRow {
    pub id: Uuid,
    pub profile_user_id: Uuid,
    pub author_user_id: Uuid,
    pub content: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl WallPostRow {
    pub async fn create(
        pool: &PgPool,
        profile_user_id: Uuid,
        author_user_id: Uuid,
        content: &str,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            "INSERT INTO wall_posts (profile_user_id, author_user_id, content) VALUES ($1, $2, $3) RETURNING *"
        )
        .bind(profile_user_id)
        .bind(author_user_id)
        .bind(content)
        .fetch_one(pool)
        .await
    }

    pub async fn list_by_profile(
        pool: &PgPool,
        profile_user_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(
            "SELECT * FROM wall_posts WHERE profile_user_id = $1 ORDER BY created_at DESC LIMIT $2 OFFSET $3"
        )
        .bind(profile_user_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await
    }
}
```

Add `pub mod wall;` to `src/db/mod.rs`.

### 7. Extend ProfileResponse with new fields

**File:** `src/api/profile.rs`

Add to `ProfileResponse` struct:
```rust
location: Option<String>,
website: Option<String>,
pronouns: Option<String>,
relationship_status: Option<String>,
birthday: Option<String>,  // ISO format YYYY-MM-DD or null
occupation: Option<String>,
interests: Vec<String>,
```

In `build_profile_response`, populate these from `user.*` fields. Format birthday as `YYYY-MM-DD` string (or null).

### 8. Extend UpdateProfileRequest with new fields

**File:** `src/api/profile.rs`

Add to `UpdateProfileRequest`:
```rust
location: Option<String>,
website: Option<String>,
pronouns: Option<String>,
relationship_status: Option<String>,
birthday: Option<String>,  // YYYY-MM-DD format, client sends string
occupation: Option<String>,
interests: Option<Vec<String>>,
```

In `update_profile` handler, parse birthday string to `NaiveDate` if provided (or pass None). Use `chrono::NaiveDate::parse_from_str(&bd, "%Y-%m-%d").ok()`.

### 9. Add wall endpoints

**File:** `src/api/profile.rs`

Add routes:
```
.route("/api/profile/{username}/wall", get(list_wall).post(post_wall))
```

#### GET /api/profile/{username}/wall

Query params: `limit` (default 50), `offset` (default 0).

Response: list of wall posts with author info:
```rust
#[derive(Serialize)]
struct WallPostView {
    id: String,
    author: AuthorInfo,  // reuse from feed.rs
    content: String,
    created_at: String,
}
```

Load wall posts from DB, then for each post, look up the author's UserRow to get display_name and avatar_url for the AuthorInfo.

#### POST /api/profile/{username}/wall

Requires auth. Request body: `{ content: String }`.

Steps:
1. Extract viewer_id from JWT
2. Find profile_user by username
3. **Mutual follows check**: Verify that viewer_id and profile_user_id are mutual follows. That means:
   - viewer_id follows profile_user_id (FollowRow exists from viewer to profile's actor URL)
   - profile_user_id follows viewer_id (FollowRow exists from profile to viewer's actor URL)
   
   If not mutual follows, return `AppError::Auth("Only mutual follows can post on this wall".into())`.

4. Create wall post via `WallPostRow::create`
5. Return the created post as WallPostView

### 10. Add following endpoint

**File:** `src/api/profile.rs`

Add route:
```
.route("/api/profile/{username}/following", get(list_following))
```

#### GET /api/profile/{username}/following

Returns everyone the user follows, both native and from linked accounts.

For native follows:
- Query `follows` table for `follower_id = user.id`
- Parse each `followed_actor` URL to extract username/domain
- Return as list of `{ handle: String, display_name: Option<String>, avatar: Option<String>, source: String }`

For linked account follows:
- This might be too complex for MVP. For now, return only native follows.
- In a future sprint, we can aggregate external follows from linked account metadata.

Response:
```rust
#[derive(Serialize)]
struct FollowingView {
    handle: String,
    display_name: Option<String>,
    avatar: Option<String>,
    is_local: bool,
}
```

### 11. Add friends (mutual follows) endpoint

**File:** `src/api/profile.rs`

Add route:
```
.route("/api/profile/{username}/friends", get(list_friends))
```

#### GET /api/profile/{username}/friends

Returns mutual follows — users who both follow each other.

Implementation:
1. Find user by username
2. Get all follows where user is the follower (`follows.follower_id = user.id`)
3. For each followed actor, check if the target user follows back (a FollowRow exists where the target is follower and user is followed)
4. For local users, load their display_name and avatar from users table
5. Return list of mutual follows as `{ handle, display_name, avatar }`

For now, only check local Bytescape mutuals. External mutuals from linked accounts can be added later.

### 12. Birthday events integration

**File:** `src/api/profile.rs` (or wherever events are fetched)

When a user sets their birthday, friends should see it on their events calendar. For this sprint:
- Include birthday in ProfileResponse (done in step 7)
- A future sprint will handle the events calendar integration
- For now, document that birthday is stored and returned, but event calendar auto-creation is deferred

---

## Files to Modify

| File | Changes |
|------|---------|
| `migrations/005_profile_fields.sql` | **New** — add 7 new columns to users table |
| `migrations/006_wall.sql` | **New** — wall_posts table with indexes |
| `src/db/mod.rs` | Add MIGRATIONS_005, MIGRATIONS_006, add `pub mod wall;` |
| `src/db/users.rs` | Add 7 new fields to UserRow, extend update_profile signature and SQL |
| `src/db/wall.rs` | **New** — WallPostRow with create and list_by_profile |
| `src/api/profile.rs` | Extend ProfileResponse, UpdateProfileRequest, add wall/following/friends handlers and routes |

---

## Verification

```bash
cd bytescape-server
cargo check
cargo test
```

### Manual tests:
1. **Migration**: Start server, verify new columns exist in users table, wall_posts table exists
2. **GET /api/profile/me**: Verify new fields appear (all null/empty for existing users)
3. **PUT /api/profile/me**: Update location, website, birthday, interests → verify persisted
4. **GET /api/profile/{username}**: Verify public profile shows new fields
5. **POST /api/profile/{username}/wall**: As mutual follow, post succeeds. As non-mutual, returns 403.
6. **GET /api/profile/{username}/wall**: Lists posts in reverse chronological order
7. **GET /api/profile/{username}/following**: Lists native follows
8. **GET /api/profile/{username}/friends**: Lists mutual follows only

---

## Boundaries

- Do NOT modify frontend code
- Do NOT change existing profile stub route paths
- Do NOT implement external (linked account) follows in the following endpoint — native only for MVP
- Do NOT implement birthday-to-events calendar auto-creation — just store the date
- Do NOT add drag-and-drop or widget system backend — that comes later
- Keep interests as a simple TEXT array, not a normalized interests table (for MVP flexibility)
- Wall posts have no edit/delete for MVP — only create and list

---

## Post-Sprint Handoff

Update ROADMAP.md:
- Under Sprint 15 (User Profiles), add: "Extended profile fields, wall persistence, following/friends lists"
- Remove "Custom Profiles" from Upcoming if widgets are done, or keep if not

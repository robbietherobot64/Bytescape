# Sprint 44a — Profile Fix Pack: Backend

**Target:** `backend-executor` | **Directory:** `bytescape-server/`

## Background

User feedback from Sprint 43 revealed three backend-related profile bugs that must be fixed together because they share the same code path (`update_profile` handler + DB query).

1. **Partial update wipes optional fields** — `update_profile` does NOT use `COALESCE` for `location`, `website`, `pronouns`, `relationship_status`, `birthday`, `occupation`. If the frontend sends a body without one of these (e.g., only updating display_name), the DB sets them to `NULL`.
2. **`custom_profile_fields` not stored** — `WidgetProfileHeader` manages field visibility via `custom_profile_fields`, but this is sent by the frontend in `editForm` and then silently dropped by `ProfileScreen` before the API call. The backend `UpdateProfileRequest` and DB `update_profile()` don't accept this field at all.
3. **Profile feed "No posts yet"** — Initial load of the Posts tab in `WidgetNavigation` shows empty, but applying a date filter then shows posts. This suggests the first `loadPosts(true)` call silently fails (network/timeout/token) and the empty catch handler hides the error.

## Required Changes

### 1. Fix partial-update field wiping

**File:** `src/db/users.rs:146` (UPDATE query)

Add `COALESCE` wrappers for ALL optional profile fields so partial updates don't destroy data:

```sql
UPDATE users
SET display_name = COALESCE($1, display_name),
    bio = COALESCE($2, bio),
    theme = COALESCE($3, theme),
    custom_css = COALESCE($4, custom_css),
    avatar_url = COALESCE($5, avatar_url),
    header_url = COALESCE($6, header_url),
    location = COALESCE($7, location),
    website = COALESCE($8, website),
    pronouns = COALESCE($9, pronouns),
    relationship_status = COALESCE($10, relationship_status),
    birthday = COALESCE($11, birthday),
    occupation = COALESCE($12, occupation),
    interests = COALESCE($13, interests),
    widget_layout = COALESCE($14, widget_layout),
    widget_themes = COALESCE($15, widget_themes),
    custom_profile_fields = COALESCE($16, custom_profile_fields),
    updated_at = NOW()
WHERE id = $17
RETURNING *
```

**File:** `src/db/users.rs:127` (function signature `update_profile`)

Add parameter `custom_profile_fields: Option<&serde_json::Value>` as the second-to-last param before `id`.

Pass `&display_name.unwrap_or(current.display_name)`, etc. OR change all parameters to `Option<&str>` and pass `as_deref()` on every field. The simplest refactor: keep existing call sites but wrap every argument in `Some(...)` or pass `None` when the field is absent.

Actually, simpler: keep the `update_profile` function signature as-is EXCEPT add `custom_profile_fields`. In the function body, for each optional field, pass the current value if the param is `None`. Or just pass `Some(value)` for fields that are present and `None` for fields that are absent.

Wait, current callers:
- `api/profile.rs:466-484` passes concrete values for `display_name`, `bio`, `theme`, `custom_css` (not Optional in the call), and options for everything else.

The easiest fix: change `update_profile` to accept `Option<&str>` for ALL fields (including display_name, bio, theme, custom_css) and use `COALESCE` for every field in the SQL. Then the caller just passes `body.field_name.as_deref()` for everything.

But that changes the function signature significantly. Alternatively: keep the function signature, but inside the function, if a param is `None`, bind the current value instead of NULL. But the function doesn't receive `current`... unless we pass it.

OK, the cleanest approach with minimal change:

**In `api/profile.rs:update_profile` (lines 440-489):**
```rust
let display_name = body.display_name.as_deref().unwrap_or(&current.display_name);
let bio = body.bio.as_deref().unwrap_or(&current.bio);
let theme = body.theme.as_deref().unwrap_or(&current.theme);
let custom_css = body.custom_css.as_deref().unwrap_or(&current.custom_css);
let birthday = body.birthday.as_ref()
    .and_then(|bd| chrono::NaiveDate::parse_from_str(bd, "%Y-%m-%d").ok());
```

Then pass ALL Optional params as-is (they'll be `None` if absent, which gets COALESCED to the current value in DB).

**File:** `src/db/users.rs:146` — Update SQL:
```sql
UPDATE users
SET display_name = COALESCE($1, display_name),
    bio = COALESCE($2, bio),
    theme = COALESCE($3, theme),
    custom_css = COALESCE($4, custom_css),
    avatar_url = COALESCE($5, avatar_url),
    header_url = COALESCE($6, header_url),
    location = COALESCE($7, location),
    website = COALESCE($8, website),
    pronouns = COALESCE($9, pronouns),
    relationship_status = COALESCE($10, relationship_status),
    birthday = COALESCE($11, birthday),
    occupation = COALESCE($12, occupation),
    interests = COALESCE($13, interests),
    widget_layout = COALESCE($14, widget_layout),
    widget_themes = COALESCE($15, widget_themes),
    custom_profile_fields = COALESCE($16, custom_profile_fields),
    updated_at = NOW()
WHERE id = $17
RETURNING *
```

**File:** `src/db/users.rs:127-145` — Add `custom_profile_fields: Option<&serde_json::Value>` param.

**File:** `src/db/users.rs:7-35` — Add `pub custom_profile_fields: serde_json::Value` to `UserRow`.

Actually wait, `UserRow` already might not have this field, and the DB table might not have the column. I need to check the schema. Let me check if there's a migration for this...

From Sprint 18 (Widget Grid), migration 014 added `widget_layout` and `widget_themes` to `users`. I don't see any migration for `custom_profile_fields`. So I need a new migration.

But adding a migration changes the DB schema and requires running it. The production DB needs the migration too. Let me add a migration.

Migration number: The latest migration in the repo is `024_cached_posts.sql`. Use `025_custom_profile_fields.sql`:

### 2. Add `custom_profile_fields` support

**File:** `src/api/profile.rs:87-104` — Add to `UpdateProfileRequest`:
```rust
custom_profile_fields: Option<Vec<CustomProfileField>>,
```
Where `CustomProfileField` is:
```rust
#[derive(Debug, Deserialize, Serialize, Clone)]
struct CustomProfileField {
    field_key: String,
    label: Option<String>,
    content: Option<String>,
    visible: bool,
}
```

This struct might already exist in WidgetProfileHeader.tsx on the frontend. On the backend, we need to define it.

**File:** `src/api/profile.rs:61-84` — Add `custom_profile_fields` to `ProfileResponse`:
```rust
custom_profile_fields: Vec<CustomProfileField>,
```

And in `build_profile_response` (line ~276), include it:
```rust
custom_profile_fields: {
    let val = user.custom_profile_fields.clone();
    serde_json::from_value(val).unwrap_or_else(|e| {
        tracing::warn!("Failed to parse custom_profile_fields for {}: {}", user.username, e);
        vec![]
    })
},
```

**File:** `src/db/users.rs:127-145` — Update signature and function body.

### 3. Profile feed error resilience

The "No posts yet" issue is likely a transient error on first load being swallowed. The `WidgetNavigation.tsx` `loadPosts` catches errors silently (no user-facing error). But this is a frontend issue, addressed in Sprint 44b.

On the backend side, we should make the external-post fetching more resilient:
- Parallel fetching of external account feeds instead of sequential
- Timeout on HTTP requests

But that's additional complexity. For now, let's keep the backend changes focused on the DB/profile updates. The "No posts yet" issue will be addressed in the frontend sprint (add error UI, retry logic).

## Files to Modify

| File | Change |
|------|--------|
| `migrations/017_custom_profile_fields.sql` | NEW — Add `custom_profile_fields JSONB DEFAULT '[]'` to `users` table |
| `src/db/users.rs:7-35` | Add `custom_profile_fields` field to `UserRow` struct |
| `src/db/users.rs:127-184` | Update `update_profile` signature + SQL with COALESCE for all fields + `custom_profile_fields` param |
| `src/api/profile.rs:61-84` | Add `custom_profile_fields` to `ProfileResponse` |
| `src/api/profile.rs:87-104` | Add `custom_profile_fields` to `UpdateProfileRequest` |
| `src/api/profile.rs:238-276` | Parse and include `custom_profile_fields` in `build_profile_response` |
| `src/api/profile.rs:440-489` | Pass `custom_profile_fields` in `update_profile` handler; use current values as fallback for required fields |

## Verification

```bash
cd bytescape-server
sqlx migrate run
cargo test
```

### Manual verification:
1. Create a user with location = "New York", website = "https://example.com"
2. PUT /api/profile/me with ONLY `{ "display_name": "New Name" }`
3. GET /api/profile/me → verify location and website are still intact (not wiped to null)
4. PUT /api/profile/me with `{ "custom_profile_fields": [{"field_key":"bio","visible":true},{"field_key":"location","visible":true}] }`
5. GET /api/profile/me → verify `custom_profile_fields` returned correctly

## Boundaries
- Do NOT modify `widget_layout` or `widget_themes` behavior
- Do NOT touch external API fetching logic (Bluesky/Mastodon clients)
- Do NOT change auth, federation, or unrelated endpoints

## Post-Sprint Handoff
Update ROADMAP.md Known Issues: remove "Profile feed filters" (already removed) and add "Mobile responsive app-wide" as noted by user.

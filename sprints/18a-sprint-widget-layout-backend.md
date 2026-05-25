# Sprint 18a — Widget Layout Storage (Backend)

**Target:** `bytescape-server/` (backend-executor)

---

## Background

The profile screen is being rebuilt as a fully modular widget grid. Each widget's position, size, type, and custom theme must be persisted per user. This sprint adds the DB schema and API surface for storing and retrieving widget layouts and widget themes.

---

## Required Changes

### 1. Migration: add `widget_layout` and `widget_themes` to `users`

**File:** `migrations/010_widget_layout.sql`

```sql
ALTER TABLE users
    ADD COLUMN IF NOT EXISTS widget_layout JSONB NOT NULL DEFAULT '[]',
    ADD COLUMN IF NOT EXISTS widget_themes JSONB NOT NULL DEFAULT '[]';
```

### 2. Update `UserRow::update_profile` to accept widget fields

**File:** `src/db/users.rs`

Add two new optional parameters:

```rust
pub async fn update_profile(
    pool: &PgPool, id: Uuid,
    display_name: &str, bio: &str, theme: &str, custom_css: &str,
    avatar_url: Option<&str>, header_url: Option<&str>,
    location: Option<&str>, website: Option<&str>,
    pronouns: Option<&str>, relationship_status: Option<&str>,
    birthday: Option<&str>, occupation: Option<&str>,
    interests: Option<&[String]>,
    widget_layout: Option<&serde_json::Value>,      // NEW
    widget_themes: Option<&serde_json::Value>,       // NEW
) -> Result<Self, sqlx::Error> {
    sqlx::query_as(
        "UPDATE users SET \
         display_name=$1, bio=$2, theme=$3, custom_css=$4, \
         avatar_url=COALESCE($5, avatar_url), header_url=COALESCE($6, header_url), \
         location=COALESCE($7, location), website=COALESCE($8, website), \
         pronouns=COALESCE($9, pronouns), relationship_status=COALESCE($10, relationship_status), \
         birthday=COALESCE($11, birthday), occupation=COALESCE($12, occupation), \
         interests=COALESCE($13, interests), \
         widget_layout=COALESCE($14, widget_layout), \
         widget_themes=COALESCE($15, widget_themes), \
         updated_at=NOW() WHERE id=$16 RETURNING *"
    )
    .bind(display_name).bind(bio).bind(theme).bind(custom_css)
    .bind(avatar_url).bind(header_url)
    .bind(location).bind(website)
    .bind(pronouns).bind(relationship_status)
    .bind(birthday).bind(occupation)
    .bind(interests)
    .bind(widget_layout).bind(widget_themes)
    .bind(id).fetch_one(pool).await
}
```

### 3. Update `ProfileResponse` to include widget data

**File:** `src/api/profile.rs`

Add to `ProfileResponse`:

```rust
struct ProfileResponse {
    // ... existing fields ...
    widget_layout: Vec<WidgetConfig>,
    widget_themes: Vec<WidgetTheme>,
}
```

Add the corresponding types (right above `ProfileResponse`):

```rust
#[derive(Debug, Serialize, Deserialize)]
struct WidgetConfig {
    id: String,
    widget_type: String,
    col_span: u8,          // 1–12 (how many of 12 columns this widget spans)
    data: serde_json::Value, // widget-specific data (empty {} for API-backed widgets)
    theme_id: String,      // reference to a saved theme
}

#[derive(Debug, Serialize, Deserialize)]
struct WidgetTheme {
    id: String,
    name: String,
    background: Option<String>,
    border_color: Option<String>,
    border_radius: Option<String>,
    text_color: Option<String>,
    font_family: Option<String>,
    padding: Option<String>,
    shadow: Option<String>,
}
```

### 4. Update `build_profile_response` to populate widget fields

**File:** `src/api/profile.rs`

In `build_profile_response`, read `user.widget_layout` and `user.widget_themes` from the DB row and include them in the response. Parse JSON, default to empty Vec if null.

### 5. Update `PUT /api/profile/me` to accept widget layout/themes

**File:** `src/api/profile.rs`

Extend `UpdateProfileRequest`:

```rust
#[derive(Debug, Deserialize)]
struct UpdateProfileRequest {
    // ... existing fields ...
    widget_layout: Option<Vec<WidgetConfig>>,
    widget_themes: Option<Vec<WidgetTheme>>,
}
```

Pass through to `update_profile` in `update_profile_route`.

### 6. Ensure migration runs on server restart

**File:** `src/db/mod.rs` (migration runner)

Add reference to migration `010_widget_layout.sql`.

---

## Files to Modify

| File | Changes |
|------|---------|
| `migrations/010_widget_layout.sql` | New migration |
| `src/db/users.rs` | Add `widget_layout`/`widget_themes` params to `update_profile`; ensure `FromRow` picks up new columns |
| `src/api/profile.rs` | Add `WidgetConfig`/`WidgetTheme` structs, update `ProfileResponse`, `UpdateProfileRequest`, `build_profile_response`, `update_profile_route` |
| `src/db/mod.rs` | Register migration 010 |

## Verification

`cargo check` must pass with zero errors.

## Boundaries

- Do NOT implement any widget logic or rendering — this is pure storage/persistence
- Do NOT change how existing profile fields are stored (display_name, bio, etc.)
- Do NOT validate widget_config JSON structure — pass through as opaque JSONB; frontend validates

## Post-Sprint Handoff

After passing `cargo check`, this is handed to frontend executor for Sprint 18b (widget grid UI).

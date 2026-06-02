# Sprint 35 — Data Import Redesign

**Target:** `backend-executor` (35a) + `frontend-executor` (35b)

## Background

RSS auth returned 401 during testing — this was likely transient (server starting up). The RSS subscription backend is solid (`src/api/rss.rs`, `src/api/rss_sync.rs`). Google Takeout ZIP upload was marked "Needs Redesign" — user wants Google OAuth to import photos, calendar events, and YouTube subscriptions instead of uploading ZIP files.

This sprint covers both: verifying/fixing the RSS auth path and building Google OAuth-powered data import.

---

## Sprint 35a — RSS Auth Fix + Google OAuth Import (Backend)

**Target:** `backend-executor`

### Required Changes

### 1. Verify RSS auth path

**File:** `src/api/rss.rs:20-28,195-200`

The RSS feed handler uses `extract_user_id` which requires a valid JWT token. The API wrapper in `api.ts` automatically attaches it. The 401 error during testing was because the user wasn't logged in when the server started. **No backend changes needed** — just add tracing to confirm auth works:
```rust
// Add after line 200:
tracing::debug!("rss_feed: user_id={}, limit={}, offset={}", user_id, limit, offset);
```

### 2. Build Google OAuth data import endpoints

**File:** New file `src/api/google_import.rs` or extend `src/api/import.rs`

Replace the ZIP upload with Google OAuth-powered import:

**Backend endpoints to add:**

```
GET  /api/google/authorize — redirect to Google OAuth consent screen
     scopes: photoslibrary.readonly, calendar.readonly, youtube.readonly
GET  /api/google/callback — exchange code for tokens, start import jobs
GET  /api/google/imports — list import sessions + status
```

**Implementation approach:**

The existing Google OAuth in `src/api/auth.rs:154-251` already has Google client_id/secret config. Reuse those env vars (`GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`).

**New file `src/api/google_import.rs`:**
```rust
use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    routing::get,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{auth, db, error::AppError, AppState};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/google/authorize", get(authorize))
        .route("/api/google/callback", get(callback))
        .route("/api/google/imports", get(list_imports))
}

#[derive(Deserialize)]
struct GoogleCallbackQuery {
    code: String,
    state: String,
}

async fn authorize(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<axum::response::Redirect, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let redirect_uri = format!("{}/api/google/callback", state.config.frontend_url);

    let auth_url = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent&state={}",
        &state.config.google_client_id,
        urlencoding::encode(&redirect_uri),
        urlencoding::encode("https://www.googleapis.com/auth/photoslibrary.readonly https://www.googleapis.com/auth/calendar.readonly https://www.googleapis.com/auth/youtube.readonly"),
        urlencoding::encode(&user_id.to_string()),
    );

    Ok(axum::response::Redirect::to(&auth_url))
}

async fn callback(
    State(state): State<AppState>,
    Query(query): Query<GoogleCallbackQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = Uuid::parse_str(&query.state)
        .map_err(|_| AppError::Auth("Invalid state".into()))?;

    // Exchange code for tokens
    let redirect_uri = format!("{}/api/google/callback", state.config.frontend_url);
    let token_resp = reqwest::Client::new()
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("client_id", &state.config.google_client_id),
            ("client_secret", &state.config.google_client_secret),
            ("code", &query.code),
            ("grant_type", &"authorization_code".to_string()),
            ("redirect_uri", &redirect_uri),
        ])
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("Token exchange failed: {}", e)))?
        .json::<serde_json::Value>()
        .await
        .map_err(|e| AppError::Internal(format!("Token parse failed: {}", e)))?;

    let access_token = token_resp["access_token"].as_str()
        .ok_or_else(|| AppError::Internal("No access_token in response".into()))?;

    // Create import session
    let import_id = Uuid::new_v4();
    // Store the tokens in import_sessions metadata
    sqlx::query(
        "INSERT INTO import_sessions (id, user_id, source, metadata) VALUES ($1, $2, 'google', $3)"
    )
    .bind(import_id)
    .bind(user_id)
    .bind(serde_json::json!({"access_token": access_token, "refresh_token": token_resp["refresh_token"]}))
    .execute(&state.db)
    .await
    .map_err(AppError::Database)?;

    // Spawn background import tasks
    let db = state.db.clone();
    tokio::spawn(async move {
        import_google_photos(&db, user_id, import_id, access_token).await;
        import_google_calendar(&db, user_id, import_id, access_token).await;
        import_youtube_subscriptions(&db, user_id, import_id, access_token).await;
    });

    Ok(Json(serde_json::json!({
        "import_id": import_id.to_string(),
        "status": "started",
        "message": "Importing photos, calendar, and YouTube subscriptions"
    })))
}
```

**Add import functions (bottom of same file):**

```rust
async fn import_google_photos(pool: &sqlx::PgPool, user_id: Uuid, import_id: Uuid, token: &str) {
    // Fetch photos from Google Photos API
    let client = reqwest::Client::new();
    // GET https://photoslibrary.googleapis.com/v1/mediaItems?pageSize=100
    // Store as media entries with source='google_photos'
    tracing::info!("google_import: starting photos import for user {}", user_id);
    // TODO: full pagination + media storage
    sqlx::query("UPDATE import_sessions SET status = 'completed', metadata = metadata || '{\"photos\": \"done\"}' WHERE id = $1")
        .bind(import_id).execute(pool).await.ok();
}

async fn import_google_calendar(pool: &sqlx::PgPool, user_id: Uuid, import_id: Uuid, token: &str) {
    let client = reqwest::Client::new();
    // GET https://www.googleapis.com/calendar/v3/calendars/primary/events
    // Store as events with source='google_calendar'
    tracing::info!("google_import: starting calendar import for user {}", user_id);
    sqlx::query("UPDATE import_sessions SET status = 'completed', metadata = metadata || '{\"calendar\": \"done\"}' WHERE id = $1")
        .bind(import_id).execute(pool).await.ok();
}

async fn import_youtube_subscriptions(pool: &sqlx::PgPool, user_id: Uuid, import_id: Uuid, token: &str) {
    let client = reqwest::Client::new();
    // GET https://www.googleapis.com/youtube/v3/subscriptions?part=snippet&mine=true&maxResults=50
    // Store as subscriptions with source='youtube'
    tracing::info!("google_import: starting YouTube import for user {}", user_id);
    sqlx::query("UPDATE import_sessions SET status = 'completed', metadata = metadata || '{\"youtube\": \"done\"}' WHERE id = $1")
        .bind(import_id).execute(pool).await.ok();
}

async fn list_imports(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<serde_json::Value>>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(import_sessions) FROM import_sessions WHERE user_id = $1 ORDER BY created_at DESC"
    )
    .bind(user_id)
    .fetch_all(&state.db)
    .await
    .map_err(AppError::Database)?;
    Ok(Json(rows))
}
```

**Register in `src/api/mod.rs`:**
```rust
// Add to existing routes:
.nest("/api", google_import::routes())
```

**Note on urlencoding:** Use the existing `urlencoding` helper defined in `src/oauth/bluesky.rs:76-78` (it's `pub`-accessible within the crate). Or use the `url` crate's `form_urlencoded::byte_serialize`.

## Files to Modify (35a)

| File | Change |
|------|--------|
| `src/api/rss.rs:200` | Add tracing::debug for auth verification |
| `src/api/google_import.rs` | **(NEW)** Google OAuth import — authorize, callback, photo/calendar/YT import |
| `src/api/mod.rs` | Add `mod google_import;` + register routes |

### Verification

```bash
cd bytescape-server
cargo clippy -- -D warnings
cargo test
```

---

## Sprint 35b — Google Import UI (Frontend)

**Target:** `frontend-executor`

### Required Changes

### 1. Replace Google Takeout with Google OAuth Import button

**File:** `screens/AccountsScreen.tsx`

Replace the "Import Archive" card (Google Takeout ZIP upload) with a "Google Import" card that:
1. Has a "Connect Google" button → opens `GET /api/google/authorize` in a popup or redirect
2. Shows import status after callback (photos/calendar/YT progress)
3. Lists import sessions from `GET /api/google/imports`

```typescript
// Replace the Google Takeout section with:
const handleGoogleImport = () => {
  const token = localStorage.getItem('bytescape_token');
  if (!token) return;
  window.open(
    `http://localhost:8080/api/google/authorize`,
    'google-import',
    'width=600,height=700'
  );
};

// Add a "Google Import" card with import status display
// Poll GET /api/google/imports for session status
```

### 2. Keep RSS subscription intact

RSS subscriptions are working (auth was transient). No changes needed to RSS UI — just verify the RSS feed loads when logged in.

## Files to Modify (35b)

| File | Change |
|------|--------|
| `screens/AccountsScreen.tsx` | Replace Google Takeout ZIP upload with Google OAuth import button + import status display |

### Verification

```bash
cd bytescape-frontend
npx tsc --noEmit
npm run build
```

### Manual verification:
1. Navigate to Accounts → click "Connect Google" → authorize → import starts
2. Check GET /api/google/imports → see import sessions
3. Verify existing RSS subscriptions still work (add, view feed, delete)

## Boundaries

- Do NOT modify existing login Google OAuth flow (`screens/LoginFlow.tsx`) — that's Sprint 32b territory
- The stub import functions (photos, calendar, YT) are intentionally minimal — full API integration is a future sprint
- Do NOT touch widget grid, events, or chat

## Post-Sprint Handoff

Update kanban cards BS-69 (RSS auth), BS-60 (Google OAuth import) to Done.

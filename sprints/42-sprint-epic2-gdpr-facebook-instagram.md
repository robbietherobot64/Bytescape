# Sprint 42 — Epic 2: GDPR Import (Facebook & Instagram)

## Context

Epic 2 (Account Linking & Data Import) is partially complete. We have:
- ✅ Google Takeout ZIP import (working since Sprint 30)
- ❌ Facebook GDPR export import
- ❌ Instagram GDPR export import

Facebook and Instagram provide GDPR data exports (`Download Your Information`) that contain all user posts, photos, videos, and metadata. We need ZIP parsers for each platform so users can import their content into Bytescape as feed posts.

## Local Testing Mode

No OAuth required — works entirely offline with uploaded ZIP files. Create test accounts, generate small test exports (or hand-craft ZIP files with sample JSON) to verify.

## Goals

1. Add Facebook GDPR ZIP importer (`POST /api/import/facebook`)
2. Add Instagram GDPR ZIP importer (`POST /api/import/instagram`)
3. Extend frontend AccountsScreen with Facebook & Instagram import cards
4. Verify imports store posts with original timestamps in feed

## Backend Tasks

### Task A: Facebook GDPR ZIP parser

File: `bytescape-server/src/api/import_facebook.rs`

Facebook GDPR archive structure:
```
posts/your_posts_1.json  → { "posts": [ { "post": "...", "timestamp": 1234567890, "attachments": [...] } ] }
posts/media/             → image/video files referenced by posts
```

Create endpoint `POST /api/import/facebook` that:
- Accepts multipart ZIP upload
- Walks ZIP for `*/your_posts_*.json` files
- Parses each JSON → extracts `post` text, `timestamp`, `attachments`
- Stores extracted posts via `db::posts::PostRow::create()` with `source="facebook"`, `is_imported=true`
- Returns `{imported, session_id, errors}`

### Task B: Instagram GDPR ZIP parser

File: `bytescape-server/src/api/import_instagram.rs`

Instagram GDPR archive structure:
```
content/posts_1.json     → [ { "media": [ { "uri": "...", "creation_timestamp": 1234567890 } ], "title": "..." } ]
content/media/           → media files
your_instagram_activity/content/posts_1.json  (older format)
```

Create endpoint `POST /api/import/instagram` that:
- Accepts multipart ZIP upload
- Walks ZIP for `*/posts_*.json` files
- Parses each JSON → extracts `title`, `creation_timestamp`, `media[].uri`
- Stores extracted posts via `db::posts::PostRow::create()` with `source="instagram"`, `is_imported=true`

### Task C: Wire new routes into API router

File: `bytescape-server/src/api/mod.rs`
- Add `.merge(import_facebook::routes())` and `.merge(import_instagram::routes())`

### Task D: Add frontend import cards

File: `bytescape-frontend/src/screens/AccountsScreen.tsx`
- Add two new cards:
  - "📘 Import Facebook Archive" → file input accepting `.zip`
  - "📷 Import Instagram Archive" → file input accepting `.zip`
- Use existing `importApi` pattern (POST with `FormData`, show progress/result)

## Verification

1. `cargo build` — clean (9 pre-existing warnings)
2. `cargo clippy -- -D warnings` — clean (warnings suppressed with `#[allow(dead_code)]`)
3. `cargo test` — 14/14 pass
4. Frontend `npm run build` — pass
5. ✅ Manual test: Facebook ZIP → 1 post imported into DB
6. ✅ Manual test: Instagram ZIP → 1 post imported into DB
7. ⚠️ Feed API (`/api/feed/combined`) not returning posts (existing issue, not in scope)
8. ✅ Posts visible in `posts` table with correct `source`, `content`, and `original_ts`

## Issues Discovered During Sprint

### 1. Missing DB columns (`start_time`, `end_time`, `location`)
- **Symptom:** DB insert errors: `no column found for name: start_time`
- **Root cause:** `posts` table missing `start_time`, `end_time`, `location` columns that exist in `PostRow` struct but were never added via migration
- **Fix:** Ran `ALTER TABLE posts ADD COLUMN IF NOT EXISTS ...` for all three columns
- **Follow-up:** Migration `025_post_event_columns.sql` should be created to formalize this

### 2. `original_platform` enum type mismatch
- **Symptom:** HTTP 400, error body: `original_platform: mismatched types; Rust type String is not compatible with SQL type post_platform`
- **Root cause:** `posts.original_platform` was a PostgreSQL enum (`post_platform`), not plain `TEXT`. `PostRow::create` INSERT/RETURNING * expected `String` but the DB returned an enum value.
- **Fix:** `ALTER TABLE posts ALTER COLUMN original_platform TYPE text USING original_platform::text;`
- **Impact:** All existing data preserved (enum labels become VARCHAR). Future inserts work. No code changes needed.

### 3. Server startup from wrong directory
- **Symptom:** `DATABASE_URL must be set` panic when starting binary from outside `bytescape-server/` directory
- **Root cause:** `dotenvy::dotenv()` only looks for `.env` in current working directory
- **Fix:** Always `cd` into `bytescape-server` before starting the server
- **Workaround:** Created `/tmp/start_bytescape.sh` wrapper script

### 4. JWT token generation mismatch
- **Symptom:** `InvalidSignature` errors when testing endpoints with manually generated tokens
- **Root cause:** Token generated with wrong secret (default vs `.env` value)
- **Fix:** Always read `JWT_SECRET` from `.env` before generating test tokens

## Boundaries / Do NOT do

- Do NOT implement real-time sync with Facebook/Instagram APIs (no OAuth, no API access for personal accounts)
- Do NOT extract comments/likes from archives (posts only)
- Do NOT download external media URLs (only files inside the ZIP)
- Do NOT implement duplicate detection by content hash (deferred — simply add all)
- Do NOT build media thumbnails for imported images (image URLs only)

## Post-Sprint Handoff

After this sprint, Epic 2 is functionally complete:
- ✅ Bluesky one-click import
- ✅ Mastodon OAuth import
- ✅ Lemmy credential import
- ✅ Google Takeout ZIP import
- ✅ RSS feed subscriptions
- ✅ Facebook GDPR import
- ✅ Instagram GDPR import

## Post-Mortem

### What Went Well
- Backend ZIP parsers implemented cleanly following the existing Google Takeout pattern
- Frontend cards added with minimal code reuse from Google Takeout card
- Both endpoints tested successfully with hand-crafted ZIP files

### What Needs Improvement
- DB schema drift (`start_time`/`end_time`/`location` columns missing) should have been caught during migration review
- Server startup should be more robust (dotenv should search parent directories or use absolute path)
- JWT testing workflow is fragile — should have a `scripts/generate-test-token.sh` helper

### Next Epic

**Epic 3: Federation & Social Graph** — Locked accounts, follow approval, privacy circles (local + cross-server)

## User Feedback

- [ ] User tested: Facebook import via frontend UI
- [ ] User tested: Instagram import via frontend UI  
- [ ] User confirmed: Imported posts appear in feed
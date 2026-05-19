# Sprint v27: Forums Feature Parity — Backend Track

## Objective
Bring Lemmy, mbin, and PieFed (collectively "forums") to feature parity with Mastodon and Bluesky. Users must be able to link forum accounts, see forum posts in the unified timeline, view embedded media, and subscribe to communities.

## Pre-Condition (DONE)
✅ `link_threadiverse_account` command registered and compiling (fixed in pre-sprint hotfix).

## Tasks

### B27-1: JWT Session Persistence
**File:** `src-tauri/src/commands/threadiverse.rs`
- After successful login, persist the JWT in the keychain alongside the `LinkedAccount`.
- Add a helper `get_forum_jwt(keychain, protocol, instance) -> Option<String>` to retrieve stored JWTs.
- The JWT should be stored in the `platform_identifier` field of `LinkedAccount` (it's already `Option<String>`) or in a new dedicated `AuthData` field if security review requires it.

### B27-2: Integrate Forums into Unified Timeline
**File:** `src-tauri/src/commands/import.rs` (lines ~1506-1553)
- After the Mastodon fetch block, add a parallel forum fetch block.
- For each linked forum account (filter `linked_accounts` by protocol in `["lemmy", "mbin", "piefed"]`):
  - Retrieve stored JWT from keychain.
  - Call the appropriate connector's `fetch_feed()` with `type_="Subscribed"` (or `"All"` if no subscriptions).
  - Convert results to `BlueskyImportedPost` (the unified struct used in `get_timeline`).
  - Merge into `all_posts`.
- Keep this block under 30 lines. All logic lives in the connectors.

### B27-3: Improve Lemmy Media Detection
**File:** `src-tauri/src/connectors/lemmy.rs`
- Expand media detection beyond just file extensions:
  - Check `thumbnail_url` field on Lemmy posts → populate `media_thumbnails`.
  - Detect video URLs (`.mp4`, `.webm`, YouTube/PeerTube embeds) → set `media_kinds: ["video"]`.
  - For `post.url` that isn't media, populate `link_url` + `link_title` + `link_description` using post title/body.
- Add `post.ap_id` as `original_url` for linking back to the source.

### B27-4: Implement mbin Connector
**File:** `src-tauri/src/connectors/mbin.rs`
- Implement `login()` — mbin uses OAuth2 bearer tokens via `/api/v1/auth/token`.
- Implement `fetch_feed()` — mbin API: `GET /api/v1/entries?sort=newest&perPage={limit}`.
- Map mbin response into `FeedEntry` with correct source="mbin".
- Handle paginated responses.

### B27-5: Implement PieFed Connector
**File:** `src-tauri/src/connectors/piefed.rs`
- PieFed is ActivityPub-compatible. Implement feed fetch via its REST API.
- If PieFed has a standard API, implement it. If not, use ActivityPub outbox fetching via the existing AP infrastructure.
- Map responses into `FeedEntry` with source="piefed".

### B27-6: Community Subscribe Command
**File:** `src-tauri/src/commands/threadiverse.rs`
- Add `subscribe_lemmy_community(instance, community_id, jwt, state)` command.
- Calls Lemmy API: `POST /api/v3/community/follow` with `{community_id, follow: true}`.
- Register in `lib.rs` invoke_handler.

### B27-7: Forum-Specific Feed Command
**File:** `src-tauri/src/commands/threadiverse.rs`
- Add `fetch_forums_feed(limit, cursor, state)` command.
- Fetches from ALL linked forum accounts in parallel.
- Returns `Vec<FeedEntry>` sorted by timestamp.
- This enables the frontend "Forums" tab to call a dedicated command instead of filtering the unified feed.

## Guardrails
- All new commands use `State<'_, AppState>` (NOT `Arc<AppState>`).
- Network requests use 10s timeout via `state.http_client`.
- No `TODO` comments — implement fully or mark with `#[cfg(debug_assertions)]` stubs.
- Unit tests for JSON parsing of Lemmy/mbin API responses.

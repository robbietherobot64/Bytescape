# Bytescape Roadmap

## Current State

Bytescape is a federated social network where imported digital history becomes part of your living presence on the web. Server foundation, auth, and ActivityPub federation are built. The frontend SPA has a 3-column feed layout with real content from Bluesky/Mastodon/Lemmy. Multiple external platforms can be linked — follows, hashtags, saved feeds, and Lemmy communities are imported as sidebar subscriptions and feed into a unified timeline.

## Project Structure

| Directory | Purpose |
|-----------|---------|
| `bytescape-server/` | Rust server (axum, Postgres, ActivityPub) |
| `bytescape-frontend/` | Frontend React SPA |
| `tauri-browser/` | Desktop app (future Browser build) |
| `sprints/` | Planning documents |
| `archive/` | Reference documentation |

---

## Done

### Server Foundation
- Axum server skeleton, Postgres schema (8 tables), config, error types
- DB CRUD: users, ap_actors, posts, media, follows, followers, import_sessions, delivery_queue
- AP types, actor, signatures, WebFinger, activities, ed25519 key ops
- Axum endpoints: GET /@{username}, /.well-known/webfinger, /api/health
- 14 server tests

### Auth & Signup
- Password hashing (Argon2id), JWT creation/validation (30-day expiry)
- POST /api/auth/signup (email+password+public key → user + AP actor)
- POST /api/auth/login (email+password → JWT)

### Identity & DID
- `did:web:{username}.bytescape.social` DID Document generation
- DID Document with Ed25519 Multikey, ActivityPub service endpoint, `alsoKnownAs`
- GET /api/identity/did?username={user}
- `alsoKnownAs` loaded from DB, injected into AP actor output

### AP Federation
- POST /@{username}/inbox — receives activities, HTTP signature verification
- Activity routing: Follow → auto-accept + store follower, Create → store post, Undo(Follow) → remove follower
- GET /@{username}/outbox — paginated OrderedCollection from Postgres
- GET /@{username}/followers — follower actor IDs
- GET /@{username}/following — followed actor URLs
- Remote actor public key + inbox fetching for verification and Accept responses

### Frontend Foundation
- api.ts — universal bridge (Tauri IPC fallback, server fetch for web)
- Login flow: welcome → auth → terminal boot → feed
- TerminalMenu clickable options; TerminalBoot crash fix (React StrictMode)
- Account setup + onboarding screens wired into signup flow
- 3-column FeedLayout (280px | 1fr | 300px) with CategorySidebar, FeedColumn, SocialPanel
- TabBar with browser-style tabs + close buttons + hamburger menu
- CategorySidebar with collapsible categories: Follows, Feeds, Hashtags, Subscriptions

### Interest System (Sprint 09)
- 55 interests across 10 categories with static source mapping
- GET /api/feed/interests — public Bluesky search + Mastodon hashtags + Bluesky feeds
- POST /api/subscriptions/bootstrap — creates subscriptions from interest IDs
- Interest picker accessible from gear icon and hamburger menu
- Picker hidden for returning users with linked accounts

### Bluesky Account Linking (Sprint 10)
- POST /api/accounts/link with app passwords (`com.atproto.server.createSession`)
- Following count 100% accurate via `count_follow_records` (repo listRecords)
- ALL follows imported (no 50-limit); dead/unresolvable DID accounts imported with labels
- Saved feeds imported as subscriptions (source="bluesky_saved_feed")
- Source uses stable DID (not handle) to prevent ON CONFLICT dupes
- GET /api/friends — mutual follows from linked Bluesky accounts
- Bluesky session expiry detection (401/403 → "Session expired")
- Bearer-auth fallback in feed for credential-linked accounts

### Fediverse Account Linking (Sprint 11)
- **Mastodon**: OAuth flow (register app → authorize → exchange code → import follows + hashtags)
  - Fixed `https://` normalization in authorize_url and exchange_code
  - Profile stats (followers/following/posts) stored from verify_credentials
  - Hashtags cleaned up on unlink
  - Redirect URL config (mastodon_redirect_uri, frontend_url)
- **Lemmy**: JWT credential login → fetch profile from /api/v3/site → import subscribed communities
  - Communities paginated (limit=50) with both header and query-param auth
  - Profile stats (post_count) from site endpoint
  - Communities stored as subscriptions category="subscriptions"
  - Lemmy feed posts via fetch_lemmy_timeline (normalized with title/community/username format)
  - Communities cleaned up on unlink
- **PieFed**: Returns clear "unsupported" error (no dynamic app registration)
- **Platform detection**: nodeinfo 2.0/2.1 → Mastodon, Pixelfed, Lemmy, PieFed, Friendica, Akkoma, Pleroma
- **Frontend**: Two-step flow (instance → detect platform → OAuth redirect or credential form)
- **AccountsScreen + LoginFlow**: Unified "Fediverse Account" card, Lemmy credential form, OAuth success/error handling
- OAuth callback success redirect with notification toast (App.tsx)
- Error sanitization (strip HTML, truncate)

### User Profiles (Sprint 15)
- Profile API endpoints: GET/PUT /api/profile/me, GET /api/profile/{username}, GET /api/profile/{username}/feed
- Image upload: POST /api/profile/me/avatar, POST /api/profile/me/header (S3 + local fallback)
- Follow/unfollow: POST /api/profile/{username}/follow, POST /api/profile/{username}/unfollow
- Batch follow check: GET /api/profile/relationships?usernames=...
- `update_profile` extended with avatar_url/header_url, `set_header_url` DB method
- Frontend: two-tab profile screen (Profile landing + Posts feed)
- Profile editing: display_name, bio, theme, avatar/header upload
- Theme picker: default, dark, synthwave, forest, ocean
- Author click navigation: internal users open profile tab, external users open instance link
- Follow/unfollow buttons on other users' profiles
- Linked accounts mini view, subscriptions chips, wall (local state)
- Avatar/header images with border-radius 50%, themed colors

### Profile Rebuild (Sprint 16)
- Complete frontend rewrite: MySpace-inspired 3-column layout (friends left | profile center | following right)
- 3 retro themes: Terminal (default), 1999 GeoCities, Windows XP Aero
- Extended profile fields: location, website, pronouns, relationship_status, birthday, occupation, interests
- Profile details as deletable/addable chips next to avatar
- Persistent wall (guestbook style) with mutual-follows-only posting
- Friends sidebar: mutual follows with avatars
- Following sidebar: all follows with external indicator
- Profile edit form with all fields + theme picker + avatar/header upload
- 1999 guestbook wall: alternating row colors, visitor counter, "Sign My Guestbook!" header

### Frontend Polish
- Account card stats layout (flex-column, flex-wrap, border-top)
- Post media: full-width images, autoplay muted videos, lightbox full-screen viewer
- Lemmy post formatting: title / community / username / body

---

## Known Issues

- **Media gallery**: Code is in place but not rendering correctly — needs debugging
- **Mastodon stats**: Existing linked accounts need unlink/re-link to populate stats
- **Redirect URL port**: `frontend_url` config must match Vite dev server port (usually 5173)
- **Inactive Lemmy communities**: Feed shows posts only for communities with recent activity
- **PieFed**: No API support for app registration — needs token-based approach
- **Profile wall**: Backend persistence exists, but no edit/delete for wall posts yet

---

## Completed (Hotfix)

| Item | Description |
|------|-------------|
| Mastodon double-@ fix | Removed redundant `@` wrapping in `normalize_mastodon_post` |
| Mastodon profile URL fix | `.filter(Boolean)` on `split('@')` in App.tsx to handle leading `@` |
| Emoji reactions | Full per-post emoji voting with up/down mapping, platform forwarding, DB counts |
| Reaction toggle/remove | Click same emoji again to unfavourite/unlike and delete DB row |
| Bluesky like fix | `post.id` now stores AT URI instead of CID |
| Mastodon POST fix | `favourite`/`unfavourite` now use POST instead of GET |
| Remote status resolve | Falls back to Mastodon search API when remote ID 404s |
| MP4 video rendering | Video attachments pushed to `media` instead of `embeds` |
| Event Display + Interactions (Sprint 20) | Fixed event sort order (asc chronological), local time display, full content_html rendering, picture_url extraction from attachments, added Like/Comment/Share UI on events |
| Chat Mini-Matrix Backend (Sprint 21a) | Custom Matrix C-S API surface inside Axum: well-known, login, rooms, messages, sync |
| Chat Matrix UI (Sprint 21b) | `matrix-js-sdk` integration, compact sidebar chat, full-screen Chat tab, friend-to-DM flow |
| Bluesky like/unlike | Fixed CID usage in `like_post`, implemented `deleteRecord` for toggle-off, stored like rkey in DB metadata |
| Bluesky profile links | Clicking Bluesky author opens `https://bsky.app/profile/{handle}` in new tab |
| Mastodon profile links | Clicking Mastodon author opens instance profile in new tab (author_url) |
| Post Composer (Sprint 22) | Text/media/link composer with floating FAB, modal overlay, cross-posting to Bluesky + Mastodon |

---

### Profile Linked-Data Aggregation (Sprint 17a)
- Rewrote `/api/profile/{username}/following` to merge local AP follows + Bluesky follows + Mastodon follows (deduped by username)
- Rewrote `/api/profile/{username}/friends` to merge local mutuals + Bluesky mutuals (intersection of follows/followers)
- Rewrote `/api/profile/{username}/feed` to merge local posts + Bluesky author feed + Mastodon account statuses (deduped, sorted by date, paginated)
- Added `MastodonApiClient::get_account_statuses()` for fetching user-owned posts from Mastodon
- Made `normalize_bluesky_post` and `normalize_mastodon_post` `pub(crate)` for cross-module reuse

### Modular Profile Widget Grid (Sprint 18)
- Migration 014: added `widget_layout` and `widget_themes` JSONB columns to `users` table
- 12-column CSS Grid widget system (`col_span: 1–12`)
- 13 widget types: Banner, AvatarName, About, Stats, Posts, Friends, Following, Wall, MusicPlayer, PhotoGallery, CustomLinks, Status
- Per-widget theme system with 4 default themes (Default, Terminal, GeoCities, Aero)
- WidgetThemeEditor modal for customizing themes via UI (colors, fonts, padding, shadow, border radius)
- ProfileToolbar with Edit/Preview/Save/Cancel/Add Widget controls
- Default layout auto-generated for new users
- Mobile responsive: single-column collapse below 900px
- Replaced old 3-column layout + tabs entirely

## Upcoming

| Sprint | Description |
|--------|-------------|
| Subscription Interaction | Subscription chips filter feed by hashtag/user; X button to delete; multi-select filtering |
| Post Composer | Compose & publish to linked accounts |
| Post Details & Comments | Click post to view full thread with comments, reply status visibility |
| Matrix E2EE | End-to-end encryption via `@matrix-org/matrix-sdk-crypto-wasm` |
| Matrix S2S Federation | Server-to-server federation so Bytescape users can chat with external Matrix homeservers |
| Chat Polish | Message reactions, read receipts, typing indicators, file uploads in chat |
| Bluesky DM Integration | Proxy Bluesky chat into Bytescape via `chat.bsky.convo.*` APIs |
| Mastodon DM Integration | Proxy Mastodon direct messages into Bytescape |
| Custom Profiles | Widget system, full CSS customization, drag-and-drop layout |
| Mobile Responsive | Adaptive layout for small screens |
| Search | Functional search bar for people/feeds/hashtags |
| PieFed Token Auth | Token-based approach for PieFed (no dynamic app registration API) |

# Bytescape API Contract — Single Source of Truth

**Status:** v1 — reconciled against live `test.bytescape.social` (2026-08-17)
**Canonical backend:** `bytescape-server/` (v0.2.0, Rust/Axum, live on :8091)
**Canonical frontend:** `bytescape-frontend/` (React, `src/utils/api.ts` + `apiChat.ts`)
**Rule:** Every endpoint the frontend calls MUST resolve to a backend route returning 200/401 (never 404). This document is the contract both sides reference. If a route changes, update this file first.

## Legend

| Status | Meaning |
|--------|---------|
| ✅ | Frontend call matches backend route + shape |
| 🔧 | Frontend calls wrong path/method — rename needed |
| ❌ | Backend route missing — add or remove frontend call |
| ⚠️ | Both exist, shape mismatch — adapter needed |

---

## 1. Auth

| Frontend call | Backend route | Status | Notes |
|---|---|---|---|
| `oauthApi.blueskyAuthorize()` → `GET /api/auth/bluesky/authorize` | `GET /api/auth/bluesky/authorize` | ✅ | Returns `{url}` |
| `oauthApi.blueskySignup()` → `POST /api/auth/oauth-signup/bluesky` | `POST /api/auth/oauth-signup/bluesky` | ✅ | Returns `{url}` |
| `oauthApi.blueskyCheck()` → `GET /api/oauth/bluesky/check` | ❌ no route | ❌ | Backend has no `/api/oauth/bluesky/check`. Used by `OAuthCallback.tsx` polling. **Add route** or poll `/api/auth/me` instead. |
| `oauthApi.completeSignup()` → `POST /api/auth/oauth-complete` | ❌ no route | ❌ | Backend has no `/api/auth/oauth-complete`. Used by `LoginFlow.tsx`. **Add route** or remove call. |
| `api('/api/auth/refresh')` | `POST /api/auth/refresh` | ✅ | Token refresh |
| `api('/api/auth/me')` | `GET /api/auth/me` | ✅ | Current user |
| `api('/api/auth/logout')` | `POST /api/auth/logout` | ✅ | Logout |
| `api('/api/auth/register')` | `POST /api/auth/register` | ✅ | Native signup |
| `api('/api/auth/login')` | `POST /api/auth/login` | ✅ | Native login |
| `api('/api/auth/verify-email')` | `POST /api/auth/verify-email` | ✅ | Email verification |
| `api('/api/auth/resend-verification')` | `POST /api/auth/resend-verification` | ✅ | Resend code |
| `api('/api/auth/request-password-reset')` | `POST /api/auth/request-password-reset` | ✅ | Password reset request |
| `api('/api/auth/reset-password')` | `POST /api/auth/reset-password` | ✅ | Password reset |
| `api('/api/auth/account', DELETE)` | `DELETE /api/auth/account` | ✅ | Account deletion |
| `GET /oauth/client-metadata.json` | `GET /oauth/client-metadata.json` | ✅ | OAuth metadata (Cloudflare 1010 is infra, not code) |

## 2. Feed

| Frontend call | Backend route | Status | Notes |
|---|---|---|---|
| `feedApi.combined()` → `GET /api/feed/combined?ids=&cursor=&phase=&since=&sort=&author=&source_categories=` | `GET /api/feed/combined` → `feed::get_feed` | ✅ | Alias added 2026-08-17 |
| `feedApi.discover()` → `GET /api/discover` | `GET /api/discover` → `feed::get_feed` | ✅ | Alias added 2026-08-17 |
| `feedApi.search()` → `GET /api/feed/search?q=` | `GET /api/feed/search` | ✅ | |
| `feedApi.sources()` → `GET /api/feed/sources?sources=` | `GET /api/feed/sources` | ✅ | |
| `feedApi.reply()` → `POST /api/feed/comments` | `POST /api/feed/comments` | ✅ | Body `{uri, text, parent_id}` |
| `feedApi.comments()` → `GET /api/feed/comments?uri=` | `GET /api/feed/comments` | ✅ | |
| `feedApi.searchPeople()` → Bluesky public API + local | external `public.api.bsky.app` | ✅ | Mastodon branch removed 2026-08-17 |
| `feedApi.searchHashtags()` → `GET /api/feed/sources?sources=hashtag:` | `GET /api/feed/sources` | ✅ | Mastodon branch removed 2026-08-17 |
| `feedApi.searchFeeds()` → Bluesky public API + `GET /api/feed/search` | external + `GET /api/feed/search` | ✅ | |
| `api('/api/feed/follows')` | `GET /api/feed/follows` → `feed::get_follows` | ✅ | Returns `{follows:[...]}` |
| `friendsApi.mutual()` → `GET /api/friends` | `GET /api/friends` → `feed::get_friends` | ✅ | `FriendEntry[]`; `avatar_url`≈`avatar` tolerated |
| `api('/api/feed/like', POST)` | `POST /api/feed/like` | ✅ | |
| `api('/api/feed/like/delete', DELETE)` | `DELETE /api/feed/like/delete` | ✅ | |
| `api('/api/feed/repost', POST)` | `POST /api/feed/repost` | ✅ | |
| `api('/api/feed/react', POST)` | `POST /api/feed/react` | ✅ | Dead feature — verify `{uri, cid, emoji}` contract or remove |
| `api('/api/feed/post', POST)` | `POST /api/feed/post` | ✅ | Composer target |
| `api('/api/feed/post', DELETE)` | `DELETE /api/feed/post` | ✅ | |
| `api('/api/feed/sources', POST/DELETE)` | `POST/DELETE /api/feed/sources` | ✅ | Add/remove source |

## 3. Profile

| Frontend call | Backend route | Status | Notes |
|---|---|---|---|
| `profileApi.me()` → `GET /api/profile/me` | `GET /api/profile/me` | ✅ | |
| `profileApi.update()` → `PUT /api/profile/me` | `PUT /api/profile/me` | ✅ | Body `UpdateProfileRequest` |
| `profileApi.get()` → `GET /api/profile/{handle}` | `GET /api/profile/{handle}` | ✅ | |
| `profileApi.feed()` → `GET /api/profile/{handle}/feed?limit=&offset=&source=&date_from=&date_to=` | `GET /api/profile/{handle}/feed` | ✅ | |
| `profileApi.follow()` → `POST /api/profile/{handle}/follow` | `POST /api/profile/{handle}/follow` | ✅ | |
| `profileApi.unfollow()` → `POST /api/profile/{handle}/unfollow` | ❌ backend has `DELETE /api/profile/{handle}/follow` | 🔧 | **Rename to DELETE** or add POST alias |
| `profileApi.relationships()` → `GET /api/profile/relationships?usernames=` | ❌ no route | ❌ | **Add route** or remove call |
| `profileApi.wall()` → `GET /api/profile/{handle}/wall` | `GET /api/profile/{handle}/wall` | ✅ | |
| `profileApi.postWall()` → `POST /api/profile/{handle}/wall` | `POST /api/profile/{handle}/wall` | ✅ | |
| `profileApi.following()` → `GET /api/profile/{handle}/following` | `GET /api/profile/{handle}/following` | ✅ | |
| `profileApi.friends()` → `GET /api/profile/{handle}/friends` | ❌ no route (backend has `/following`, `/followers`) | ❌ | **Add route** or remove call |
| `profileApi.uploadAvatar()` → `POST /api/profile/me/avatar` | ❌ no route | ❌ | **Add route** (multipart) or fold into PUT /api/profile/me |
| `profileApi.uploadHeader()` → `POST /api/profile/me/header` | ❌ no route | ❌ | **Add route** (multipart) or fold into PUT /api/profile/me |
| `api('/api/profile/{handle}/comments', GET/POST)` | `GET/POST /api/profile/{handle}/comments` | ✅ | |
| `api('/api/profile/{handle}/comments/{id}', DELETE)` | `DELETE /api/profile/{handle}/comments/{comment_id}` | ✅ | |
| `api('/api/profile/{handle}/wall/{id}', DELETE)` | `DELETE /api/profile/{handle}/wall/{wall_id}` | ✅ | |
| `api('/api/profile/{handle}/wall/{id}/promote', POST)` | `POST /api/profile/{handle}/wall/{wall_id}/promote` | ✅ | |

## 4. Accounts

| Frontend call | Backend route | Status | Notes |
|---|---|---|---|
| `accountApi.list()` → `GET /api/accounts` | ❌ backend has only `GET /api/accounts/me` | ❌ | **Add `GET /api/accounts`** returning `LinkedAccount[]` (salvage tag `salvage/converge-2fcef7-api-gaps` has a draft) |
| `accountApi.unlink()` → `DELETE /api/accounts/{id}` | ❌ backend has `DELETE /api/accounts/link/bluesky` | 🔧 | **Rename** to `/api/accounts/link/bluesky` or add route |
| `accountApi.deleteAccount()` → `POST /api/account/delete` | ❌ backend has `DELETE /api/auth/account` | 🔧 | **Rename** to `DELETE /api/auth/account` |
| `accountApi.restoreAccount()` → `POST /api/account/restore` | ❌ no route | ❌ | **Add route** or remove call |
| `accountApi.exportData()` → `GET /api/account/export` | ❌ backend has `GET /api/accounts/export` | 🔧 | **Rename** to `/api/accounts/export` |
| `api('/api/accounts/password', PATCH)` | `PATCH /api/accounts/password` | ✅ | |

## 5. Import / Vault

| Frontend call | Backend route | Status | Notes |
|---|---|---|---|
| `importApi.upload()` → `POST /api/import` | ❌ backend has `POST /api/import/upload` | 🔧 | **Rename** to `/api/import/upload` |
| `importApi.facebookUpload()` → `POST /api/import/facebook` | ❌ no route | 🔧 | **Rename** to `/api/import/upload` (unified parser) |
| `importApi.instagramUpload()` → `POST /api/import/instagram` | ❌ no route | 🔧 | **Rename** to `/api/import/upload` |
| `importApi.googleUpload()` → `POST /api/import/google` | ❌ no route | 🔧 | **Rename** to `/api/import/upload` or remove |
| `importApi.stream()` → `POST /api/import/stream` | ❌ no route | ❌ | **Add route** or use `/api/import/upload` + SSE progress |
| `importApi.socialGraph()` → `GET /api/import/{sessionId}/social-graph` | ❌ no route (backend has `/api/social-graph/matches`) | 🔧 | **Rename** to `/api/social-graph/matches?session=` or add route |
| `vaultApi.list()` → `GET /api/vault?limit=&offset=` | `GET /api/vault` | ✅ | |
| `vaultApi.detail()` → `GET /api/vault/media/{id}` | ❌ no route (backend has `GET /api/blobs/{cid}`) | 🔧 | **Rename** to `/api/blobs/{cid}` |
| `api('/api/import/sessions')` | `GET /api/import/sessions` | ✅ | |
| `api('/api/import/progress/{id}')` | `GET /api/import/progress/{session_id}` | ✅ | SSE progress |

## 6. Social Graph

| Frontend call | Backend route | Status | Notes |
|---|---|---|---|
| `followApi.follow()` → `POST /api/social-graph/follow` | `POST /api/social-graph/follow` | ✅ | |
| `followApi.followAll()` → `POST /api/social-graph/follow-all` | `POST /api/social-graph/follow-all` | ✅ | |
| `api('/api/social-graph/matches')` | `GET /api/social-graph/matches` | ✅ | |

## 7. Media

| Frontend call | Backend route | Status | Notes |
|---|---|---|---|
| `api('/api/media')` | `GET /api/media` | ✅ | Merged live + imported media |
| `api('/api/media/upload', POST)` | `POST /api/media/upload` | ✅ | Multipart → CID |

## 8. Events

| Frontend call | Backend route | Status | Notes |
|---|---|---|---|
| `eventsApi.list()` → `GET /api/events?status=&limit=&offset=` | `GET /api/events` | ✅ | |
| `eventsApi.discover()` → `GET /api/events/discover` | ❌ no route | ❌ | **Add route** or remove call |
| `eventsApi.myRsvps()` → `GET /api/events/my-rsvps` | ❌ no route | ❌ | **Add route** or remove call |
| `eventsApi.rsvp()` → `POST /api/events/{id}/rsvp` | `POST /api/events/{uri}/rsvp` | ✅ | |
| `eventsApi.deleteRsvp()` → `DELETE /api/events/{id}/rsvp` | `DELETE /api/events/{uri}/rsvp` | ✅ | |
| `eventsApi.addReaction()` → `POST /api/events/{id}/reaction` | ❌ no route | ❌ | **Add route** or remove call |
| `eventsApi.removeReaction()` → `DELETE /api/events/{id}/reaction` | ❌ no route | ❌ | **Add route** or remove call |
| `eventsApi.listComments()` → `GET /api/events/{id}/comments` | ❌ no route | ❌ | **Add route** or remove call |
| `eventsApi.postComment()` → `POST /api/events/{id}/comments` | ❌ no route | ❌ | **Add route** or remove call |
| `eventsApi.deleteComment()` → `DELETE /api/events/{id}/comments/{cid}` | ❌ no route | ❌ | **Add route** or remove call |
| `api('/api/events', POST)` | `POST /api/events` | ✅ | Create event |
| `api('/api/events/{uri}', GET)` | `GET /api/events/{uri}` | ✅ | Event detail |

## 9. Exchange (Marketplace)

| Frontend call | Backend route | Status | Notes |
|---|---|---|---|
| `exchangeApi.listListings()` → `GET /api/exchange/listings?` | `GET /api/exchange/listings` | ✅ | |
| `exchangeApi.createListing()` → `POST /api/exchange/listings` | `POST /api/exchange/listings` | ✅ | |
| `exchangeApi.getListing()` → `GET /api/exchange/listings/{id}` | `GET /api/exchange/listings/{uri}` | ✅ | |
| `exchangeApi.updateStatus()` → `PUT /api/exchange/listings/{id}` | `PATCH /api/exchange/listings/{uri}` | 🔧 | **Change method to PATCH** |
| `exchangeApi.deleteListing()` → `DELETE /api/exchange/listings/{id}` | `DELETE /api/exchange/listings/{uri}` | ✅ | |
| `exchangeApi.sendMessage()` → `POST /api/exchange/listings/{id}/messages` | ❌ no route | ❌ | **Add route** or remove call |
| `exchangeApi.listMessages()` → `GET /api/exchange/listings/{id}/messages` | ❌ no route | ❌ | **Add route** or remove call |
| `exchangeApi.listInbox()` → `GET /api/exchange/messages/inbox` | ❌ no route | ❌ | **Add route** or remove call |
| `api('/api/exchange/categories')` | `GET /api/exchange/categories` | ✅ | |

## 10. Games

| Frontend call | Backend route | Status | Notes |
|---|---|---|---|
| `api('/api/games')` | `GET /api/games` | ✅ | No frontend screen yet (FR-18) |
| `api('/api/games/categories')` | `GET /api/games/categories` | ✅ | |

## 11. Chat

| Frontend call | Backend route | Status | Notes |
|---|---|---|---|
| `chatApi.conversations()` → `GET /api/chat/conversations` | ❌ backend has `GET /api/chat/convos` | 🔧 | **Rewrite `apiChat.ts`** to `/api/chat/convos`; adapt shape (Bluesky XRPC vs own-DB `Conversation[]`) |
| `chatApi.messages()` → `GET /api/chat/conversations/{id}/messages` | `GET /api/chat/convos/{id}/messages` | 🔧 | Same rewrite |
| `chatApi.sendMessage()` → `POST /api/chat/conversations/{id}/messages` | `POST /api/chat/convos/{id}/messages` | 🔧 | Same rewrite |
| `chatApi.startConversation()` → `POST /api/chat/conversations` | `POST /api/chat/convos` | 🔧 | Same rewrite |
| `api('/api/chat/convos/{id}/read', POST)` | `POST /api/chat/convos/{id}/read` | ✅ | |
| `api('/api/chat/convos/{id}/mute', POST)` | `POST /api/chat/convos/{id}/mute` | ✅ | |
| `api('/api/chat/convos/{id}/unmute', POST)` | `POST /api/chat/convos/{id}/unmute` | ✅ | |
| `api('/api/chat/convos/{id}/leave', POST)` | `POST /api/chat/convos/{id}/leave` | ✅ | |

## 12. Groups (Spaces)

| Frontend call | Backend route | Status | Notes |
|---|---|---|---|
| `ForumsScreen` → `GET /api/chat/spaces?mine=&limit=` | `GET /api/chat/spaces` | ✅ | Rewritten 2026-08-17 against real backend |
| `ForumsScreen` → `POST /api/chat/spaces` | `POST /api/chat/spaces` | ✅ | Create space |
| `ForumsScreen` → `GET /api/chat/spaces/{uri}/rooms` | `GET /api/chat/spaces/{uri}/rooms` | ✅ | |
| `ForumsScreen` → `POST /api/chat/spaces/{uri}/rooms` | `POST /api/chat/spaces/{uri}/rooms` | ✅ | |
| `ForumsScreen` → `GET /api/chat/rooms/{uri}/messages` | `GET /api/chat/rooms/{uri}/messages` | ✅ | |
| `ForumsScreen` → `POST /api/chat/rooms/{uri}/messages` | `POST /api/chat/rooms/{uri}/messages` | ✅ | |
| `ForumsScreen` → `POST /api/chat/spaces/{uri}/join` | `POST /api/chat/spaces/{uri}/join` | ✅ | |
| `api('/api/chat/spaces/{uri}', GET/PATCH/DELETE)` | `GET/PATCH/DELETE /api/chat/spaces/{uri}` | ✅ | |
| `api('/api/chat/spaces/{uri}/members', GET/DELETE)` | `GET/DELETE /api/chat/spaces/{uri}/members` | ✅ | |
| `api('/api/chat/spaces/{uri}/members/{did}', PATCH)` | `PATCH /api/chat/spaces/{uri}/members/{did}` | ✅ | |
| `api('/api/chat/rooms/{uri}', PATCH/DELETE)` | `PATCH/DELETE /api/chat/rooms/{uri}` | ✅ | |
| `api('/api/chat/messages/{uri}', PATCH/DELETE)` | `PATCH/DELETE /api/chat/messages/{uri}` | ✅ | |

## 13. Notifications

| Frontend call | Backend route | Status | Notes |
|---|---|---|---|
| `api('/api/notifications')` | `GET /api/notifications` | ✅ | |
| `api('/api/notifications/unread-count')` | `GET /api/notifications/unread-count` | ✅ | |
| `api('/api/notifications/{id}/read', POST)` | `POST /api/notifications/{id}/read` | ✅ | |
| `api('/api/notifications/read-all', POST)` | `POST /api/notifications/read-all` | ✅ | |
| `api('/api/notifications/stream')` | `GET /api/notifications/stream` | ✅ | SSE |

## 14. Mutes

| Frontend call | Backend route | Status | Notes |
|---|---|---|---|
| `muteApi.mute()` → `POST /api/mute` | ❌ backend has `POST /api/mutes` | 🔧 | **Rename** to `/api/mutes` |
| `muteApi.unmute()` → `POST /api/unmute` | ❌ backend has `DELETE /api/mutes/{did}` | 🔧 | **Change method + path** |
| `muteApi.list()` → `GET /api/muted` | ❌ backend has `GET /api/mutes` | 🔧 | **Rename** to `/api/mutes` |

## 15. Settings

| Frontend call | Backend route | Status | Notes |
|---|---|---|---|
| `api('/api/settings')` | `GET /api/settings` | ✅ | |
| `api('/api/settings/appearance', PATCH)` | `PATCH /api/settings/appearance` | ✅ | |

## 16. Search

| Frontend call | Backend route | Status | Notes |
|---|---|---|---|
| `api('/api/search')` | `GET /api/search` | ✅ | Cross-lexicon search |

---

## Open Contract Items (needs decision)

| # | Item | Options |
|---|---|---|
| 1 | `/api/accounts` list | Add backend route (salvage tag has draft) vs simplify frontend to `/api/accounts/me` |
| 2 | `/api/subscriptions` standalone | Add backend wrapper over `/api/feed/sources` vs rewrite frontend to feed sources |
| 3 | Chat model | Rewrite `apiChat.ts` to Bluesky XRPC convos (recommended — backend is canonical) vs add own-DB conversations backend |
| 4 | RSS | Deferred to Phase 2 per design docs — frontend client removed 2026-08-17; backend draft in salvage tag |
| 5 | Events reactions/comments | Add backend routes vs remove frontend calls (events screen currently partial) |
| 6 | Exchange messaging | Add backend routes vs remove frontend calls |

## Verification Procedure

After any contract change:
1. `cargo build` in `bytescape-server/` — must compile
2. `npm run build` in `bytescape-frontend/` — must compile
3. Probe every touched endpoint: `curl -sk https://test.bytescape.social{path}` → 200 or 401, never 404
4. Update this file before merging the change

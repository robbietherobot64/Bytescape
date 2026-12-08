# Bytescape — API Contracts

**Date:** 2026-05-28

## Base URL

- **Development:** `http://localhost:8080`
- **Production:** `https://bytescape.social`

## Authentication

All endpoints except auth routes require `Authorization: Bearer <JWT>` header. JWT is returned from `POST /api/auth/signup`, `POST /api/auth/login`, or `POST /api/auth/google`.

### JWT Claims
- `sub` — User UUID
- `username` — Username
- `iat` — Issued at (unix timestamp)
- `exp` — Expiry (30 days from iat)

### Error Format
```json
{ "error": "error_code", "message": "Human-readable message" }
```

Error codes: `auth_error`, `not_found`, `bad_request`, `conflict`, `forbidden`, `internal_error`

---

## Auth

### POST /api/auth/signup — Create account
**Request:**
```json
{
  "username": "alice",
  "email": "alice@example.com",
  "password": "hunter2",
  "public_key": "abcdef0123456789... (64 hex chars)"
}
```
**Response (200):**
```json
{
  "token": "eyJhbGci...",
  "user_id": "uuid",
  "username": "alice",
  "actor_url": "https://bytescape.social/@alice"
}
```
**Errors:** 409 (username/email taken), 400 (validation)

---

### POST /api/auth/login — Authenticate
**Request:**
```json
{
  "email": "alice@example.com",
  "password": "hunter2"
}
```
**Response (200):** Same as signup response. **Errors:** 401 (invalid credentials)

---

### POST /api/auth/google — Google OAuth sign-in/sign-up
**Request:**
```json
{
  "id_token": "google-jwt-token"
}
```
**Response (200):**
```json
{
  "token": "eyJhbGci...",
  "user_id": "uuid",
  "username": "alice",
  "actor_url": "https://bytescape.social/@alice",
  "is_new_user": false
}
```

---

### DELETE /api/account — Delete account (cascading)
**Headers:** `Authorization: Bearer <token>`
**Response (200):** `{ "ok": true, "message": "Account deleted" }`

---

## Profile

### GET /api/profile/me — Own profile
**Headers:** Auth required
**Response (200):** Full profile with widget_layout, widget_themes, all fields

### PUT /api/profile/me — Update profile
**Headers:** Auth required
**Request body:** Partial profile fields (display_name, bio, theme, location, website, pronouns, relationship_status, birthday, occupation, interests[], widget_layout, widget_themes)

### GET /api/profile/{username} — Public profile
**Response (200):** Public fields (no email, password_hash)

### GET /api/profile/{username}/feed — Profile posts
**Query params:** `cursor`, `limit`, `source`, `date_from`, `date_to`
**Response (200):** Paginated FeedResponse with user's posts

### POST /api/profile/{username}/follow — Follow user
### POST /api/profile/{username}/unfollow — Unfollow user

### GET|POST /api/profile/{username}/wall — Guestbook
**GET:** List wall posts. **POST:** `{ "content": "hello!" }`

### GET /api/profile/{username}/following — Following list
### GET /api/profile/{username}/friends — Mutual follows
### GET /api/profile/relationships — All relationships (following/followers/friends)

### POST /api/profile/me/avatar — Upload avatar (multipart)
### POST /api/profile/me/header — Upload header image (multipart)

---

## Feed

### GET /api/feed — Aggregated feed
**Query params:** `cursor`, `limit` (default 20)
**Response (200):**
```json
{
  "items": [{ "id": "...", "source": "bluesky", "author": { "handle": "...", "display_name": "...", "avatar": "..." }, "content": "...", "likes_count": 5, "reaction_counts": { "👍": 3 }, "user_reaction": "👍", ... }],
  "cursor": "next-page-token",
  "has_more": true
}
```

### GET /api/feed/bluesky — Bluesky home timeline
### GET /api/feed/mastodon — Mastodon home timeline
### GET /api/feed/hashtag?tag=X — Search hashtag across platforms
### GET /api/feed/search?q=X — Search across platforms
### GET /api/feed/interests — Interest-based feed
### GET /api/feed/combined — Combined feed from all sources
### GET /api/discover — Trending/discover content
### POST /api/feed/reaction — React to a post
**Request:** `{ "post_id": "...", "emoji": "👍", "source": "bluesky" }`

---

## Posts

### POST /api/posts/create — Create post
**Request:**
```json
{
  "content": "Hello world!",
  "visibility": "public",
  "platforms": ["bluesky", "mastodon"],
  "media_urls": ["http://..."]
}
```
**Response (200):** Post created with cross-post results

### POST /api/media/upload — Upload media (multipart, max 100MB)
### DELETE /api/posts/{id} — Delete post

---

## Accounts

### GET /api/accounts — List linked accounts
### POST /api/accounts/link — Link external account
**Request:** `{ "platform": "bluesky", "identifier": "handle.bsky.social", "app_password": "xxxx-xxxx-xxxx-xxxx" }`
**Response (200):** Account linked

### DELETE /api/accounts/{id} — Unlink account
### GET /api/accounts/stats — Cross-platform stats
### GET /api/friends — Mutual friends across platforms

---

## Subscriptions

### GET /api/subscriptions — List subscriptions
### POST /api/subscriptions — Create subscription
**Request:** `{ "category": "tech", "value": "rust", "source": "hashtag" }`

### POST /api/subscriptions/bootstrap — Create from interest IDs
**Request:** `{ "interest_ids": ["1", "2", "3"] }`

### PATCH /api/subscriptions/{id} — Update status
### DELETE /api/subscriptions/{id}

---

## Events

### GET /api/events — List events
**Query params:** `status` (upcoming/past), `limit`, `offset`, `q`, `date_from`, `date_to`, `location`

### POST /api/events — Create event
**Request:** `{ "name": "...", "content": "...", "start_time": "...", "end_time": "...", "location": { "name": "...", "address": "...", "latitude": null, "longitude": null }, "picture_url": "..." }`

### GET /api/events/discover — Discover external events
### GET /api/events/my-rsvps — My RSVP'd events
### POST /api/events/{id}/rsvp — RSVP (body: `{ "status": "going" | "maybe" | "not_going" }`)
### DELETE /api/events/{id}/rsvp — Remove RSVP
### POST /api/events/{id}/reaction — React to event
### DELETE /api/events/{id}/reaction
### GET|POST|DELETE /api/events/{id}/comments

---

## RSS

### GET /api/rss/subscriptions — List RSS subs
### POST /api/rss/subscriptions — Add RSS sub (`{ "url": "https://..." }`)
### DELETE /api/rss/subscriptions/{id}
### GET /api/rss/feed — Aggregated RSS items
**Response:** `[{ "title": "...", "url": "...", "content": "...", "published_at": "...", "feed_title": "...", "feed_url": "..." }]`

---

## Chat

### GET /api/chat/conversations — List conversations
### POST /api/chat/conversations — Create conversation
**Request:** `{ "participant_did": "did:plc:..." }`

### GET /api/chat/conversations/{id}/messages — Get messages
### POST /api/chat/conversations/{id}/messages — Send message
**Request:** `{ "text": "Hello!" }`

### POST /api/chat/sync — Trigger Bluesky DM sync

---

## Forums

### GET /api/forums/communities — List communities
### POST /api/forums/communities — Create community
### POST /api/forums/communities/{slug}/topics — Create topic
### GET /api/forums/communities/{slug}/topics — List topics
### GET /api/forums/topics/{id} — Get topic with replies
### POST /api/forums/topics/{id}/reply — Reply to topic
### DELETE /api/forums/topics/{id} — Delete topic (own)

---

## Exchange

### GET /api/exchange/listings — List listings
**Query params:** `category`, `listing_type`, `q`, `status`

### POST /api/exchange/listings — Create listing
### GET /api/exchange/listings/{id} — Get listing
### PUT /api/exchange/listings/{id} — Update listing
### DELETE /api/exchange/listings/{id} — Delete listing
### POST /api/exchange/listings/{id}/message — Send DM about listing
### GET /api/exchange/listings/{id}/messages — Get DMs for listing
### POST /api/exchange/listings/{id}/accept — Accept offer

---

## OAuth

### GET /api/auth/bluesky/authorize — Start Bluesky OAuth
**Headers:** Auth required
**Response (200):** `{ "url": "https://bsky.social/..." }`

### GET /api/auth/bluesky/callback — Bluesky OAuth callback
**Query params:** `iss`, `code`, `state`

### GET /api/oauth/bluesky/check — Check Bluesky linking
**Headers:** Auth required
**Response (200):** `{ "linked": true, "handle": "alice.bsky.social" }`

### GET /api/auth/mastodon/app — Register Mastodon app
**Query params:** `instance`
### GET /api/auth/mastodon/authorize — Start Mastodon OAuth
**Query params:** `instance`
### GET /api/auth/mastodon/callback — Mastodon OAuth callback
### GET /api/oauth/mastodon/check — Check Mastodon linking

### POST /api/auth/fediverse/authorize — Start fediverse OAuth
**Request:** `{ "instance": "mastodon.social", "platform": "mastodon" }`

### GET /oauth/client-metadata.json — AT Protocol OAuth client metadata

---

## ActivityPub

### GET /@{username} — Actor profile (JSON-LD)
**Response:** ActivityPub Actor document

### POST /@{username}/inbox — Receive Activity
**Body:** ActivityPub activity (JSON-LD)
**Headers:** HTTP Signature required

### GET /@{username}/outbox — Paginated outbox
**Response:** `OrderedCollectionPage` of activities

### GET /@{username}/followers — Followers collection
### GET /@{username}/following — Following collection
### GET /.well-known/webfinger — Resource discovery
**Query params:** `resource=acct:alice@bytescape.social`

---

## Identity

### GET /api/identity/did — DID document
**Response:** the account's stored DID Document (JSON-LD) — `id` is the minted
`did:plc` (pre-existing `did:web` rows keep resolving), `alsoKnownAs`
`at://{user}.{domain}`. 404 if the account has no AT identity.

---

## Vault

### GET /api/vault — List media
### POST /api/vault/upload — Upload media (multipart)
### DELETE /api/vault/{id} — Delete media

---

## Matrix

### GET /.well-known/matrix/client — Homeserver discovery
### POST /_matrix/{version}/login — Matrix login
### GET /_matrix/{version}/account/whoami — Whoami
### POST /_matrix/{version}/createRoom — Create room
### POST /_matrix/{version}/rooms/{roomId}/join — Join room
### POST /_matrix/{version}/rooms/{roomId}/invite — Invite to room
### GET /_matrix/{version}/rooms/{roomId}/messages — Room messages
### PUT /_matrix/{version}/rooms/{roomId}/send/{eventType}/{txnId} — Send event
### GET /_matrix/{version}/sync — Sync state

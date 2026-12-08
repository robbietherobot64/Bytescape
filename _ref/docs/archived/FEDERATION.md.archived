# Bytescape Federation Guide

This document describes Bytescape's ActivityPub federation capabilities, policies, and known limitations. All statuses verified against actual code on 2026-07-02.

## Supported ActivityPub Features

### Server-to-Server (S2S) — Inbound

| Feature | Status | Spec Reference | Code Location |
|---------|--------|----------------|---------------|
| Follow (receive) | ✅ Working | W3C AP §7.1 | `activitypub/inbox.rs:25` |
| Accept (on Follow) | ✅ Working | W3C AP §7.6 | `activitypub/inbox.rs:55` |
| Create (receive Note) | ⚠️ Partial | W3C AP §7.1 | `activitypub/inbox.rs:101` — stores post but **does NOT extract media attachments** |
| Like (receive) | ❌ Stub | W3C AP §7.5 | `activitypub/inbox.rs:143` — logs only, no action taken |
| Announce (receive) | ❌ Stub | W3C AP §7.5 | `activitypub/inbox.rs:152` — logs only, no action taken |
| Undo (Follow) | ✅ Working | W3C AP §7.12 | `activitypub/inbox.rs:163` — removes follower |
| Undo (Like) | ❌ Stub | W3C AP §7.12 | `activitypub/inbox.rs:163` — falls through to no-op |
| Delete (receive) | ❌ Stub | W3C AP §7.4 | `activitypub/inbox.rs:186` — logs only, does NOT delete from database |
| Update (receive) | ❌ Not implemented | W3C AP §7.1 | No handler exists |
| Shared Inbox | ✅ Working | W3C AP §7.1.3 | `activitypub/inbox.rs:236` — routes to correct handler |

### Server-to-Server (S2S) — Outbound

| Feature | Status | Code Location |
|---------|--------|---------------|
| Follow activity | ✅ Working | `activitypub/outbox.rs:219` — builds, enqueues, stores locally |
| Accept activity | ✅ Working | `activitypub/inbox.rs:55` — builds, enqueues to sender's inbox |
| Create activity | ✅ Working | `activitypub/outbox.rs:148` — stores post, builds Create(Note), enqueues to ALL follower inboxes |
| Delete activity | ✅ Working | `activitypub/outbox.rs:202` — builds Delete(Tombstone), enqueues to all follower inboxes |
| Undo (Follow) | ✅ Working | `activitypub/outbox.rs:237` — builds Undo, enqueues, removes local follow |
| Undo (Like) | ❌ Stub | `activitypub/outbox.rs:256` — logs only |
| Like activity | ❌ Stub | `activitypub/outbox.rs:270` — logs only |
| Announce activity | ❌ Stub | `activitypub/outbox.rs:270` — logs only |
| Update activity | ❌ Stub | `activitypub/outbox.rs:270` — logs only |
| HTTP Signatures | ✅ Working | `activitypub/signatures.rs` — Ed25519 signing of all outbound deliveries |
| Delivery Queue | ✅ Working | `activitypub/delivery.rs` — polls every 30s, retries with exponential backoff |

### Client-to-Server (C2S)

| Feature | Status | Notes |
|---------|--------|-------|
| Outbox GET | ✅ Working | Returns paginated OrderedCollection with Create(Note) activities |
| Outbox POST Create | ✅ Working | JWT auth, stores post, federates to followers, cross-posts to linked platforms |
| Outbox POST Delete | ✅ Working | Federates Delete to follower inboxes, cross-post deletion to linked platforms |
| Outbox POST Follow | ✅ Working | Sends Follow activity, stores in follows table |
| Outbox POST Undo | ⚠️ Partial | Undo(Follow) works, others are stubs |

## Cross-Platform Integration

### Bluesky (AT Protocol)

| Feature | Status | Notes |
|---------|--------|-------|
| OAuth linking | ✅ Working | Full OAuth flow with token refresh |
| Post creation | ✅ Working | Creates AT Protocol posts with media |
| Post deletion | ✅ Working | `com.atproto.repo.deleteRecord` |
| Follow/unfollow | ✅ Working | Resolves handle to DID, follows via PDS |
| Like | ✅ Working | Creates like via PDS |
| Reply | ✅ Working | Fetches AT-URI and CID, creates reply |
| Feed fetching | ✅ Working | Fetches author feed, caches in cached_posts |
| Cross-post storage | ✅ Code exists | `CrossPostRow::create` called after successful post |

### Mastodon

| Feature | Status | Notes |
|---------|--------|-------|
| OAuth linking | ⚠️ Partial | Works on instances that allow third-party apps. mastodon.social blocks this. |
| Post creation | ✅ Working | Posts with media via multipart upload (📷 placeholder for media-only) |
| Post deletion | ✅ Working | `DELETE /api/v1/statuses/{id}` |
| Follow/unfollow | ✅ Working | Searches account, follows via API |
| Like | ✅ Working | Favourites status via API |
| Reply | ✅ Working | Creates status in reply to |
| Feed fetching | ✅ Working | Fetches home timeline, caches in cached_posts |
| Cross-post storage | ✅ Code exists | `CrossPostRow::create` called after successful post |

### Lemmy

| Feature | Status | Notes |
|---------|--------|-------|
| JWT auth | ✅ Working | Username/password login |
| Post creation | ✅ Working | Creates post in community |
| Post deletion | ✅ Working | `post/delete` endpoint |
| Community follow | ✅ Working | `community/follow` endpoint |
| Comment | ✅ Working | Creates comment with parent |
| Vote | ✅ Working | `comment/like` with score ±1 |

## Cross-Post Persistence

| Feature | Status | Notes |
|---------|--------|-------|
| Cross-posts table | ✅ Schema exists | Migrations 036/037 applied |
| CrossPostRow CRUD | ✅ Code exists | create, find_by_post, delete_by_post |
| Storage on post | ⚠️ Code exists | Called in create_post_handler, but **table is currently empty** (0 entries) |
| Storage on repost | ⚠️ Code exists | Called in repost handler |
| Delete federation | ✅ Code exists | Reads cross_posts to know what to delete on external platforms |

## Follow-Status Pipeline

| Component | Status | Notes |
|-----------|--------|-------|
| `enrich_with_follow_status` | ⚠️ Partial | Queries external APIs (Mastodon relationships, Bluesky follows, Lemmy community). Does NOT check local follows table. Causes 1-2s lag on initial load. |
| `feed_follow_status` | ⚠️ Partial | Checks local follows table, but only matches by actor URL format. Mastodon/Bluesky follows are NOT stored locally by `feed_follow`. |
| `feed_follow` | ⚠️ Partial | Calls external API but does NOT store result in local follows table (except Bytescape local follows). |
| `profile.follow_user` | ✅ Working | Stores in follows table, enqueues AP Follow for remote users. |

## Federation Policies

### Auto-accept Follows

Bytescape automatically accepts all incoming Follow requests. There is no approval queue.

### Post Visibility

- **public**: Federated to all followers via their inboxes
- **followers**: Not federated (local only)
- **friends**: Not federated (local only)

### Delivery Queue

Activities are delivered asynchronously via a background worker that:
- Polls the delivery queue every 30 seconds
- Signs requests with Ed25519 HTTP Signatures
- Retries failed deliveries with exponential backoff (up to 1 hour)
- Marks deliveries as failed after max retries

## Discovery

- **WebFinger**: `https://{domain}/.well-known/webfinger?resource=acct:{username}@{domain}`
- **NodeInfo**: `https://{domain}/.well-known/nodeinfo` → `https://{domain}/nodeinfo/2.0`
- **Actor**: `https://{domain}/@{username}`

## Known Limitations

### Critical (blocks real-world use)

1. **Like/Announce inbound are stubs** — receiving a Like from Mastodon/Bluesky does nothing. No favourite count tracking.
2. **Delete inbound is a stub** — receiving a Delete from remote does NOT remove the post from database.
3. **Media not included in outbound Notes** — `note_content_to_ap_object` does not include attachments. Images posted to Bytescape don't federate with media.
4. **No Like/Announce delivery** — outgoing likes and boosts are stubs. Clicking ❤️ on a remote post does NOT send a Like to the source server.
5. **follows table empty for external platforms** — `feed_follow` doesn't store Mastodon/Bluesky/Lemmy follows locally, causing follow-status lag and wrong button states.
6. **cross_posts table empty** — code exists but nothing is being stored (likely because posting to external platforms was failing before recent fixes).

### Moderate

7. **Mastodon instance blocks app registration** — mastodon.social and some other instances reject third-party OAuth apps. User must use a different instance.
8. **No actor migration** (FEP-7628)
9. **No portable objects** (FEP-ef61)
10. **No privacy circle federation** (FEP-7502/750e)
11. **No relay support**
12. **In-reply-to handling is limited** — no Mastodon-compatible threading
13. **Update activity not implemented** — profile changes don't federate

### Minor

14. **Follow-status queries external APIs on every feed load** — causes 1-2s lag before correct button state appears.
15. **No Undo(Like) outbound** — can't unfederate a like.
16. **No Undo(Announce) outbound** — can't unboost a post on remote.

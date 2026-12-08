# Class Project: Authoritative Identity in Bytescape

## Problem Statement

Bytescape is a dual-protocol social platform that speaks both AT Protocol (Bluesky) and ActivityPub (Mastodon/fediverse) simultaneously. Each user has a Bytescape-native identity on both protocols:
- AT Protocol: `did:web:lovingisliving.bytescape.social` (their own PDS)
- ActivityPub: `@lovingisliving@bytescape.social` (their own AP actor)

Users can also **link** external accounts (Bluesky, Mastodon) via OAuth. Currently, posting goes through the Bytescape PDS AND cross-posts to linked accounts. But there's no concept of "this is my primary identity" — all linked accounts are treated as equal cross-post targets.

**The goal:** Let users choose which account is their "authoritative" posting identity per protocol. For example:
- "I want to post as my Bluesky account, not my Bytescape PDS account"
- "I want to post as my Mastodon account, not my Bytescape AP actor"
- Or: "I want to keep posting as my Bytescape identity everywhere"

---

## Current Architecture: How a Post Flows

### The posting pipeline (`bytescape-server/src/api/posts/create.rs`)

```
User submits post (frontend)
        │
        ▼
POST /api/posts/create
        │
        ▼
[1] Create local `posts` row in DB (always — independent of PDS)
        │
        ▼
[2] Load `posting_identities` for user (NEW — Sprint 9)
        │
        ├──── AT Protocol path (if "bluesky" in platforms)
        │       │
        │       ├─ identity_type='bytescape' → PDS write path
        │       │       │
        │       │       ▼
        │       │   create_record_internal()
        │       │       │
        │       │       ▼
        │       │   PDS MST commit → firehose emit
        │       │       │
        │       │       ▼
        │       │   AP bridge (pds/ap_bridge.rs)
        │       │       │
        │       │       ▼
        │       │   Enqueue Create activity to AP follower inboxes
        │       │
        │       └─ identity_type='linked' → post to external PDS via OAuth
        │               │
        │               ▼
        │           BlueskyApiClient::create_record()
        │           (posts to user's external Bluesky account)
        │
        ├──── AP delivery path (if public OR "mastodon" in platforms)
        │       │
        │       ├─ identity_type='bytescape' → direct AP delivery
        │       │       │
        │       │       ▼
        │       │   Enqueue Create to AP follower inboxes
        │       │   (using Bytescape actor URL)
        │       │
        │       └─ identity_type='linked' → skip AP delivery
        │               (external Mastodon federates on its own)
        │
        └──── Cross-post to linked accounts (Bluesky, Mastodon)
                    │
                    ▼
                Always cross-post regardless of identity type
                (post appears on Bytescape AND external platforms)
```

### Key files involved:

| File | Role | Lines of Interest |
|------|------|-------------------|
| `src/api/posts/create.rs` | Posting pipeline — handles create_post | Lines 42-535 |
| `src/api/posts/delete.rs` | Delete pipeline — handles delete_post | Lines 1-334 |
| `src/api/posts/repost.rs` | Repost pipeline — handles repost | Lines 1-337 |
| `src/pds/mod.rs` | PDS record CRUD — `create_record_internal()` | Line ~580 |
| `src/pds/ap_bridge.rs` | PDS→AP bridge — converts PDS records to AP activities | Lines 13-91 |
| `src/pds/firehose_emit.rs` | Firehose event emission | Lines 12-84 |
| `src/pds/firehose_consumer.rs` | Firehose consumer — indexes posts in AppView | Lines 10-68 |
| `src/api/accounts.rs` | Account management — link/unlink accounts | Lines 78-151 |
| `src/api/oauth.rs` | OAuth callbacks — Bluesky/Mastodon linking | Lines 146-480 |
| `src/api/settings.rs` | NEW — Settings API for posting identity | Full file |
| `src/db/posting_identities.rs` | NEW — PostingIdentityRow model | Full file |
| `src/activitypub/actor.rs` | AP actor JSON — serves actor profiles | Lines 58-208 |
| `src/activitypub/webfinger.rs` | WebFinger — resolves @user@domain | Lines 25+ |
| `src/api/feed/mod.rs` | Feed aggregation — reads posts from multiple sources | Lines 366, 848 |

---

## The Identity Model

### Tables involved:

```sql
-- Users (1 row per user)
users (id, username, email, ...)

-- AP Actors (1:1 with users, created at signup)
ap_actors (user_id, username, domain, public_key, ...)

-- PDS Accounts (1:1 with users, created at signup)
pds_accounts (did, handle, signing_key_private, signing_key_public, user_id, ...)
-- handle = username (e.g., "lovingisliving")
-- did = "did:web:lovingisliving.bytescape.social"

-- Linked Accounts (N per user — multiple Bluesky, Mastodon accounts)
linked_accounts (id, user_id, provider, external_id, access_token, refresh_token, dpop_private_key, ...)
-- provider = "bluesky" or "mastodon"
-- external_id = DID for Bluesky, acct@instance for Mastodon

-- Posting Identities (NEW — 2 rows per user: one per protocol)
posting_identities (user_id, protocol, identity_type, linked_account_id, ...)
-- protocol = 'atproto' or 'activitypub'
-- identity_type = 'bytescape' or 'linked'
-- linked_account_id = NULL if 'bytescape', UUID of linked_account if 'linked'
```

### Current state for user `lovingisliving`:

| Table | Key | Value |
|-------|-----|-------|
| `users` | username | `lovingisliving` |
| `pds_accounts` | did | `did:web:lovingisliving.bytescape.social` |
| `ap_actors` | domain | `bytescape.social` |
| `linked_accounts` | Bluesky | `did:plc:qqjfb22jzrhijwsuiqjqntdl` (external) |
| `posting_identities` | atproto | `identity_type='bytescape'` |
| `posting_identities` | activitypub | `identity_type='bytescape'` |

---

## What's Working

1. **PDS write works** — `create_record_internal()` creates a record in Bytescape's PDS, emits a firehose event, triggers the AP bridge
2. **AP bridge works** — logs show `PDS→AP bridge: enqueued Create for did:web:lovingisliving.bytescape.social`
3. **Cross-posting works** — posts appear on linked Bluesky/Mastodon accounts
4. **Settings API works** — `GET /api/settings/posting-identities` returns 2 rows, `POST /api/settings/posting-identity` switches identity
5. **Token validation works** — expired tokens get refreshed (Bluesky) or rejected (Mastodon)

## What's NOT Working (and why)

### Issue 1: Can't find `lovingisliving.bytescape.social` on Bluesky

**Why:** The PDS write creates a record in Bytescape's LOCAL PDS repo. For Bluesky users to see it, the **Bluesky relay** (`bsky.network`) needs to index Bytescape's PDS. The relay only indexes PDS instances it discovers via the network graph (follows, likes, etc.). Bytescape's PDS is not registered with the relay.

**What this means:** Bytescape's PDS content is invisible to Bluesky users. The firehose emit goes to Bytescape's local firehose (`pds_firehose_seq` table), not to the Bluesky relay. The relay would need to subscribe to Bytescape's PDS firehose endpoint (`wss://bytescape.social/xrpc/com.atproto.sync.subscribeRepos`).

**Question for discussion:** Should we register with the Bluesky relay? Or is Bytescape's PDS only meant for local use?

### Issue 2: `@korendian@bytescape.social` has no AP followers

**Why:** The AP bridge enqueues Create activities to follower inboxes, but there are 0 AP followers. The post goes to the delivery queue but nobody receives it.

**What this means:** AP federation works technically, but there's nobody to deliver to. To test, someone on another AP server (Mastodon, GoToSocial) would need to follow `@lovingisliving@bytescape.social`.

**Question for discussion:** How do we bootstrap AP followers? Should we test with a GoToSocial instance?

### Issue 3: What does "authoritative" actually change?

**Current behavior:** When `identity_type='bytescape'`:
- Post goes to Bytescape PDS → firehose → AP bridge → delivery (to 0 followers)
- Cross-post to linked Bluesky account (via OAuth)
- Cross-post to linked Mastodon account (via OAuth)

When `identity_type='linked'`:
- Post goes directly to external Bluesky PDS via OAuth (skips Bytescape PDS)
- Skip AP delivery (external Mastodon federates on its own)
- Cross-post to OTHER linked accounts (not the authoritative one)

**The problem:** With `identity_type='bytescape'`, the cross-post already sends the post to external Bluesky/Mastodon. The PDS write is redundant for external visibility — it only matters for Bytescape's own feed/index and for AP federation to Bytescape's own followers.

**Question for discussion:** Is the PDS write actually useful if cross-posting handles external platforms? What value does the Bytescape PDS add?

---

## The Core Architectural Question

Bytescape has three "identities" per user:
1. **Bytescape PDS identity** (`did:web:lovingisliving.bytescape.social`) — for AT Protocol
2. **Bytescape AP identity** (`@lovingisliving@bytescape.social`) — for ActivityPub
3. **External linked identities** (Bluesky DID, Mastodon acct) — cross-post targets

The "authoritative identity" concept asks: which of these is the user's PRIMARY identity for posting?

But the current architecture conflates several things:
- **Where the post is stored** (Bytescape PDS vs external PDS)
- **Who the post is attributed to** (Bytescape DID vs external DID)
- **Where the post is visible** (Bytescape feed, Bluesky, Mastodon, AP followers)
- **How the post gets delivered** (firehose, AP bridge, cross-post API calls)

**Questions for discussion:**
1. Should the Bytescape PDS always have a copy of every post (for feed/index purposes)?
2. Should the AP bridge always fire (for AP federation), regardless of identity type?
3. Is "authoritative identity" about attribution (who authored it) or delivery (where it goes)?
4. What should the user experience be when they switch identity?

---

## Files to Read Together

Start with these, in order:

1. **`src/api/posts/create.rs`** — the posting pipeline (535 lines). Read lines 60-300 to understand the full flow.

2. **`src/api/settings.rs`** — the new settings API (small, ~80 lines). Understand what the user can configure.

3. **`src/db/posting_identities.rs`** — the DB model (~60 lines). Understand the data structure.

4. **`src/pds/ap_bridge.rs`** — the PDS→AP bridge (91 lines). Understand how PDS records become AP activities.

5. **`src/api/accounts.rs`** — the unlink handler (lines 78-151). Understand what happens when a linked account is removed.

6. **`src/api/oauth.rs`** — the OAuth callbacks (lines 146-480). Understand how linked accounts are created and how posting identities are set at link time.

---

## Proposed Discussion Agenda

1. **What is the actual user-facing problem?** What does a user want when they say "I want to post as my Bluesky account"?

2. **Is the current architecture the right one?** Should Bytescape always be the source of truth (PDS-first), or should external identities be primary?

3. **What should change in the posting pipeline?** Given the answers above, what code changes are needed?

4. **What's the minimum viable change?** What's the smallest thing we can fix to make the identity model work consistently?

5. **What should we defer?** What's nice-to-have but not essential for the core identity model?

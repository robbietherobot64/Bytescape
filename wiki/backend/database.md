# Database Schema

Bytescape's database has two layers: **PDS tables** (AT Protocol infrastructure) and **AppView tables** (derived indexes + application data).

## Architecture

```
PDS Layer (source of truth)              AppView Layer (derived index)
─────────────────────────                ────────────────────────────

pds_accounts ──────────────────────────→ users (Bytescape-hosted users only)
                                         appview_did_handle (all DIDs in network)
pds_ipld_blocks                          appview_profiles (all profiles)
  │                                      appview_posts (all posts)
pds_indexed_records ───────────────────→ appview_likes (all likes)
  │                                      appview_follows (all follows)
  │                                      archive_posts (imported content)
  │                                      events, event_rsvps
  │                                      space_*, room_*, message_* (group chat)
  │
pds_firehose_seq ──────────────────────→ (consumed by firehose consumer)
  │
pds_repo_roots                           (used by PDS to load repos)
pds_consumer_offset                      (tracks consumer progress)
```

## PDS Tables

These tables implement the AT Protocol Personal Data Server. They store the signed repository data, firehose events, and derived record index.

### pds_accounts

Links Bytescape users to their AT Protocol identity.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `did` | TEXT | PK | `did:web:{handle}.bytescape.social` |
| `handle` | TEXT | UNIQUE | Username (e.g., `alice`) |
| `user_id` | UUID | UNIQUE, FK → users.id | Link to Bytescape account |
| `signing_key_private` | BYTEA | NOT NULL | secp256k1 private key (raw bytes) |
| `signing_key_public` | TEXT | NOT NULL | Multikey-encoded public key (`z`-prefixed base58btc) |
| `status` | TEXT | DEFAULT 'active' | `active`, `takendown`, `suspended`, `deleted`, `deactivated` |
| `created_at` | TIMESTAMPTZ | DEFAULT NOW() | |
| `updated_at` | TIMESTAMPTZ | DEFAULT NOW() | |

### pds_ipld_blocks

Content-addressed block store for MST nodes, commit objects, and records.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `cid` | TEXT | PK | CIDv1, dag-cbor codec (0x71), SHA-256 |
| `did` | TEXT | NOT NULL | Owner DID |
| `data` | BYTEA | NOT NULL | Raw block bytes (CBOR-encoded) |
| `rev` | TEXT | NOT NULL | TID revision when written |
| `created_at` | TIMESTAMPTZ | DEFAULT NOW() | |

### pds_repo_roots

One row per DID — tracks the current repo state.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `did` | TEXT | PK | Owner DID |
| `root_cid` | TEXT | NOT NULL | CID of current signed commit object |
| `data_cid` | TEXT | NOT NULL | CID of MST root (commit.data field) |
| `rev` | TEXT | NOT NULL | Current revision (TID) |
| `updated_at` | TIMESTAMPTZ | DEFAULT NOW() | |

### pds_firehose_seq

Firehose event log. Every PDS commit writes a row here.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `seq` | BIGSERIAL PK | | Auto-incrementing sequence number |
| `did` | TEXT | NOT NULL | Account DID |
| `commit_cid` | TEXT | NOT NULL | CID of the signed commit |
| `rev` | TEXT | NOT NULL | Commit revision (TID) |
| `since` | TEXT | | Previous revision (null for first commit) |
| `prev_data_cid` | TEXT | | Previous MST root CID (for inversion verification) |
| `ops` | JSONB | NOT NULL | `[{path, action, cid}]` — record operations |
| `blocks` | BYTEA | NOT NULL | CAR slice (diff blocks) |
| `time` | TIMESTAMPTZ | DEFAULT NOW() | |

### pds_indexed_records

Generic index of all PDS records. Populated by the firehose consumer.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `id` | BIGSERIAL PK | | |
| `did` | TEXT | NOT NULL | Owner DID |
| `collection` | TEXT | NOT NULL | NSID (e.g., `app.bsky.feed.post`) |
| `rkey` | TEXT | NOT NULL | Record key (TID or other) |
| `cid` | TEXT | NOT NULL | Record CID |
| `value_json` | JSONB | NOT NULL | Record content (CBOR → JSON) |
| `rev` | TEXT | NOT NULL | Revision when indexed |
| `indexed_at` | TIMESTAMPTZ | DEFAULT NOW() | |
| | | UNIQUE(did, collection, rkey) | |

### pds_consumer_offset

Single-row table tracking firehose consumer progress.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `id` | INT | PK, DEFAULT 1 | Always 1 (single-row) |
| `last_seq` | BIGINT | NOT NULL | Last processed sequence number |
| `updated_at` | TIMESTAMPTZ | DEFAULT NOW() | |

---

## AppView Tables — AT Protocol Index

These are denormalized indexes of PDS records, optimized for specific queries. Populated by the firehose consumer.

### appview_did_handle

DID ↔ handle resolution cache. Indexes ALL DIDs in the network (not just Bytescape users).

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `did` | TEXT | PK | `did:web:...` or `did:plc:...` |
| `handle` | TEXT | NOT NULL | e.g., `alice.bsky.social` |
| `pds_endpoint` | TEXT | PDS URL from DID document |
| `updated_at` | TIMESTAMPTZ | DEFAULT NOW() | |

### appview_profiles

Denormalized profile index. From `app.bsky.actor.profile` records where `rkey = 'self'`.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `did` | TEXT | PK | Profile owner DID |
| `handle` | TEXT | | |
| `display_name` | TEXT | | |
| `description` | TEXT | | |
| `avatar_url` | TEXT | | Blob CID reference |
| `banner_url` | TEXT | | Blob CID reference |
| `created_at` | TIMESTAMPTZ | | From the record |
| `indexed_at` | TIMESTAMPTZ | DEFAULT NOW() | |

### appview_posts

Denormalized post index. From `app.bsky.feed.post` records.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `uri` | TEXT | PK | AT URI (`at://did/collection/rkey`) |
| `cid` | TEXT | NOT NULL | |
| `author_did` | TEXT | NOT NULL | |
| `author_handle` | TEXT | | Denormalized for fast queries |
| `text` | TEXT | NOT NULL | |
| `created_at` | TIMESTAMPTZ | NOT NULL | From the record's `createdAt` |
| `embeds` | JSONB | | Images, videos, links, quote posts |
| `reply_parent` | TEXT | | URI of parent post (if reply) |
| `reply_root` | TEXT | | URI of root post (if reply in thread) |
| `like_count` | INT | DEFAULT 0 | |
| `repost_count` | INT | DEFAULT 0 | |
| `reply_count` | INT | DEFAULT 0 | |
| `labels` | TEXT[] | | Content labels |
| `indexed_at` | TIMESTAMPTZ | DEFAULT NOW() | |

### appview_likes

Denormalized like index. From `app.bsky.feed.like` records.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `uri` | TEXT | PK | AT URI |
| `cid` | TEXT | NOT NULL | |
| `actor_did` | TEXT | NOT NULL | Who liked |
| `subject_uri` | TEXT | NOT NULL | Post URI |
| `subject_cid` | TEXT | NOT NULL | Post CID at time of like |
| `created_at` | TIMESTAMPTZ | NOT NULL | |
| `indexed_at` | TIMESTAMPTZ | DEFAULT NOW() | |
| | | UNIQUE(actor_did, subject_uri) | |

### appview_follows

Denormalized follow index. From `app.bsky.graph.follow` records.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `uri` | TEXT | PK | AT URI |
| `cid` | TEXT | NOT NULL | |
| `actor_did` | TEXT | NOT NULL | Who followed |
| `subject_did` | TEXT | NOT NULL | Who was followed |
| `created_at` | TIMESTAMPTZ | NOT NULL | |
| `indexed_at` | TIMESTAMPTZ | DEFAULT NOW() | |
| | | UNIQUE(actor_did, subject_did) | |

---

## AppView Tables — Custom Lexicons

These index Bytescape-specific PDS records.

### archive_posts

Imported Facebook/Instagram/Threads posts. From `com.bytescape.archive.post` records.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `uri` | TEXT | PK | AT URI |
| `cid` | TEXT | NOT NULL | |
| `author_did` | TEXT | NOT NULL | |
| `source_platform` | TEXT | NOT NULL | `facebook`, `instagram`, `threads` |
| `content_text` | TEXT | | |
| `content_html` | TEXT | | Original HTML |
| `media_urls` | TEXT[] | | References to imported media blobs |
| `original_ts` | TIMESTAMPTZ | | When originally posted on FB/IG |
| `original_url` | TEXT | | Link to original post |
| `import_batch_id` | TEXT | | Groups posts from same import |
| `created_at` | TIMESTAMPTZ | NOT NULL | When PDS record was created |
| `indexed_at` | TIMESTAMPTZ | DEFAULT NOW() | |

### events

Calendar events. From `community.lexicon.calendar.event` records (interoperable with atmo.rsvp).

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `uri` | TEXT | PK | AT URI |
| `cid` | TEXT | NOT NULL | |
| `author_did` | TEXT | NOT NULL | |
| `title` | TEXT | NOT NULL | |
| `description` | TEXT | | |
| `start_time` | TIMESTAMPTZ | NOT NULL | |
| `end_time` | TIMESTAMPTZ | | |
| `location` | JSONB | | `{name, address, lat, lng}` |
| `image_url` | TEXT | | |
| `created_at` | TIMESTAMPTZ | NOT NULL | |
| `indexed_at` | TIMESTAMPTZ | DEFAULT NOW() | |

### event_rsvps

Event RSVPs. From `community.lexicon.calendar.rsvp` records.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `uri` | TEXT | PK | AT URI |
| `cid` | TEXT | NOT NULL | |
| `actor_did` | TEXT | NOT NULL | |
| `event_uri` | TEXT | NOT NULL | FK → events.uri |
| `status` | TEXT | NOT NULL | `going`, `interested`, `not_going` |
| `created_at` | TIMESTAMPTZ | NOT NULL | |
| `indexed_at` | TIMESTAMPTZ | DEFAULT NOW() | |
| | | UNIQUE(actor_did, event_uri) | |

### exchange_listings

Marketplace listings. From `com.bytescape.exchange.listing` records.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `uri` | TEXT | PK | AT URI |
| `cid` | TEXT | NOT NULL | |
| `author_did` | TEXT | NOT NULL | |
| `title` | TEXT | NOT NULL | |
| `description` | TEXT | | |
| `price` | TEXT | | Free-form (e.g., "$50", "trade", "free") |
| `category` | TEXT | | |
| `image_urls` | TEXT[] | | |
| `status` | TEXT | DEFAULT 'active' | `active`, `sold`, `expired` |
| `view_count` | INT | DEFAULT 0 | |
| `created_at` | TIMESTAMPTZ | NOT NULL | |
| `indexed_at` | TIMESTAMPTZ | DEFAULT NOW() | |

---

## AppView Tables — Group Chat

These index `space.bytescape.*` records (replicating Roomy's `space.roomy.*` structure).

### spaces

Top-level chat spaces. From `space.bytescape.space` records.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `uri` | TEXT | PK | AT URI |
| `cid` | TEXT | NOT NULL | |
| `author_did` | TEXT | NOT NULL | Creator |
| `name` | TEXT | NOT NULL | |
| `description` | TEXT | | |
| `handle` | TEXT | | Human-readable handle |
| `member_count` | INT | DEFAULT 0 | |
| `created_at` | TIMESTAMPTZ | NOT NULL | |
| `indexed_at` | TIMESTAMPTZ | DEFAULT NOW() | |

### space_members

Space membership. From `space.bytescape.member` records.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `uri` | TEXT | PK | AT URI |
| `space_uri` | TEXT | NOT NULL | FK → spaces.uri |
| `member_did` | TEXT | NOT NULL | |
| `role` | TEXT | DEFAULT 'member' | `owner`, `admin`, `member` |
| `joined_at` | TIMESTAMPTZ | NOT NULL | |
| | | UNIQUE(space_uri, member_did) | |

### rooms

Channels within spaces. From `space.bytescape.room` records.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `uri` | TEXT | PK | AT URI |
| `cid` | TEXT | NOT NULL | |
| `space_uri` | TEXT | NOT NULL | FK → spaces.uri |
| `author_did` | TEXT | NOT NULL | Creator |
| `name` | TEXT | NOT NULL | |
| `description` | TEXT | | |
| `created_at` | TIMESTAMPTZ | NOT NULL | |
| `indexed_at` | TIMESTAMPTZ | DEFAULT NOW() | |

### room_messages

Messages within rooms. From `space.bytescape.message` records.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `uri` | TEXT | PK | AT URI |
| `cid` | TEXT | NOT NULL | |
| `room_uri` | TEXT | NOT NULL | FK → rooms.uri |
| `author_did` | TEXT | NOT NULL | |
| `content` | TEXT | NOT NULL | |
| `reply_to` | TEXT | | URI of parent message (thread) |
| `created_at` | TIMESTAMPTZ | NOT NULL | |
| `indexed_at` | TIMESTAMPTZ | DEFAULT NOW() | |

---

## AppView Tables — Bytescape Internal

These are application-specific data that don't come from PDS records.

### users

Bytescape account management.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `id` | UUID | PK | |
| `username` | TEXT | UNIQUE, NOT NULL | |
| `display_name` | TEXT | | |
| `email` | TEXT | UNIQUE | |
| `password_hash` | TEXT | | Null for OAuth-only accounts |
| `did` | TEXT | UNIQUE | FK to pds_accounts.did or appview_did_handle.did |
| `user_type` | TEXT | NOT NULL | `bytescape` or `bluesky` |
| `bio` | TEXT | | |
| `avatar_url` | TEXT | | |
| `header_url` | TEXT | | |
| `theme` | JSONB | | Widget theme config |
| `custom_css` | TEXT | | |
| `location` | TEXT | | |
| `website` | TEXT | | |
| `pronouns` | TEXT | | |
| `birthday` | TEXT | | |
| `interests` | TEXT[] | | |
| `widget_layout` | JSONB | | Grid layout config |
| `widget_themes` | JSONB | | Per-widget theme overrides |
| `custom_profile_fields` | JSONB | | User-defined fields |
| `status` | TEXT | DEFAULT 'pending' | `pending`, `active`, `deleted` |
| `deleted_at` | TIMESTAMPTZ | | |
| `created_at` | TIMESTAMPTZ | DEFAULT NOW() | |
| `updated_at` | TIMESTAMPTZ | DEFAULT NOW() | |

### linked_accounts

OAuth tokens for Bluesky.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `id` | UUID | PK | |
| `user_id` | UUID | FK → users.id | |
| `provider` | TEXT | NOT NULL | `bluesky` |
| `external_id` | TEXT | NOT NULL | DID |
| `external_username` | TEXT | | |
| `access_token` | TEXT | | |
| `refresh_token` | TEXT | | |
| `token_expires_at` | TIMESTAMPTZ | | |
| `dpop_private_key` | TEXT | | Hex-encoded Ed25519 seed |
| `metadata` | JSONB | | pds_url, client_id, etc. |
| `created_at` | TIMESTAMPTZ | DEFAULT NOW() | |
| `updated_at` | TIMESTAMPTZ | DEFAULT NOW() | |
| | | UNIQUE(user_id, provider, external_id) | |

### refresh_tokens

JWT refresh token rotation.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `id` | UUID | PK | |
| `user_id` | UUID | FK → users.id | |
| `token_hash` | TEXT | NOT NULL | SHA-256 of raw token |
| `family_id` | UUID | NOT NULL | For rotation detection |
| `expires_at` | TIMESTAMPTZ | NOT NULL | |
| `revoked` | BOOLEAN | DEFAULT FALSE | |
| `revoked_at` | TIMESTAMPTZ | | |
| `created_at` | TIMESTAMPTZ | DEFAULT NOW() | |

### email_verifications

Email verification codes.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `id` | UUID | PK | |
| `email` | TEXT | NOT NULL | |
| `code` | TEXT | NOT NULL | 6-digit numeric |
| `attempts` | INT | DEFAULT 0 | |
| `expires_at` | TIMESTAMPTZ | NOT NULL | |
| `created_at` | TIMESTAMPTZ | DEFAULT NOW() | |

### invite_codes

Invite code system.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `id` | UUID | PK | |
| `code` | TEXT | UNIQUE, NOT NULL | |
| `max_uses` | INT | DEFAULT 1 | |
| `use_count` | INT | DEFAULT 0 | |
| `is_active` | BOOLEAN | DEFAULT TRUE | |
| `created_by` | UUID | FK → users.id | |
| `created_at` | TIMESTAMPTZ | DEFAULT NOW() | |

### notifications

In-app notifications (generated by AppView when processing firehose events).

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `id` | UUID | PK | |
| `user_did` | TEXT | NOT NULL | Recipient |
| `type` | TEXT | NOT NULL | `like`, `repost`, `follow`, `reply`, `mention` |
| `actor_did` | TEXT | NOT NULL | Who triggered it |
| `subject_uri` | TEXT | | Post URI |
| `read` | BOOLEAN | DEFAULT FALSE | |
| `created_at` | TIMESTAMPTZ | DEFAULT NOW() | |

### muted_accounts

Mute list.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `id` | UUID | PK | |
| `user_did` | TEXT | NOT NULL | Who muted |
| `muted_did` | TEXT | NOT NULL | Who was muted |
| `created_at` | TIMESTAMPTZ | DEFAULT NOW() | |
| | | UNIQUE(user_did, muted_did) | |

### import_sessions

Archive import tracking.

| Column | Type | Constraints | Description |
|--------|------|-------------|-------------|
| `id` | UUID | PK | |
| `user_did` | TEXT | NOT NULL | |
| `source` | TEXT | NOT NULL | `facebook`, `instagram`, `threads` |
| `status` | TEXT | DEFAULT 'in_progress' | `in_progress`, `completed`, `failed` |
| `total_posts` | INT | DEFAULT 0 | |
| `imported_posts` | INT | DEFAULT 0 | |
| `error_message` | TEXT | | |
| `started_at` | TIMESTAMPTZ | DEFAULT NOW() | |
| `completed_at` | TIMESTAMPTZ | | |
| `created_at` | TIMESTAMPTZ | DEFAULT NOW() | |

---

## Table Count Summary

| Category | Tables | Source |
|----------|--------|--------|
| PDS infrastructure | 6 | pds_accounts, pds_ipld_blocks, pds_repo_roots, pds_firehose_seq, pds_indexed_records, pds_consumer_offset |
| AT Protocol index | 4 | appview_did_handle, appview_profiles, appview_posts, appview_likes, appview_follows |
| Custom lexicon index | 4 | archive_posts, events, event_rsvps, exchange_listings |
| Group chat | 4 | spaces, space_members, rooms, room_messages |
| Account management | 2 | users, linked_accounts |
| Auth | 3 | refresh_tokens, email_verifications, invite_codes |
| App features | 3 | notifications, muted_accounts, import_sessions |
| **Total** | **26** | |

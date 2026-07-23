# Class Sessions: Authoritative Identity Technical Deep Dive

## Session 1: Rust Foundations in This Codebase

### Key patterns used throughout:

**Async/await with sqlx:**
```rust
// Query returns a single optional row
let pds_account = sqlx::query_as::<_, (String,)>(
    "SELECT did FROM pds_accounts WHERE user_id = $1"
)
.bind(user_id)           // Bind parameter
.fetch_optional(&state.db)  // Returns Option<Row>
.await                   // Async — .await is required
.ok()                    // Convert Result to Option
.flatten();              // Flatten Option<Option<T>> to Option<T>
```

**Axum handler pattern:**
```rust
async fn create_post_handler(
    State(state): State<AppState>,   // Shared app state (DB pool, config)
    Extension(user_id): Extension<uuid::Uuid>,  // From auth middleware
    Json(req): Json<CreatePostRequest>,          // JSON body deserialized
) -> Result<Json<serde_json::Value>, AppError> {
    // ... handler body ...
    Ok(Json(serde_json::json!({ "post": post })))
}
```

**Error handling with AppError:**
```rust
// AppError implements axum's IntoResponse
// Any error type convertible to AppError works with `?`
let post = db::posts::PostRow::create(&state.db, user_id, &content, visibility)
    .await
    .map_err(AppError::Database)?;  // Convert sqlx::Error to AppError
```

**The `?` operator:** Propagates errors up the call stack. If `Result::Err`, returns early from the function with that error. If `Result::Ok`, unwraps the value and continues.

### Files to read:
- `src/api/posts/create.rs` lines 42-100 — handler signature and setup
- `src/api/accounts.rs` lines 78-151 — another handler example
- `src/api/settings.rs` — simple handler example (GET + POST)

---

## Session 2: Database Schema and Relationships

### The identity layer (4 tables):

```
users (1 row per user)
    ├── id: UUID (PK)
    ├── username: TEXT (unique)
    ├── email: TEXT
    └── password_hash: TEXT

pds_accounts (1:1 with users — AT Protocol identity)
    ├── did: TEXT (PK — "did:web:lovingisliving.bytescape.social")
    ├── handle: TEXT (= username)
    ├── signing_key_private: BYTEA (secp256k1 private key)
    ├── signing_key_public: BYTEA
    ├── user_id: UUID (FK → users.id)  ← Sprint 9 added this
    └── created_at: TIMESTAMPTZ

ap_actors (1:1 with users — ActivityPub identity)
    ├── user_id: UUID (PK, FK → users.id)
    ├── username: TEXT
    ├── domain: TEXT ("bytescape.social")
    ├── public_key: TEXT (RSA public key)
    ├── private_key: TEXT (RSA private key)
    └── also_known_as: TEXT (optional — linked AP actors)

linked_accounts (N per user — external platform accounts)
    ├── id: UUID (PK)
    ├── user_id: UUID (FK → users.id)
    ├── provider: TEXT ("bluesky" | "mastodon")
    ├── external_id: TEXT (DID for Bluesky, acct@instance for Mastodon)
    ├── external_username: TEXT (handle for display)
    ├── access_token: TEXT (OAuth access token)
    ├── refresh_token: TEXT (optional — Bluesky only)
    ├── dpop_private_key: TEXT (optional — Bluesky DPoP key hex)
    ├── token_expires_at: TIMESTAMPTZ (optional)
    └── metadata: JSONB (stores DID, PDS URL, etc.)

posting_identities (2 rows per user — one per protocol)
    ├── user_id: UUID (FK → users.id)
    ├── protocol: TEXT ("atproto" | "activitypub")
    ├── identity_type: TEXT ("bytescape" | "linked")
    ├── linked_account_id: UUID (FK → linked_accounts.id, NULL if bytescape)
    └── UNIQUE(user_id, protocol)
```

### How they connect:

```
User "lovingisliving" signs up with email:
    users.id = d32deaf5-...
    pds_accounts.did = "did:web:lovingisliving.bytescape.social"
    ap_actors.domain = "bytescape.social"
    posting_identities: (atproto, bytescape, NULL)
    posting_identities: (activitypub, bytescape, NULL)

User links Bluesky account:
    linked_accounts: (bluesky, did:plc:qqjfb22jzrhijwsuiqjqntdl, ...)
    posting_identities: (atproto, bytescape, NULL)  ← unchanged!

User switches AT Protocol identity via Settings API:
    posting_identities: (atproto, linked, linked_account.id)
    ← Now the posting pipeline posts to external Bluesky instead of Bytescape PDS
```

### Files to read:
- `migrations/050_posting_identities.sql` — table creation
- `migrations/052_pds_accounts_user_id.sql` — FK addition
- `src/db/posting_identities.rs` — DB model (find_by_user, upsert, etc.)
- `src/db/accounts.rs` — LinkedAccountRow (find_by_id, find_by_user)

---

## Session 3: AT Protocol Record Format

### What a PDS record looks like:

```json
{
    "$type": "app.bsky.feed.post",
    "text": "Hello from Bytescape!",
    "createdAt": "2026-07-22T04:00:00Z"
}
```

### How it gets stored:

1. **Record** — the JSON object above
2. **CID** — content hash of the record (SHA-256, base32 encoded → `bafkrei...`)
3. **MST entry** — maps the record's rkey to its CID in the Merkle Search Tree
4. **Commit** — signed snapshot of the MST root (contains the repo CID + rev)
5. **Firehose event** — emitted when a commit happens (`#commit` message)

### The storage tables:

```sql
-- IPLD blocks (raw data storage)
pds_ipld_blocks (cid TEXT PK, did TEXT, block BYTEA)

-- Repo roots (MST root pointers)
pds_repo_roots (did TEXT PK, root BYTEA, rev TEXT)

-- Indexed records (decoded records for querying)
pds_indexed_records (uri TEXT PK, cid TEXT, did TEXT, collection TEXT, rkey TEXT, record_data JSONB)
```

### The create flow:

```
create_record_internal(db, did, "app.bsky.feed.post", rkey, record)
    │
    ├── 1. Encode record → DAG-CBOR bytes
    ├── 2. Compute CID from bytes
    ├── 3. Load current MST from pds_ipld_blocks
    ├── 4. Insert new entry (rkey → CID) into MST
    ├── 5. Compute new MST root CID
    ├── 6. Create signed commit (includes MST root + rev)
    ├── 7. Store all new blocks in pds_ipld_blocks
    ├── 8. Update pds_repo_roots with new root + rev
    └── 9. Emit firehose event (pds_firehose_seq)
```

### The firehose event:

```json
{
    "seq": 42,
    "did": "did:web:lovingisliving.bytescape.social",
    "commit_cid": "bafkrei...",
    "rev": "3k2...",
    "ops": [{"action": "create", "path": "app.bsky.feed.post/abc123", "cid": "bafkrei..."}],
    "blocks": [CAR-encoded blocks]
}
```

### Files to read:
- `src/pds/mod.rs` lines 570-700 — `create_record_internal()`
- `src/pds/firehose_emit.rs` — firehose event emission
- `src/pds/firehose_consumer.rs` — firehose consumer (indexes into appview_posts)

---

## Session 4: ActivityPub Protocol

### How AP actors work:

Every Bytescape user has an AP actor at `@username@bytescape.social`. When someone on Mastodon searches for this handle:

1. Mastodon sends `GET /.well-known/webfinger?resource=acct:lovingisliving@bytescape.social`
2. Bytescape returns: `{"subject":"acct:lovingisliving@bytescape.social","aliases":["https://bytescape.social/users/lovingisliving"],"links":[{"rel":"self","type":"application/activity+json","href":"https://bytescape.social/users/lovingisliving"}]}`
3. Mastodon sends `GET https://bytescape.social/users/lovingisliving` with `Accept: application/activity+json`
4. Bytescape returns the actor JSON:

```json
{
    "@context": "https://www.w3.org/ns/activitystreams",
    "type": "Person",
    "id": "https://bytescape.social/users/lovingisliving",
    "preferredUsername": "lovingisliving",
    "inbox": "https://bytescape.social/users/lovingisliving/inbox",
    "outbox": "https://bytescape.social/users/lovingisliving/outbox",
    "followers": "https://bytescape.social/users/lovingisliving/followers",
    "publicKey": {
        "id": "https://bytescape.social/users/lovingisliving#main-key",
        "owner": "https://bytescape.social/users/lovingisliving",
        "publicKeyPem": "-----BEGIN PUBLIC KEY-----\n..."
    }
}
```

### How AP federation works (post creation):

```
User posts on Bytescape
    │
    ├── PDS write → firehose emit (AT Protocol side)
    │
    └── AP bridge (pds/ap_bridge.rs):
        │
        ├── 1. Load user's AP actor
        ├── 2. Build Create activity:
        │       {
        │           "type": "Create",
        │           "actor": "https://bytescape.social/users/lovingisliving",
        │           "object": {
        │               "type": "Note",
        │               "id": "https://bytescape.social/posts/{uuid}",
        │               "content": "Hello from Bytescape!",
        │               "attributedTo": "https://bytescape.social/users/lovingisliving",
        │               "published": "2026-07-22T04:00:00Z"
        │           }
        │       }
        │
        ├── 3. Sign the HTTP request with RSA private key (HTTP Signatures)
        │
        └── 4. POST to each follower's inbox:
                POST https://mastodon.social/users/someone/inbox
                Host: mastodon.social
                Signature: keyId="...",headers="(request-target) host date digest",signature="..."
                Body: {Create activity JSON}
```

### HTTP Signatures (how we prove we're real):

Every outbound AP request is signed with the user's RSA private key:

```
POST /users/someone/inbox HTTP/1.1
Host: mastodon.social
Date: Tue, 22 Jul 2026 04:00:00 GMT
Digest: SHA-256=abc123...
Signature: keyId="https://bytescape.social/users/lovingisliving#main-key",
           headers="(request-target) host date digest",
           signature="base64-encoded-signature"
```

The receiving server:
1. Fetches our actor JSON from the keyId URL
2. Extracts the public key
3. Verifies the signature matches the request body

### Files to read:
- `src/activitypub/actor.rs` lines 58-208 — actor JSON construction
- `src/activitypub/webfinger.rs` — WebFinger resolution
- `src/pds/ap_bridge.rs` — PDS→AP bridge (13-91)
- `src/activitypub/signatures.rs` — HTTP Signature creation/verification
- `src/activitypub/inbox.rs` — inbound activity handling

---

## Session 5: The Posting Pipeline End-to-End

### Tracing a post from frontend to federation:

```
Frontend: User clicks "Post" with content "Hello world", platforms=["bluesky","mastodon"]
    │
    ▼
POST /api/posts/create
Body: { content: "Hello world", visibility: "public", platforms: ["bluesky","mastodon"] }
    │
    ▼
create_post_handler() [create.rs:42]
    │
    ├── 1. Auth: extract_user_id() validates JWT, gets user_id
    ├── 2. Validate: content non-empty, user exists, not banned
    │
    ├── 3. Store post [create.rs:85-101]
    │       INSERT INTO posts (id, user_id, content, visibility, is_imported)
    │       VALUES (gen_random_uuid(), user_id, 'Hello world', 'public', false)
    │       → post.id = "abc-123"
    │
    ├── 4. Load posting identities [create.rs:107-115]
    │       SELECT * FROM posting_identities WHERE user_id = $1
    │       → at_identity = (atproto, bytescape, NULL)
    │       → ap_identity = (activitypub, bytescape, NULL)
    │       → at_is_bytescape = true
    │
    ├── 5. AT Protocol path [create.rs:117-148]
    │       at_is_bytescape == true → PDS write path
    │       │
    │       ├── SELECT did FROM pds_accounts WHERE user_id = $1
    │       │   → did = "did:web:lovingisliving.bytescape.social"
    │       │
    │       ├── Build record: { "$type": "app.bsky.feed.post", "text": "Hello world", "createdAt": "..." }
    │       │
    │       └── create_record_internal(db, did, "app.bsky.feed.post", "abc-123", record)
    │           │
    │           ├── Encode record → DAG-CBOR → compute CID
    │           ├── Load MST → insert entry → compute new root
    │           ├── Create signed commit
    │           ├── Store blocks in pds_ipld_blocks
    │           ├── Update pds_repo_roots
    │           └── Emit firehose event (seq=42)
    │
    ├── 6. AP delivery [create.rs:240-301]
    │       wants_ap = true (visibility=public)
    │       ap_is_linked_mastodon = false
    │       at_is_bytescape = true
    │       → enters direct AP delivery path
    │       │
    │       ├── Find AP followers
    │       │   SELECT * FROM follows WHERE followed_actor LIKE '%lovingisliving%'
    │       │   → 0 followers
    │       │
    │       └── (nothing to deliver to — but the code path is ready)
    │
    └── 7. Cross-post [create.rs:304-394]
            platforms includes "bluesky" → cross-post to linked Bluesky
            │
            ├── Find linked Bluesky account
            │   SELECT * FROM linked_accounts WHERE user_id=$1 AND provider='bluesky'
            │   → acct with access_token + dpop_private_key
            │
            ├── BlueskyApiClient::create_record(did, content, media_urls, link_url)
            │   → POST to external PDS (oysterling.us-west.host.bsky.network)
            │   → Post appears on user's Bluesky timeline
            │
            └── Store cross_post record
                INSERT INTO cross_posts (post_id, user_id, platform, external_url, external_handle)
                VALUES ('abc-123', user_id, 'bluesky', 'at://did:plc:.../app.bsky.feed.post/...', '@korendian.bsky.social')
```

### What the user sees:
- ✅ Post appears on linked Bluesky account
- ✅ Post appears in Bytescape's local feed (from `posts` table)
- ❌ Post does NOT appear on Bluesky search (Bytescape PDS not indexed by relay)
- ❌ Post does NOT reach AP followers (0 followers)

---

## Session 6: The Identity Model — What Needs to Change

### The current state:

| Scenario | AT Protocol posts to | AP delivers from | Cross-posts to |
|----------|---------------------|------------------|----------------|
| `identity_type='bytescape'` | Bytescape PDS (local repo) | Bytescape AP actor | Linked Bluesky + Mastodon |
| `identity_type='linked'` (Bluesky) | External Bluesky PDS via OAuth | *(skipped)* | Linked Mastodon |

### The problem:

When `identity_type='bytescape'`, the PDS write creates a record in Bytescape's local repo that:
1. Emits a firehose event (indexed in local `appview_posts`)
2. Triggers the AP bridge (enqueues to follower inboxes)

But the cross-post ALSO sends the same content to the linked Bluesky account. So the post appears in two places under two different identities — once as `did:web:lovingisliving.bytescape.social` (invisible on Bluesky) and once as `did:plc:qqjfb22jzrhijwsuiqjqntdl` (visible on Bluesky).

### What "authoritative identity" should mean:

When a user sets their AT Protocol identity to 'linked' (external Bluesky):
- Posts should appear on their external Bluesky timeline (visible to Bluesky users)
- Posts should NOT create a duplicate in Bytescape's local PDS repo
- AP delivery should still work (using the Bytescape AP actor, since the user still has `@lovingisliving@bytescape.social`)

When a user sets their AT Protocol identity to 'bytescape':
- Posts go to Bytescape's PDS (for local indexing + firehose)
- Posts are cross-posted to linked Bluesky (for external visibility)
- Both paths fire simultaneously

### What needs to change:

The current code at `create.rs:117` branches on `at_is_bytescape`:
- `true` → PDS write + cross-post (both fire)
- `false` → external Bluesky only (PDS write skipped)

This is actually correct behavior! The issue is NOT the code — it's that:
1. The PDS write (when `at_is_bytescape=true`) creates content that's invisible externally
2. The cross-post is what makes the post visible on external platforms
3. Switching to `identity_type='linked'` skips the PDS write but still posts to external Bluesky

**The real question:** Does the PDS write add value when the user has a linked Bluesky account?

### Files to discuss:
- `src/api/posts/create.rs` lines 117-233 — the AT Protocol branching
- `src/api/posts/create.rs` lines 304-394 — the cross-post section
- `src/api/settings.rs` — the identity switching API
- `src/pds/ap_bridge.rs` — how PDS records become AP activities

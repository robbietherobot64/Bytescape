# Sprint A — Federation Core

**Goal:** Make Bytescape a fully federated ActivityPub server that can send and receive activities to/from the fediverse.

**Scenario:** Foundation — enables all subsequent BMAD scenarios to work across servers.

---

## Current State

### What Already Exists (Solid Foundation)

| Component | Status | Location | Notes |
|-----------|--------|----------|-------|
| Actor endpoint | ✅ | `/@{username}` → `actor.rs` | Returns AP actor with Ed25519 public key |
| Inbox | ✅ | `/@{username}/inbox` → `inbox.rs` | Receives activities, verifies HTTP signatures |
| Outbox (GET) | ✅ | `/@{username}/outbox` → `outbox.rs` | Returns paginated Create activities |
| Followers/Following | ✅ | `follow_collections.rs` | Collection endpoints work |
| WebFinger | ✅ | `/.well-known/webfinger` | Discovery works |
| HTTP Signatures | ✅ | `signatures.rs` | Ed25519 signing + verification |
| Activity constructors | ✅ | `activities.rs` | Create, Follow, Accept, Reject, Like, Announce, Delete, Undo, Update |
| Delivery queue | ✅ | `delivery.rs` (DB) + `delivery.rs` (worker) | Queue table + background worker with retry/backoff |
| Delivery worker | ✅ | `main.rs:67` | Started on server boot |

### What's Broken (Must Fix)

| Issue | W3C Requirement | Impact |
|-------|-----------------|--------|
| **Accept not delivered** | §7.6: MUST send Accept for Follow | Remote servers think follow is pending |
| **Outbox POST missing** | §6.2: MUST accept activities at outbox | Can't create activities via C2S protocol |
| **Create not enqueued** | §7.1: MUST deliver to followers | Posts don't federate to followers |
| **Delete not federated** | §7.4: MUST deliver Delete | Deletions don't propagate |
| **Undo not federated** | §7.12: MUST deliver Undo | Unfollows don't propagate |

### What's Missing (Should Add)

| Component | FEP/Spec | Priority |
|-----------|----------|----------|
| NodeInfo | FEP-f1d5 (Final) | HIGH — discoverability |
| FEDERATION.md | FEP-67ff (Final) | HIGH — documentation |
| Shared Inbox | W3C §7.1.3 | MEDIUM — efficiency |

---

## Cards

### BS-287: Enqueue Accept activity on Follow
**Type:** Backend
**Priority:** Critical

When `handle_follow` in `inbox.rs` receives a Follow activity:
1. Auto-accept (already done — stores follower)
2. Build Accept activity using `activities::accept()`
3. Enqueue to `delivery_queue` using `DeliveryRow::enqueue()`
4. Log the enqueue

**Files:** `bytescape-server/src/activitypub/inbox.rs`

**Verification:**
- Follow from a Mastodon account → Bytescape sends Accept back
- Mastodon shows "Following" instead of "Requested"

---

### BS-288: Enqueue Create activity when post is created
**Type:** Backend
**Priority:** Critical

When a user creates a post on Bytescape:
1. Build a Note using `activities::note_content_to_ap_object()`
2. Wrap in Create activity using `activities::create_note()`
3. Get all followers from `followers` table for the user
4. For each follower, fetch their inbox URL
5. Enqueue each delivery to `delivery_queue`

**Trigger points:**
- `POST /api/posts/create` (native posts)
- `POST /api/posts/repost` (reshares)
- Import endpoint (imported posts marked public)

**Files:** `bytescape-server/src/api/posts.rs`, `bytescape-server/src/activitypub/outbox.rs`

**Verification:**
- Create a post on Bytescape → post appears on Mastodon followers' timelines

---

### BS-289: Enqueue Delete activity when post is deleted
**Type:** Backend
**Priority:** High

When a user deletes a post:
1. Build Delete activity using `activities::delete()` (creates Tombstone)
2. Enqueue to `delivery_queue` for all followers

**Files:** `bytescape-server/src/api/posts.rs`

**Verification:**
- Delete a post on Bytescape → post shows as deleted on Mastodon

---

### BS-290: Enqueue Undo activity on unfollow
**Type:** Backend
**Priority:** High

When a user unfollows a remote actor:
1. Build Undo(Follow) activity using `activities::undo()`
2. Enqueue to `delivery_queue` for the remote actor's inbox

**Files:** `bytescape-server/src/api/follow.rs`

**Verification:**
- Unfollow a Mastodon account → Mastodon shows the account as unfollowed

---

### BS-291: Outbox POST endpoint (C2S protocol)
**Type:** Backend
**Priority:** Medium

Add `POST /@{username}/outbox` endpoint:
1. Authenticate via JWT (not HTTP Signature — this is client-to-server)
2. Accept Create/Update/Delete/Follow/Like/Announce/Undo activities
3. Store the activity and enqueue deliveries
4. Return 201 Created with Location header

**Files:** `bytescape-server/src/activitypub/outbox.rs`

**Verification:**
- Client can POST a Create activity to outbox → post is created and delivered

---

### BS-292: NodeInfo endpoint
**Type:** Backend
**Priority:** Medium

Implement FEP-f1d5:
1. `GET /.well-known/nodeinfo` → returns links to NodeInfo documents
2. `GET /nodeinfo/2.0` → returns software info:
   ```json
   {
     "version": "2.0",
     "software": { "name": "bytescape", "version": "0.1.0" },
     "protocols": ["activitypub"],
     "services": { "inbound": [], "outbound": [] },
     "openRegistrations": true,
     "usage": { "users": { "total": N }, "localPosts": N }
   }
   ```

**Files:** `bytescape-server/src/activitypub/mod.rs` (new route), `bytescape-server/src/activitypub/nodeinfo.rs` (new file)

**Verification:**
- `curl http://localhost:8080/.well-known/nodeinfo` → returns link
- `curl http://localhost:8080/nodeinfo/2.0` → returns software info

---

### BS-293: FEDERATION.md
**Type:** Documentation
**Priority:** Medium

Create `FEDERATION.md` at repo root documenting:
1. Supported ActivityPub features
2. Federation policies
3. Contact info for federation issues
4. Known limitations

**Files:** `FEDERATION.md`

---

### BS-294: Shared Inbox endpoint
**Type:** Backend
**Priority:** Low

Add `POST /inbox` (shared inbox) that:
1. Accepts activities addressed to multiple local users
2. Routes to each recipient's inbox handler
3. De-duplicates per W3C §7.1.3

**Files:** `bytescape-server/src/activitypub/inbox.rs` (new route)

**Verification:**
- Remote server sends to shared inbox → all addressed users receive the activity

---

## Files to Modify

| File | Changes |
|------|---------|
| `bytescape-server/src/activitypub/inbox.rs` | BS-287: Enqueue Accept on Follow |
| `bytescape-server/src/api/posts.rs` | BS-288: Enqueue Create on post creation |
| `bytescape-server/src/api/posts.rs` | BS-289: Enqueue Delete on post deletion |
| `bytescape-server/src/api/follow.rs` | BS-290: Enqueue Undo on unfollow |
| `bytescape-server/src/activitypub/outbox.rs` | BS-291: POST endpoint for C2S |
| `bytescape-server/src/activitypub/mod.rs` | BS-292: NodeInfo routes |
| `bytescape-server/src/activitypub/nodeinfo.rs` | BS-292: NEW — NodeInfo handler |
| `FEDERATION.md` | BS-293: NEW — federation documentation |

## Verification

```bash
cd bytescape-server && cargo build && cargo clippy && cargo test
```

### Manual Test Sequence
1. Start server on localhost
2. `curl http://localhost:8080/.well-known/nodeinfo` → should return link
3. `curl http://localhost:8080/nodeinfo/2.0` → should return software info
4. Follow from Mastodon account → Bytescape should send Accept back
5. Create post on Bytescape → post should appear on Mastodon timeline
6. Delete post on Bytescape → post should show as deleted on Mastodon
7. Unfollow from Bytescape → Mastodon should show unfollowed

## Boundaries

- Do NOT implement actor migration (FEP-7628) — that's Sprint C
- Do NOT implement portable objects (FEP-ef61) — that's Sprint D
- Do NOT implement privacy circle federation (FEP-7502/750e) — that's Sprint E
- Do NOT change the frontend — this is backend-only

## Post-sprint handoff

After this sprint, update `ROADMAP.md` and `_bmad-output/_progress/00-design-log.md` to mark Federation Core as complete. Bytescape will be a fully federated AP server that can send and receive activities.

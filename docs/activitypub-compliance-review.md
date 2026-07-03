# ActivityPub Compliance Review — Bytescape

**Date:** 2026-06-29 (updated 2026-07-02)
**Scope:** W3C ActivityPub spec + Final/Draft FEPs relevant to Bytescape's architecture
**Goal:** Identify gaps, compliance issues, and strategic alignment with fediverse standards

---

## 1. Current Implementation Summary (Verified 2026-07-02)

### What Exists — ACTUALLY WORKING

| Component | Status | Location | Verification |
|-----------|--------|----------|--------------|
| Actor endpoint | ✅ | `actor.rs` | Returns Person with inbox/outbox/publicKey |
| Inbox (Follow) | ✅ | `inbox.rs:25` | Stores follower, builds Accept, enqueues delivery |
| Inbox (Accept) | ✅ | `inbox.rs:83` | Logs only (no local follow state to update) |
| Inbox (Undo Follow) | ✅ | `inbox.rs:163` | Removes follower from followers table |
| Outbox GET | ✅ | `outbox.rs:28` | Returns paginated OrderedCollection with Create(Note) |
| Outbox POST Create | ✅ | `outbox.rs:148` | Stores post, builds Create activity, enqueues to ALL follower inboxes |
| Outbox POST Delete | ✅ | `outbox.rs:202` | Builds Delete(Tombstone), enqueues to all follower inboxes |
| Outbox POST Follow | ✅ | `outbox.rs:219` | Builds Follow activity, enqueues, stores in follows table |
| Delivery Worker | ✅ | `delivery.rs` | Polls every 30s, signs with HTTP Signatures, retries with backoff |
| HTTP Signatures | ✅ | `signatures.rs` | Ed25519 signing of all outbound deliveries |
| WebFinger | ✅ | `webfinger.rs` | Returns LRDD with actor URL |
| NodeInfo | ✅ | `nodeinfo.rs` | Returns software info, protocols, usage stats |
| FEDERATION.md | ✅ | `FEDERATION.md` | Documents federation capabilities and policies |
| Followers/Following collections | ✅ | `follow_collections.rs` | Returns ordered collections |
| Shared Inbox | ✅ | `inbox.rs:236` | Routes to correct handler |
| Create (receive Note) | ⚠️ | `inbox.rs:101` | Stores post but does NOT extract media attachments |
| Likes collection | ✅ | `follow_collections.rs` | Returns liked posts |
| Followers/Following counts | ✅ | `actor.rs` | Included in actor object |

### What Exists — STUBS (logs only, no action)

| Component | Status | Location | What's Missing |
|-----------|--------|----------|----------------|
| Inbox (Like) | ❌ Stub | `inbox.rs:143` | Logs only — no favourite tracking, no count increment |
| Inbox (Announce) | ❌ Stub | `inbox.rs:152` | Logs only — no boost tracking |
| Inbox (Delete) | ❌ Stub | `inbox.rs:186` | Logs only — does NOT delete from database |
| Inbox (Update) | ❌ Missing | — | No handler exists |
| Outbox POST Like | ❌ Stub | `outbox.rs:270` | Logs only |
| Outbox POST Announce | ❌ Stub | `outbox.rs:270` | Logs only |
| Outbox POST Undo (Like) | ❌ Stub | `outbox.rs:256` | Logs only |
| Outbox POST Undo (Announce) | ❌ Stub | `outbox.rs:256` | Logs only |
| Outbox POST Update | ❌ Stub | `outbox.rs:270` | Logs only |

### What Does NOT Exist

| Component | W3C Requirement | FEP Reference |
|-----------|-----------------|---------------|
| Actor Move/Migration | MAY | FEP-7628, FEP-e965, FEP-7952, FEP-1580 |
| Portable Objects | MAY | FEP-ef61 |
| Object Integrity Proofs | MAY | FEP-8b32 |
| Identity Proofs | MAY | FEP-c390 |
| Blocked Collection | MAY | FEP-c648 |
| Pending Followers | MAY | FEP-4ccd |
| Group Federation | MAY | FEP-1b12 |
| Emoji Reactions | MAY | FEP-c0e0 |
| Quote Posts | MAY | FEP-dd4b, FEP-044f |
| Reply Collection | MAY | FEP-7458 |
| Soft Deletion | MAY | FEP-4f05 |
| Capability Discovery | MAY | FEP-844e |

---

## 2. W3C ActivityPub Compliance Gaps

### 2.1 Critical (MUST) Gaps — FIXED

| Gap | Spec Requirement | Status |
|-----|-----------------|--------|
| **Activity Delivery** | §7.1: Server MUST deliver activities to recipient inboxes | ✅ Fixed — delivery worker with HTTP Signatures |
| **Accept Activity** | §7.6: Server MUST send Accept for Follow | ✅ Fixed — Accept built and enqueued |
| **Undo Activity** | §7.12: Server MUST handle Undo | ⚠️ Partial — Undo(Follow) works, Undo(Like/Announce) are stubs |
| **Outbox POST** | §6.2: Server MUST accept activities at outbox | ✅ Fixed — Create, Delete, Follow work |
| **Create Activity wrapping** | §6.2: Server MUST wrap objects in Create | ✅ Fixed — note_content_to_ap_object wraps in Create(Note) |

### 2.2 Critical (MUST) Gaps — STILL OPEN

| Gap | Spec Requirement | Impact |
|-----|-----------------|--------|
| **Like inbound** | §7.5: Server MUST support Like | Receiving Like from Mastodon/Bluesky does nothing |
| **Delete inbound** | §7.4: Server MUST support Delete | Receiving Delete from remote does NOT remove post |
| **Media in outbound Notes** | §7.1: Activities MUST include object | Images posted to Bytescape don't federate with media |
| **Like delivery** | §7.1: Server MUST deliver activities | Clicking ❤️ on remote post does NOT send Like to source |

### 2.3 Important (SHOULD) Gaps

| Gap | Spec Requirement | Status |
|-----|-----------------|--------|
| **Shared Inbox** | §7.1.3: SHOULD support shared inbox | ✅ Implemented |
| **Liked Collection** | §5.5: Actor MAY have liked collection | ✅ Implemented |
| **Content Negotiation** | §3.2: MUST present AS2 for `application/ld+json` | ✅ Implemented |
| **Object Dereferencing** | §3.2: GET on object ID must return object | ⚠️ Partial — posts dereference, but no media |

---

## 3. FEP-by-FEP Analysis

### 3.1 Final FEPs

| FEP | Title | Status | Notes |
|-----|-------|--------|-------|
| **FEP-521a** | Actor public keys | ✅ | Ed25519 keys on actor |
| **FEP-d556** | WebFinger | ✅ | `/.well-known/webfinger` works |
| **FEP-f1d5** | NodeInfo | ✅ | `/.well-known/nodeinfo` + `/nodeinfo/2.0` |
| **FEP-67ff** | FEDERATION.md | ✅ | Documents federation capabilities |
| **FEP-1b12** | Group federation | ❌ | Forums use Lemmy/ActivityPub, not native |
| **FEP-ae0c** | Relay protocols | ❌ | No relay support |
| **FEP-8fcf** | Followers sync | ❌ | Followers list not synced across servers |
| **FEP-400e** | Publicly-appendable collections | ❌ | Not relevant |
| **FEP-e232** | Object Links | ❌ | Objects don't have `links` property |

### 3.2 Draft FEPs (Strategically Relevant)

| FEP | Title | Priority | Rationale |
|-----|-------|----------|-----------|
| **FEP-7628** | Move actor | HIGH | Actor portability is core value prop |
| **FEP-ef61** | Portable Objects | HIGH | Objects must survive server migration |
| **FEP-7952** | Portability Roadmap | HIGH | Strategic alignment |
| **FEP-e965** | Move Activity | HIGH | Migration announcement mechanism |
| **FEP-1580** | Migration Collection | HIGH | Alternative migration mechanism |
| **FEP-73cd** | Migration User Stories | HIGH | Understanding use cases |
| **FEP-c390** | Identity Proofs | HIGH | Cross-platform identity verification |
| **FEP-8b32** | Object Integrity Proofs | MEDIUM | Security for portable objects |
| **FEP-fb2a** | Actor metadata | MEDIUM | Extended actor properties |
| **FEP-db0e** | Non-public group auth | MEDIUM | Privacy circles across servers |
| **FEP-c0e0** | Emoji reactions | MEDIUM | Cross-platform reactions |
| **FEP-dd4b** | Quote Posts | MEDIUM | Reshares with commentary |
| **FEP-4f05** | Soft Deletion | MEDIUM | Tombstones for deleted content |
| **FEP-7458** | Reply Collection | LOW | Thread display |
| **FEP-7502** | Authenticated visibility | MEDIUM | Private posts |
| **FEP-4ccd** | Pending Followers | MEDIUM | Follow approval flow |
| **FEP-c648** | Blocked Collection | MEDIUM | Block lists |
| **FEP-844e** | Capability Discovery | LOW | Server feature advertisement |
| **FEP-1042** | P2P Identities | LOW | Future: iroh-based identities |

---

## 4. Architecture Gaps & Recommendations

### 4.1 Priority 1: Federation Core — ✅ DONE

Sprint A implemented:
- Outbound delivery queue + worker ✅
- HTTP Signature delivery to remote inboxes ✅
- Accept/Follow/Undo activity delivery ✅
- Create activity wrapping for posts ✅
- NodeInfo + FEDERATION.md ✅
- Shared inbox ✅

### 4.2 Priority 2: Federation Gaps — NEEDED NOW

**Problem:** Like/Announce/Delete inbound are stubs. Media not included in outbound Notes. Like/Announce outbound are stubs.

**Recommendation:**
1. Implement Like inbound — track favourites, increment counts
2. Implement Delete inbound — remove posts from database
3. Add media attachments to outbound Notes
4. Implement Like outbound — send Like to source server
5. Implement Announce outbound — send Announce to source server

### 4.3 Priority 3: Actor Portability — DEFERRED

**Problem:** Users can't move their identity to/from Bytescape.

**Recommendation:** Implement FEP-7628/7952/1580:
1. `Move` activity — redirect old actor to new actor
2. `alsoKnownAs` on actor — bidirectional migration links
3. `movedTo` on actor — indicates migration target
4. Migration collection — track migration history
5. Update followers when user moves

### 4.4 Priority 4: Portable Objects — DEFERRED

**Problem:** Objects are tied to Bytescape's server.

**Recommendation:** Implement FEP-ef61:
1. Use content-addressed IDs (hash-based) for portability
2. Support `alsoKnownAs` on objects
3. Implement object migration on actor move
4. Sign objects with actor's key (FEP-8b32)

### 4.5 Priority 5: Privacy & Access Control — DEFERRED

**Problem:** Privacy circles can't be enforced across federation.

**Recommendation:**
1. Implement FEP-7502 (limiting visibility to authenticated actors)
2. Implement FEP-db0e (non-public group authentication)
3. Use `bto`/`bcc` for private addressing (W3C §6.1)
4. Implement Blocked Collection (FEP-c648)

### 4.6 Priority 6: Content Interoperability — DEFERRED

**Recommendation:**
1. Emoji Reactions (FEP-c0e0)
2. Quote Posts (FEP-dd4b)
3. Reply Collection (FEP-7458)
4. Soft Deletion (FEP-4f05)

---

## 5. Strategic Alignment

### 5.1 Bytescape's Unique Value vs. FEPs

| Bytescape Feature | Relevant FEP | Alignment |
|-------------------|--------------|-----------|
| Import from walled gardens | FEP-7952 (Portability Roadmap) | ✅ Strong |
| Cross-platform identity | FEP-c390 (Identity Proofs) | ✅ Strong |
| Privacy circles | FEP-7502, FEP-db0e | ⚠️ Partial — local-only |
| Custom profiles | FEP-fb2a (Actor metadata) | ⚠️ Partial — not federated |
| E2EE DMs | N/A (custom protocol) | ❌ Not standardized |

### 5.2 Gaps That Hurt Bytescape's Mission

1. **Actor Migration** — Users who import history should be able to move it to another server
2. **Portable Objects** — Imported posts should survive server migration
3. **Identity Proofs** — Cross-platform identity linking should be verifiable

### 5.3 Gaps That Don't Hurt Bytescape's Mission

1. **Group Federation** — Forums handled by Lemmy/PieFed
2. **Relay Protocols** — Not needed
3. **Publicly-appendable Collections** — Not relevant

---

## 6. Recommended Sprint Sequence

### Sprint 40: Federation Gaps (MUST)
- Like inbound handler — track favourites, increment counts
- Delete inbound handler — remove posts from database
- Media attachments in outbound Notes
- Like outbound — send Like to source server
- Announce outbound — send Announce to source server

### Sprint 41: Cross-Platform Persistence
- Store follows locally when following via feed_follow
- Populate cross_posts table on successful cross-post
- Fix follow-status enrichment to check local follows first

### Sprint 42: Combined Feed
- Deduplicate cross-posted content in feed
- Show combined posts with source labels

### Sprint 43: Actor Portability
- Move activity support
- alsoKnownAs/movedTo on actor
- Migration collection

### Sprint 44: Portable Objects
- Content-addressed object IDs
- Object migration on actor move
- Object integrity proofs

### Sprint 45: Privacy & Access Control
- Authenticated visibility (FEP-7502)
- Non-public group auth (FEP-db0e)
- Blocked collection (FEP-c648)

### Sprint 46: Content Interoperability
- Emoji reactions (FEP-c0e0)
- Quote posts (FEP-dd4b)
- Reply collection (FEP-7458)
- Soft deletion (FEP-4f05)

---

## 7. Questions for Discussion

1. **Should we implement Like/Announce inbound/outbound before or after cross-platform persistence?** Like/Announce are stubs that need implementation, but cross-platform persistence is needed for the combined feed.

2. **How should we handle actor portability?** FEP-7628 uses `Move` activity, FEP-1580 uses `migration` collection, FEP-ef61 uses content-addressed IDs.

3. **Should privacy circles use FEP-7502 or FEP-db0e?** FEP-7502 is simpler, FEP-db0e is more complex but supports group-level access control.

4. **What's the priority of NodeInfo?** ✅ Already implemented.

5. **Should we implement a shared inbox now?** ✅ Already implemented.

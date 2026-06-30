# ActivityPub Compliance Review — Bytescape

**Date:** 2026-06-29
**Scope:** W3C ActivityPub spec + Final/Draft FEPs relevant to Bytescape's architecture
**Goal:** Identify gaps, compliance issues, and strategic alignment with fediverse standards

---

## 1. Current Implementation Summary

### What Exists (bytescape-server/src/activitypub/)

| Component | Status | Location |
|-----------|--------|----------|
| Actor endpoint | ✅ | `/@{username}` → `actor.rs` |
| Inbox | ✅ | `/@{username}/inbox` → `inbox.rs` |
| Outbox | ⚠️ Stub | `/@{username}/outbox` → `outbox.rs` |
| Followers collection | ✅ | `/@{username}/followers` → `follow_collections.rs` |
| Following collection | ✅ | `/@{username}/following` → `follow_collections.rs` |
| WebFinger | ✅ | `/.well-known/webfinger` → `webfinger.rs` |
| HTTP Signatures | ✅ | `signatures.rs` (Ed25519) |
| Public Key | ✅ | `#main-key` on actor |
| Follow handler | ⚠️ Partial | Auto-accepts, logs Accept but doesn't deliver |
| Create/Note | ⚠️ Partial | Posts created but not delivered to followers |

### What Does NOT Exist

| Component | W3C Requirement | FEP Reference |
|-----------|-----------------|---------------|
| NodeInfo | SHOULD | FEP-f1d5 (Final), FEP-0151 (Draft) |
| FEDERATION.md | SHOULD | FEP-67ff (Final) |
| Actor Move/Migration | MAY | FEP-7628, FEP-e965, FEP-7952, FEP-1580 (Draft) |
| Portable Objects | MAY | FEP-ef61 (Draft) |
| Object Integrity Proofs | MAY | FEP-8b32 (Draft) |
| Identity Proofs | MAY | FEP-c390 (Draft) |
| Blocked Collection | MAY | FEP-c648 (Draft) |
| Pending Followers | MAY | FEP-4ccd (Draft) |
| Group Federation | MAY | FEP-1b12 (Final) |
| Emoji Reactions | MAY | FEP-c0e0 (Draft) |
| Quote Posts | MAY | FEP-dd4b, FEP-044f (Draft) |
| Reply Collection | MAY | FEP-7458 (Draft) |
| Soft Deletion | MAY | FEP-4f05 (Draft) |
| Capability Discovery | MAY | FEP-844e (Draft) |
| Shared Inbox | SHOULD | W3C §5.6, §7.1.3 |
| Liked Collection | MAY | W3C §5.5 |
| Likes/Shares Collections on Objects | MAY | W3C §5.7, §5.8 |
| Activity Delivery | MUST | W3C §7.1 |
| Accept Activity | MUST | W3C §7.6 |
| Undo Activity | MUST | W3C §7.12 |

---

## 2. W3C ActivityPub Compliance Gaps

### 2.1 Critical (MUST) Gaps

| Gap | Spec Requirement | Impact |
|-----|-----------------|--------|
| **Activity Delivery** | §7.1: Server MUST deliver activities to recipient inboxes | Posts don't federate to followers |
| **Accept Activity** | §7.6: Server MUST send Accept for Follow | Follows auto-accepted but Accept not delivered |
| **Undo Activity** | §7.12: Server MUST handle Undo | Unfollows don't propagate |
| **Outbox POST** | §6.2: Server MUST accept activities at outbox | Outbox is read-only stub |
| **Create Activity wrapping** | §6.2: Server MUST wrap objects in Create | Posts not wrapped in Create for federation |

### 2.2 Important (SHOULD) Gaps

| Gap | Spec Requirement | Impact |
|-----|-----------------|--------|
| **Shared Inbox** | §7.1.3: SHOULD support shared inbox for efficient delivery | No shared inbox endpoint |
| **Liked Collection** | §5.5: Actor MAY have liked collection | Not implemented |
| **Content Negotiation** | §3.2: MUST present AS2 for `application/ld+json` | May not be implemented |
| **Object Dereferencing** | §3.2: GET on object ID must return object | Objects may not be dereferencable |

### 2.3 Recommended (MAY) Gaps

| Gap | FEP/Spec | Strategic Value for Bytescape |
|-----|----------|------------------------------|
| **Actor Migration** | FEP-7628/7952/1580 | HIGH — users can move to/from Bytescape |
| **Portable Objects** | FEP-ef61 | HIGH — objects survive server migration |
| **NodeInfo** | FEP-f1d5/0151 | HIGH — discoverability, software identification |
| **Group Federation** | FEP-1b12 | MEDIUM — forum/community support |
| **Emoji Reactions** | FEP-c0e0 | MEDIUM — cross-platform reactions |
| **Quote Posts** | FEP-dd4b/044f | MEDIUM — reshares with commentary |
| **Soft Deletion** | FEP-4f05 | MEDIUM — tombstones instead of hard delete |
| **Identity Proofs** | FEP-c390 | MEDIUM — verify cross-platform identity |
| **Reply Collection** | FEP-7458 | LOW — thread display |

---

## 3. FEP-by-FEP Analysis

### 3.1 Final FEPs

| FEP | Title | Status | Notes |
|-----|-------|--------|-------|
| **FEP-a4ed** | FEP Process | N/A | Meta-process, not technical |
| **FEP-8fcf** | Followers sync | ❌ Not implemented | Followers list not synced across servers |
| **FEP-f1d5** | NodeInfo | ❌ Not implemented | No `/.well-known/nodeinfo` endpoint |
| **FEP-400e** | Publicly-appendable collections | ❌ Not needed | Not relevant to Bytescape's use case |
| **FEP-e232** | Object Links | ❌ Not implemented | Objects don't have `links` property |
| **FEP-1b12** | Group federation | ❌ Not implemented | Forums use Lemmy/ActivityPub, not native |
| **FEP-521a** | Actor public keys | ✅ Implemented | Ed25519 keys on actor |
| **FEP-67ff** | FEDERATION.md | ❌ Not implemented | No federation documentation |
| **FEP-d556** | WebFinger | ✅ Implemented | `/.well-known/webfinger` works |
| **FEP-ae0c** | Relay protocols | ❌ Not implemented | No relay support |

### 3.2 Draft FEPs (Strategically Relevant)

| FEP | Title | Priority | Rationale |
|-----|-------|----------|-----------|
| **FEP-7628** | Move actor | HIGH | Actor portability is a core Bytescape value prop |
| **FEP-ef61** | Portable Objects | HIGH | Objects must survive server migration |
| **FEP-7952** | Portability Roadmap | HIGH | Strategic alignment with Bytescape's vision |
| **FEP-e965** | Move Activity | HIGH | Migration announcement mechanism |
| **FEP-1580** | Migration Collection | HIGH | Alternative migration mechanism |
| **FEP-73cd** | Migration User Stories | HIGH | Understanding migration use cases |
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

### 4.1 Priority 1: Federation Core (MUST)

**Problem:** Bytescape can receive activities but cannot deliver them. Posts created on Bytescape don't reach followers on other servers.

**Recommendation:** Implement outbound delivery queue:
1. `delivery_queue` table (already exists) — store pending deliveries
2. Worker process — dequeue, HTTP POST to remote inboxes
3. HTTP Signature signing (already implemented)
4. Retry logic with exponential backoff
5. Shared inbox support for efficient delivery

**FEPs addressed:** W3C §7.1, §7.6, §7.12, FEP-8fcf

### 4.2 Priority 2: Actor Portability (HIGH)

**Problem:** Users can't move their identity to/from Bytescape. If Bytescape goes down, their social graph is lost.

**Recommendation:** Implement FEP-7628/7952/1580:
1. `Move` activity — redirect old actor to new actor
2. `alsoKnownAs` on actor — bidirectional migration links
3. `movedTo` on actor — indicates migration target
4. Migration collection — track migration history
5. Update followers when user moves

**FEPs addressed:** FEP-7628, FEP-7952, FEP-e965, FEP-1580, FEP-73cd

### 4.3 Priority 3: NodeInfo & Discoverability (HIGH)

**Problem:** Other servers can't discover Bytescape's software type, version, or capabilities.

**Recommendation:** Implement FEP-f1d5/0151:
1. `/.well-known/nodeinfo` — links to NodeInfo document
2. `/nodeinfo/2.0` — software name, version, protocols, capabilities
3. `FEDERATION.md` — document federation policies

**FEPs addressed:** FEP-f1d5, FEP-0151, FEP-67ff

### 4.4 Priority 4: Portable Objects (HIGH)

**Problem:** Objects are tied to Bytescape's server. If the server changes domain, all object IDs break.

**Recommendation:** Implement FEP-ef61:
1. Use content-addressed IDs (hash-based) for portability
2. Support `alsoKnownAs` on objects
3. Implement object migration on actor move
4. Sign objects with actor's key (FEP-8b32)

**FEPs addressed:** FEP-ef61, FEP-8b32, FEP-c390

### 4.5 Priority 5: Privacy & Access Control (MEDIUM)

**Problem:** Privacy circles can't be enforced across federation. Private posts have no mechanism.

**Recommendation:**
1. Implement FEP-7502 (limiting visibility to authenticated actors)
2. Implement FEP-db0e (non-public group authentication)
3. Use `bto`/`bcc` for private addressing (W3C §6.1)
4. Implement Blocked Collection (FEP-c648)

**FEPs addressed:** FEP-7502, FEP-db0e, FEP-c648, FEP-4ccd

### 4.6 Priority 6: Content Interoperability (MEDIUM)

**Problem:** Some content types don't federate properly.

**Recommendation:**
1. Emoji Reactions (FEP-c0e0) — federate emoji reactions as `EmojiReact` activities
2. Quote Posts (FEP-dd4b) — implement `quoteUrl` property
3. Reply Collection (FEP-7458) — expose `replies` collection on posts
4. Soft Deletion (FEP-4f05) — send `Delete` with tombstone, not hard delete

**FEPs addressed:** FEP-c0e0, FEP-dd4b, FEP-044f, FEP-7458, FEP-4f05

---

## 5. Strategic Alignment

### 5.1 Bytescape's Unique Value vs. FEPs

| Bytescape Feature | Relevant FEP | Alignment |
|-------------------|--------------|-----------|
| Import from walled gardens | FEP-7952 (Portability Roadmap) | ✅ Strong — import is Bytescape's killer feature |
| Cross-platform identity | FEP-c390 (Identity Proofs) | ✅ Strong — link Bluesky/Mastodon/Lemmy |
| Privacy circles | FEP-7502, FEP-db0e | ⚠️ Partial — local-only, no federation |
| Custom profiles | FEP-fb2a (Actor metadata) | ⚠️ Partial — not federated |
| E2EE DMs | N/A (custom protocol) | ❌ Not standardized |

### 5.2 Gaps That Hurt Bytescape's Mission

1. **Actor Migration** — Users who import their history should be able to move it to another server. Without FEP-7628, they're locked into Bytescape.

2. **Portable Objects** — Imported posts should survive server migration. Without FEP-ef61, they're tied to Bytescape's domain.

3. **Identity Proofs** — Cross-platform identity linking (Bluesky, Mastodon) should be verifiable. Without FEP-c390, it's just claims.

### 5.3 Gaps That Don't Hurt Bytescape's Mission

1. **Group Federation** — Forums are handled by Lemmy/PieFed, not native Bytescape
2. **Relay Protocols** — Bytescape doesn't need relay support
3. **Publicly-appendable Collections** — Not relevant to Bytescape's use case

---

## 6. Recommended Sprint Sequence

### Sprint A: Federation Core (MUST)
- Outbound delivery queue + worker
- HTTP Signature delivery to remote inboxes
- Accept/Follow/Undo activity delivery
- Create activity wrapping for posts

### Sprint B: NodeInfo & Documentation
- NodeInfo endpoint
- FEDERATION.md
- Software identification

### Sprint C: Actor Portability
- Move activity support
- alsoKnownAs/movedTo on actor
- Migration collection
- Update followers on move

### Sprint D: Portable Objects
- Content-addressed object IDs
- Object migration on actor move
- Object integrity proofs

### Sprint E: Privacy & Access Control
- Authenticated visibility (FEP-7502)
- Non-public group auth (FEP-db0e)
- Blocked collection (FEP-c648)
- Pending followers (FEP-4ccd)

### Sprint F: Content Interoperability
- Emoji reactions (FEP-c0e0)
- Quote posts (FEP-dd4b)
- Reply collection (FEP-7458)
- Soft deletion (FEP-4f05)

---

## 7. Questions for Discussion

1. **Should we implement federation core before or after the BMAD scenarios?** Federation is a prerequisite for any cross-server interaction, but the current localhost development doesn't need it.

2. **How should we handle actor portability?** FEP-7628 uses `Move` activity, FEP-1580 uses `migration` collection, FEP-ef61 uses content-addressed IDs. Which approach fits Bytescape?

3. **Should privacy circles use FEP-7502 or FEP-db0e?** FEP-7502 is simpler (authenticated actors only), FEP-db0e is more complex but supports group-level access control.

4. **What's the priority of NodeInfo?** It's easy to implement and improves discoverability, but doesn't directly impact user experience.

5. **Should we implement a shared inbox now?** It's more efficient for delivery but adds complexity.

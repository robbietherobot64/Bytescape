---
stepsCompleted: [1, 2, 3]
inputDocuments:
  - docs/architecture-backend.md
  - docs/integration-architecture.md
  - docs/activitypub-compliance-review.md
  - docs/adversarial-review-2026-07-02.md
  - docs/engine-status-and-sprint-plan.md
  - PRD (archived at bytescape-archive/_bmad-output/prds/prd-bytescape-2026-05-28/prd.md)
  - FEP-ef61 (Portable Objects) — https://codeberg.org/fediverse/fep/src/branch/main/fep/ef61/fep-ef61.md
  - did:web Method Specification — https://w3c-ccg.github.io/did-method-web/
  - AT Protocol DID spec — https://atproto.com/specs/did
  - AT Protocol Handle spec — https://atproto.com/specs/handle
  - W3C DID Core — https://www.w3.org/TR/did-core/
  - FEP-8b32 (Object Integrity Proofs) — https://codeberg.org/fediverse/fep/src/branch/main/fep/8b32/fep-8b32.md
workflowType: architecture
project_name: Bytescape
user_name: Rob
date: 2026-07-03
status: DECISION
---

# Architecture Decision: Unified DID Identity

## Context

Bytescape needs to support both ActivityPub and AT Protocol natively, with future extensibility to other protocols. The previous ad-hoc account linking model (username + JWT + linked_accounts table) does not provide a coherent identity layer. A skeleton ActivityPub server exists but is not functional as a real instance. No AT Protocol PDS or per-user DID exists.

This document defines the target identity architecture and the phased plan to achieve it.

## Decision

**Unified DID Identity** using W3C DID standards as the foundation:

Every Bytescape user has DIDs that serve as identity anchors across all supported protocols. The DID documents contain protocol-specific verification methods and service endpoints. Each protocol reads the parts it needs.

### Three-Layer Identity Architecture

**Layer 1: Instance Identity** — `did:web:bytescape.social`

The Bytescape server itself has a DID document at `https://bytescape.social/.well-known/did.json` identifying it as a PDS and AP gateway. This is the server's identity, not any individual user.

**Layer 2: Per-User AP Identity** — `did:web:bytescape.social:u:username`

Each user gets a path-based did:web DID (W3C standard, no wildcard DNS needed):
- DID: `did:web:bytescape.social:u:username`
- Document: `https://bytescape.social/u/username/did.json`
- Used for FEP-ef61 ActivityPub: `ap://did:web:bytescape.social:u:username/actor`
- Served via gateway: `https://bytescape.social/.well-known/apgateway/did:web:bytescape.social:u:username/actor`
- Backward compatible HTTP(S) URI: `https://bytescape.social/u/username` (works with existing AP)
- Ed25519 keypair for FEP-8b32 integrity proofs

**Layer 3: Per-User AT Protocol Identity** — `did:plc:xxx` (Phase 4, deferred)

Each user gets a did:plc registered on plc.directory with PDS = bytescape.social. AT Protocol only supports hostname-level did:web (not path-based), so did:plc is required for per-user AT identity with portability.

- DID: `did:plc:xxx`
- PDS: `bytescape.social` (via DID document service endpoint)
- Handle: `user.bytescape.social` (resolved via `/.well-known/atproto-did`)
- alsoKnownAs: links to `did:web:bytescape.social:u:username` (AP identity)
- Rotation keys for PDS migration (portability)

**Layer 4: External Account Linking** (additive, not identity)

Mastodon, Bluesky, and Lemmy linked accounts are bindings for cross-posting and follow import. They are NOT the identity — they connect external accounts to the Bytescape DID identity.

### Why did:web for AP identity

- **W3C standard** — not waiting for FEP approval, using the existing standard
- **Path-based per-user DIDs** — `did:web:bytescape.social:u:username` → `https://bytescape.social/u/username/did.json` (no wildcard DNS or SSL needed)
- **Human-readable** — DIDs contain the domain and username
- **Self-hosted** — Bytescape serves the DID documents, no external registry
- **Updatable** — edit the JSON file to rotate keys or add services

### Why did:plc for AT Protocol identity (Phase 4)

- AT Protocol only supports hostname-level did:web (not path-based)
- did:plc provides portability via rotation keys (can migrate PDS)
- Registered on plc.directory (verifiable data registry)
- Required for full AT Protocol PDS operation

### Shared keypair

One Ed25519 keypair per user, used across both protocols:
- FEP-8b32 integrity proofs (ActivityPub via FEP-ef61)
- AT Protocol signing (Multikey format)

## Architecture Diagram

```
┌────────────────────────────────────────────────────────────────┐
│                     BYTESCAPE INSTANCE                          │
│                                                                │
│  did:web:bytescape.social → /.well-known/did.json              │
│    service #atproto_pds → https://bytescape.social (PDS)       │
│    service #ap_gateway  → https://bytescape.social (gateway)   │
│    verificationMethod: instance signing key                    │
└────────────────────────────────────────────────────────────────┘
       │                                          │
       │ serves per-user DID docs                  │ serves AT repos
       ▼                                          ▼
┌──────────────────────────┐     ┌──────────────────────────────┐
│  Per-User AP Identity     │     │  Per-User AT Identity        │
│  (FEP-ef61)               │     │  (Phase 4)                   │
│                           │     │                              │
│  did:web:bytescape.       │     │  did:plc:xxx                 │
│    social:u:username      │     │  PDS: bytescape.social       │
│                           │     │  Handle: user.bytescape.soc  │
│  /u/username/did.json     │     │  alsoKnownAs:                │
│                           │     │    at://user.bytescape.soc    │
│  ap://did:web:bytescape.  │     │    did:web:bytescape.social  │
│    social:u:username/     │     │      :u:username             │
│    actor                  │     │                              │
│                           │     │  Rotation keys → portable    │
│  Gateway: /.well-known/   │     │                              │
│    apgateway               │     │                              │
│                           │     │                              │
│  Key: Ed25519 (shared)    │     │  Key: same Ed25519           │
└──────────────────────────┘     └──────────────────────────────┘
       │                                          │
       └──────────── alsoKnownAs link ─────────────┘
                          (Phase 5)

┌────────────────────────────────────────────────────────────────┐
│  External Accounts (additive, NOT identity)                   │
│  Mastodon → cross-post, import follows                          │
│  Bluesky → cross-post, import follows                           │
│  Lemmy   → cross-post, import communities                      │
└────────────────────────────────────────────────────────────────┘
```

## DID Document Examples

### Instance DID document (did:web:bytescape.social)

Served at `https://bytescape.social/.well-known/did.json`:

```json
{
  "@context": ["https://www.w3.org/ns/did/v1"],
  "id": "did:web:bytescape.social",
  "verificationMethod": [{
    "id": "did:web:bytescape.social#instance-key",
    "type": "Multikey",
    "controller": "did:web:bytescape.social",
    "publicKeyMultibase": "zQ3sh..."
  }],
  "service": [
    {
      "id": "did:web:bytescape.social#atproto_pds",
      "type": "AtprotoPersonalDataServer",
      "serviceEndpoint": "https://bytescape.social"
    },
    {
      "id": "did:web:bytescape.social#ap_gateway",
      "type": "ActivityPubGateway",
      "serviceEndpoint": "https://bytescape.social"
    }
  ]
}
```

### Per-user AP DID document (did:web:bytescape.social:u:username)

Served at `https://bytescape.social/u/username/did.json`:

```json
{
  "@context": ["https://www.w3.org/ns/did/v1"],
  "id": "did:web:bytescape.social:u:username",
  "alsoKnownAs": [
    "did:plc:xxx"
  ],
  "verificationMethod": [{
    "id": "did:web:bytescape.social:u:username#ap",
    "type": "Multikey",
    "controller": "did:web:bytescape.social:u:username",
    "publicKeyMultibase": "zQ3sh..."
  }],
  "service": [{
    "id": "did:web:bytescape.social:u:username#ap_gateway",
    "type": "ActivityPubGateway",
    "serviceEndpoint": "https://bytescape.social"
  }]
}
```

### Per-user AT DID document (did:plc:xxx) — Phase 4

Registered on plc.directory:

```json
{
  "@context": ["https://www.w3.org/ns/did/v1"],
  "id": "did:plc:xxx",
  "alsoKnownAs": [
    "at://user.bytescape.social",
    "did:web:bytescape.social:u:username"
  ],
  "verificationMethod": [{
    "id": "did:plc:xxx#atproto",
    "type": "Multikey",
    "controller": "did:plc:xxx",
    "publicKeyMultibase": "zQ3sh..."
  }],
  "service": [{
    "id": "did:plc:xxx#atproto_pds",
    "type": "AtprotoPersonalDataServer",
    "serviceEndpoint": "https://bytescape.social"
  }]
}
```

### AP Actor document (FEP-ef61 portable)

```json
{
  "@context": [
    "https://www.w3.org/ns/activitystreams",
    "https://w3id.org/security/data-integrity/v1",
    "https://w3id.org/fep/ef61"
  ],
  "type": "Person",
  "id": "ap://did:web:bytescape.social:u:username/actor",
  "inbox": "ap://did:web:bytescape.social:u:username/actor/inbox",
  "outbox": "ap://did:web:bytescape.social:u:username/actor/outbox",
  "gateways": ["https://bytescape.social"],
  "proof": {
    "type": "DataIntegrityProof",
    "cryptosuite": "eddsa-jcs-2022",
    "verificationMethod": "did:web:bytescape.social:u:username#ap",
    "proofPurpose": "assertionMethod",
    "proofValue": "..."
  }
}
```

## Phased Build Plan

### Phase 0: Tunnel (immediate, ~1 day)
- Set up Cloudflare tunnel → real HTTPS URL for localhost:8080
- Configure DOMAIN env to tunnel URL
- Enables real AP federation testing with live instances
- No code changes needed, just infrastructure

### Phase 1: AP Real Instance (1 sprint)
- Fix actor documents to use real domain (not localhost:8080)
- Fix WebFinger to use real domain
- Serve instance DID document at /.well-known/did.json
- Verify HTTP Signatures work with real keypairs
- Test: follow a Mastodon account from Bytescape → post appears in their inbox
- Test: Mastodon account follows Bytescape user → their posts appear in our feed
- Test: likes, replies, boosts federate both directions
- Uses traditional AP (actor URLs, HTTP Signatures) — no FEP-ef61 yet

### Phase 2: AT Protocol Service Account (1-2 cards)
- Create @bytescape.bsky.social account on bsky.social PDS
- Get app password for authenticated API access
- Use service account to authenticate getTimeline, getFeed, searchPosts
- Bluesky feeds, timeline, and search all work via authenticated service account
- NOT per-user AT identity — service account for feed access only
- Solves the immediate "no Bluesky content in feed" problem

### Phase 3: FEP-ef61 + did:web Per-User AP Identity (DEFERRED)
- Deferred until IETF ATP working group resolves the ap:// URI syntax issue
  (see https://bnewbold.leaflet.pub/3mph4hzvbdc2v)
- ap:// URIs with DIDs in authority position are not valid RFC-3986 URIs
  (same issue as at:// URIs) — bnewbold's article documents this
- IETF target: rough consensus by November 2026 (IETF 127)
- Until then: API content import (Phases 1.5, 2.5) is sufficient for migration
- When unblocked: implement /.well-known/apgateway, per-user did:web DID documents,
  FEP-8b32 integrity proofs, portable ap:// object IDs
- HTTPS gateway URIs (https://bytescape.social/.well-known/apgateway/...) are valid
  and work as backward-compatible fallback regardless of ap:// syntax resolution

### Phase 4: Full AT Protocol PDS (2-3 sprints)
- Register did:plc per user on plc.directory
- Host AT repos (user data repositories with signed commits)
- Implement PDS XRPC endpoints (com.atproto.sync.*, com.atproto.repo.*)
- Handle resolution via /.well-known/atproto-did (HTTPS method)
- Each user has a real AT Protocol identity with PDS = bytescape.social
- Users can migrate to another PDS via rotation keys
- did:plc document's alsoKnownAs links to did:web:bytescape.social:u:username

### Phase 1.5: Mastodon Content Import (1 sprint)
- Fetch all user statuses via Mastodon OAuth API (GET /api/v1/accounts/:id/statuses, paginate)
- Import posts into Bytescape with original timestamps, media URLs, metadata
- Fetch following list, import as follows
- Fetch bookmarks, import
- NOT a real migration (identity stays on old instance) — content import only
- Can be combined with Phase 1 (AP real instance enables Move activity for follower migration)

### Phase 2.5: Bluesky Content Import (1 sprint)
- Fetch user's entire repo via com.atproto.sync.getRepo (public API, no auth needed for public repos)
- Parse repo records (posts, follows, likes, media)
- Import into Bytescape database with original timestamps and metadata
- NOT a real migration (DID still points to bsky.social PDS) — content import only
- User can cross-post going forward from Bytescape

### Phase 5: Unified Identity Linking (1 sprint)
- Link did:web:bytescape.social:u:username (AP) + did:plc:xxx (AT) via alsoKnownAs
- Shared Ed25519 keypair across both protocols
- Cross-protocol actions: post to both AP and AT simultaneously
- Unified follow: follow across protocols
- Unified reactions: likes/upvotes federate to correct protocol
- Investigate did:web subdomain per user as unified method (if AT Protocol adds support)

### Phase 6: Account Migration Wizard (1-2 sprints)

The holy grail — full account migration from Mastodon and Bluesky to Bytescape.

**Mastodon Migration (identity + content):**
- Content: already imported via Phase 1.5 (API export → Bytescape)
- Followers: AP `Move` activity (FEP-c390, implemented by Mastodon) — old account sends Move to all followers, they auto-refollow at Bytescape
- Old account: marked as "moved" (redirects to Bytescape actor)
- Posts: get new IDs on Bytescape (AP limitation — posts are not portable by default). FEP-ef61 portable objects (Phase 3) could make them portable in the future.
- Limitation: full post ID preservation requires FEP-ef61 adoption by other instances

**Bluesky Migration (complete, lossless):**
- AT Protocol was designed for this — it's a protocol-level operation, not a hack
- Process:
  1. Bytescape fetches user's repo from bsky.social PDS (`com.atproto.sync.getRepo`)
  2. Bytescape imports the repo (all posts, follows, likes, media — signed, verifiable)
  3. DID document on plc.directory is updated (via rotation keys) to point PDS = bytescape.social
  4. Handle updated to `user.bytescape.social` (via `/.well-known/atproto-did`)
  5. Same DID, same identity, ALL data preserved — the network sees no discontinuity
- This is the true holy grail — complete, lossless, identity-preserving migration
- Requires Phase 4 (full PDS) to be complete

**Migration UI:**
- "Migrate your account to Bytescape" wizard
- Step 1: Choose platform (Mastodon/Bluesky)
- Step 2: Authenticate with old account (OAuth)
- Step 3: Review what will be migrated (posts, follows, followers, media)
- Step 4: Confirm migration
- Step 5: Old account handling (redirect for Mastodon, DID update for Bluesky)
- Post-migration: user is now a full Bytescape citizen with all their history

## Constraints

- All implementations must be spec-compliant (W3C DID Core, did:web method, FEP-ef61, AT Protocol specs)
- No fake/hacky implementations — real federated actions only
- Backward compatibility with existing AP implementations (Mastodon, GoToSocial, Lemmy) via gateway HTTP(S) URIs
- Handle resolution via HTTPS /.well-known/atproto-did (not DNS TXT)
- Production domain: bytescape.social
- Dev testing: Cloudflare tunnel for real HTTPS
- Open-source only — no proprietary dependencies
- did:web path-based per-user DIDs (not subdomain) to avoid wildcard DNS/SSL complexity

## What Already Exists (verified 2026-07-02)

- ap_actors table (1 entry, has public_key column)
- ActivityPub handlers: Follow (inbound+outbound), Create (inbound+outbound), Delete (inbound), Undo(Follow), Like (inbound+outbound), Announce (outbound)
- Delivery queue with worker (exponential backoff, max 5 retries)
- WebFinger endpoint
- NodeInfo endpoint
- Actor documents served at /@username
- Outbox POST handler (C2S)
- Bluesky integration: linked_accounts, OAuth/app password, XRPC API calls
- Mastodon integration: linked_accounts, OAuth, REST API calls
- Lemmy integration: linked_accounts, JWT, REST API calls

## What Does NOT Exist

- No DID document serving (no /.well-known/did.json, no /u/{username}/did.json)
- No FEP-ef61 gateway endpoint (no /.well-known/apgateway)
- No FEP-8b32 integrity proofs
- No did:plc registration
- No PDS implementation (no repo hosting, no sync, no XRPC PDS endpoints)
- No per-user DID of any method
- Domain is localhost:8080 (not configurable to real domain)

## References

- [did:web Method Specification](https://w3c-ccg.github.io/did-method-web/) — W3C Community Draft
- [FEP-ef61: Portable Objects](https://codeberg.org/fediverse/fep/src/branch/main/fep/ef61/fep-ef61.md) — silverpill, DRAFT
- [AT Protocol DID spec](https://atproto.com/specs/did)
- [AT Protocol Handle spec](https://atproto.com/specs/handle)
- [AT Protocol Overview](https://atproto.com/guides/overview)
- [W3C DID Core](https://www.w3.org/TR/did-core/) — W3C Recommendation
- [FEP-8b32: Object Integrity Proofs](https://codeberg.org/fediverse/fep/src/branch/main/fep/8b32/fep-8b32.md)
- [DID PLC Method](https://github.com/did-method-plc/did-method-plc)
- [FEP-ae97: Client-side activity signing](https://codeberg.org/fediverse/fep/src/branch/main/fep/ae97/fep-ae97.md)
- [FEP-fe34: Origin-based security model](https://codeberg.org/fediverse/fep/src/branch/main/fep/fe34/fep-fe34.md)
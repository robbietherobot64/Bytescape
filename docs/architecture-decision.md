---
stepsCompleted: [1, 2]
inputDocuments:
  - docs/architecture-backend.md
  - docs/integration-architecture.md
  - docs/activitypub-compliance-review.md
  - docs/adversarial-review-2026-07-02.md
  - docs/engine-status-and-sprint-plan.md
  - PRD (archived at bytescape-archive/_bmad-output/prds/prd-bytescape-2026-05-28/prd.md)
  - FEP-ef61 (Portable Objects)
  - AT Protocol DID spec (atproto.com/specs/did)
  - AT Protocol Handle spec (atproto.com/specs/handle)
  - W3C DID Core (w3.org/TR/did-core/)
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

**Unified DID Identity:** Every Bytescape user has one DID that serves as the identity anchor across all supported protocols. The DID document contains protocol-specific verification methods and service endpoints. Each protocol reads the parts it needs.

- **ActivityPub:** Uses FEP-ef61 (Portable Objects) with `ap://did:xxx/path` URIs served via `/.well-known/apgateway` gateway endpoint. Backward-compatible HTTP(S) URIs provided for existing AP implementations.
- **AT Protocol:** Uses the DID directly (did:plc or did:web) with PDS service endpoint in the DID document. Bytescape operates as a PDS hosting user repositories.
- **Shared keypair:** One Ed25519 keypair per user, used for both FEP-ef61 integrity proofs (AP) and AT Protocol signing.
- **External account linking (Mastodon/Bluesky/Lemmy):** Additive bindings, NOT the identity. Connect external accounts for cross-posting and follow import.

## DID Method Strategy

There is a tension between FEP-ef61 and AT Protocol DID method requirements:

| Requirement | FEP-ef61 | AT Protocol |
|-------------|----------|-------------|
| MUST support | did:key | did:plc |
| Other methods | did:web (being considered) | did:web (hostname-level only) |
| Per-user | Yes (did:key is generative) | Yes (did:plc per user) |

**Resolution:** Use `did:key` for FEP-ef61 AP identity (generative, no registration needed) and `did:plc` for AT Protocol identity (registered on plc.directory, PDS = bytescape.social). Link them via `alsoKnownAs` in the did:plc document. Long-term, investigate `did:web` as a unified method if FEP-ef61 implementations add support.

## Architecture Diagram

```
┌──────────────────────────────────────────────────────────┐
│                    BYTESCAPE USER                         │
│                                                          │
│  DID: did:key:xxx (AP/FEP-ef61)                          │
│  DID: did:plc:xxx (AT Protocol)                          │
│  Linked via alsoKnownAs                                  │
│                                                          │
│  ┌─────────────────┐     ┌────────────────────────────┐ │
│  │ ActivityPub     │     │ AT Protocol                 │ │
│  │ (FEP-ef61)      │     │                             │ │
│  │                 │     │                             │ │
│  │ ap://did:key:   │     │ did:plc:xxx                 │ │
│  │   xxx/actor     │     │ PDS: bytescape.social       │ │
│  │                 │     │ Handle: user.bytescape.     │ │
│  │ Gateway:        │     │        social               │ │
│  │ /.well-known/   │     │                             │ │
│  │ apgateway       │     │ Repo hosted at PDS          │ │
│  │                 │     │                             │ │
│  │ Proof: Ed25519  │     │ Signing: same Ed25519       │ │
│  │ (FEP-8b32)      │     │                             │ │
│  └─────────────────┘     └────────────────────────────┘ │
│                                                          │
│  Backward compat AP URI:                                 │
│    https://bytescape.social/.well-known/apgateway/       │
│      did:key:xxx/actor                                   │
│                                                          │
│  External accounts (additive):                           │
│    Mastodon → cross-post, import follows                 │
│    Bluesky → cross-post, import follows                  │
│    Lemmy → cross-post, import communities                │
└──────────────────────────────────────────────────────────┘
```

## DID Document Structure (did:plc)

```json
{
  "@context": ["https://www.w3.org/ns/did/v1"],
  "id": "did:plc:xxx",
  "alsoKnownAs": [
    "at://user.bytescape.social",
    "did:key:z6MkrJVnaZkeFzdQyMZu1cgjg7k1pZZ6pvBQ7XJPt4swbTQ2"
  ],
  "verificationMethod": [
    {
      "id": "did:plc:xxx#atproto",
      "type": "Multikey",
      "controller": "did:plc:xxx",
      "publicKeyMultibase": "zQ3sh..."
    }
  ],
  "service": [
    {
      "id": "did:plc:xxx#atproto_pds",
      "type": "AtprotoPersonalDataServer",
      "serviceEndpoint": "https://bytescape.social"
    }
  ]
}
```

## AP Actor Document (FEP-ef61 portable)

```json
{
  "@context": [
    "https://www.w3.org/ns/activitystreams",
    "https://w3id.org/security/data-integrity/v1",
    "https://w3id.org/fep/ef61"
  ],
  "type": "Person",
  "id": "ap://did:key:z6MkrJVnaZkeFzdQyMZu1cgjg7k1pZZ6pvBQ7XJPt4swbTQ2/actor",
  "inbox": "ap://did:key:z6MkrJVnaZkeFzdQyMZu1cgjg7k1pZZ6pvBQ7XJPt4swbTQ2/actor/inbox",
  "outbox": "ap://did:key:z6MkrJVnaZkeFzdQyMZu1cgjg7k1pZZ6pvBQ7XJPt4swbTQ2/actor/outbox",
  "gateways": ["https://bytescape.social"],
  "proof": {
    "type": "DataIntegrityProof",
    "cryptosuite": "eddsa-jcs-2022",
    "verificationMethod": "did:key:z6MkrJVnaZkeFzdQyMZu1cgjg7k1pZZ6pvBQ7XJPt4swbTQ2#z6MkrJVnaZkeFzdQyMZu1cgjg7k1pZZ6pvBQ7XJPt4swbTQ2",
    "proofPurpose": "assertionMethod",
    "proofValue": "..."
  }
}
```

## Phased Build Plan

### Phase 0: Tunnel (immediate)
- Set up Cloudflare tunnel → real HTTPS URL for localhost:8080
- Configure DOMAIN env to tunnel URL
- Enables real AP federation testing with live instances
- No code changes needed, just infrastructure

### Phase 1: AP Real Instance (1 sprint)
- Fix actor documents to use real domain (not localhost:8080)
- Fix WebFinger to use real domain
- Verify HTTP Signatures work with real keypairs
- Test: follow a Mastodon account from Bytescape → post appears in their inbox
- Test: Mastodon account follows Bytescape user → their posts appear in our feed
- Test: likes, replies, boosts federate both directions

### Phase 2: AT Protocol Service Account (1-2 cards)
- Create @bytescape.bsky.social account on bsky.social PDS
- Get app password for API access
- Use service account to authenticate getTimeline, getFeed, searchPosts
- Bluesky feeds, timeline, and search all work via authenticated service account
- NOT per-user AT identity — service account for feed access only
- Solves the immediate "no Bluesky content in feed" problem

### Phase 3: FEP-ef61 Portable AP Identity (1-2 sprints)
- Implement /.well-known/apgateway endpoint
- Each user gets did:key (generative from Ed25519 keypair, no registration needed)
- AP actors served as ap://did:key:xxx/actor via gateway
- Backward compatible HTTP(S) URIs for existing AP implementations
- FEP-8b32 integrity proofs on all objects
- Users get portable AP identity (can migrate to another gateway)

### Phase 4: Full AT Protocol PDS (2-3 sprints)
- Register did:plc per user on plc.directory
- Host AT repos (user data repositories with signed commits)
- Implement PDS XRPC endpoints (com.atproto.sync.*, com.atproto.repo.*)
- Handle resolution via /.well-known/atproto-did (HTTPS method)
- Each user has a real AT Protocol identity with PDS = bytescape.social
- Users can migrate to another PDS via rotation keys

### Phase 5: Unified Identity Linking (1 sprint)
- Link did:key (AP) and did:plc (AT) per user via alsoKnownAs
- Shared Ed25519 keypair across both protocols
- Cross-protocol actions: post to both AP and AT simultaneously
- Unified follow: follow across protocols
- Unified reactions: likes/upvotes federate to correct protocol
- Investigate did:web as unified method if FEP-ef61 support matures

## Constraints

- All implementations must be spec-compliant (W3C ActivityPub, FEP-ef61, AT Protocol specs)
- No fake/hacky implementations — real federated actions only
- Backward compatibility with existing AP implementations (Mastodon, GoToSocial, Lemmy)
- Handle resolution via HTTPS /.well-known/atproto-did (not DNS TXT)
- Production domain: bytescape.social
- Dev testing: Cloudflare tunnel for real HTTPS
- Open-source only — no proprietary dependencies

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

- No DID document serving (no /.well-known/did.json)
- No DID:plc registration
- No PDS implementation (no repo hosting, no sync, no XRPC PDS endpoints)
- No FEP-ef61 gateway endpoint (no /.well-known/apgateway)
- No FEP-8b32 integrity proofs
- No per-user DID of any method
- Domain is localhost:8080 (not configurable to real domain)

## References

- [FEP-ef61: Portable Objects](https://codeberg.org/fediverse/fep/src/branch/main/fep/ef61/fep-ef61.md)
- [AT Protocol DID spec](https://atproto.com/specs/did)
- [AT Protocol Handle spec](https://atproto.com/specs/handle)
- [W3C DID Core](https://www.w3.org/TR/did-core/)
- [FEP-8b32: Object Integrity Proofs](https://codeberg.org/fediverse/fep/src/branch/main/fep/8b32/fep-8b32.md)
- [AT Protocol Overview](https://atproto.com/guides/overview)
- [DID PLC Method](https://github.com/did-method-plc/did-method-plc)
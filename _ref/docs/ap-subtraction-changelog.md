# AP Subtraction Changelog

**Date:** 2026-07-31
**Scope:** Complete removal of ActivityPub federation from Bytescape
**Result:** AT Protocol only, with Mastodon as open web client (REST API only, no federation)

---

## Overview

Sprints 1-5 completed the **AP Subtraction** — the complete removal of ActivityPub federation from the Bytescape codebase. The project is now AT Protocol only, with Mastodon supported as an open web client via REST API for cross-posting and content aggregation.

**Why this was done:**
- Single-protocol focus reduces complexity
- AT Protocol provides better portability and data sovereignty
- Mastodon integration via REST API is simpler and more reliable
- No need to maintain two federation protocols
- Cleaner architecture for future development

**What Mastodon integration remains:**
- OAuth flow for cross-posting (posts, boosts, favorites)
- Follow/hashtag import from Mastodon
- Feed aggregation from Mastodon REST API
- Media upload to Mastodon

**What was removed:**
- ActivityPub federation (inbox, outbox, delivery, HTTP Signatures, WebFinger, NodeInfo)
- AP identity layer (ActivityPubGateway service endpoint)
- Lemmy integration (JWT auth, community features)
- AP federation dependencies (rsa, http-signature-normalization)

---

## Sprint 1: Sever AP Routes, Delete Lemmy OAuth, Add Mastodon Reblog

**Date:** 2026-07-28
**Duration:** 1 day
**Status:** ✅ Complete

### Changes Made

#### 1. Severed AP Routes
- **File:** `src/routes/mod.rs`
- **Change:** Removed all ActivityPub route registrations
- **Impact:** AP endpoints no longer accessible

#### 2. Deleted Lemmy OAuth
- **File:** `src/oauth/lemmy.rs`
- **Change:** Deleted entire file (Lemmy JWT authentication)
- **Impact:** Lemmy integration no longer supported

#### 3. Added Mastodon Reblog
- **File:** `src/oauth/mastodon.rs`
- **Change:** Added reblog/boost functionality via Mastodon REST API
- **Impact:** Users can now boost/reblog Mastodon posts

### Files Modified
- `src/routes/mod.rs` — Removed AP route registrations
- `src/oauth/lemmy.rs` — Deleted
- `src/oauth/mastodon.rs` — Added reblog functionality

### Files Deleted
- `src/oauth/lemmy.rs`

### Testing
- [x] Server starts without AP routes
- [x] Mastodon reblog functionality works
- [x] No regression in existing features

---

## Sprint 2: Remove AP Identity/DID Layer

**Date:** 2026-07-29
**Duration:** 1 day
**Status:** ✅ Complete

### Changes Made

#### 1. Removed ActivityPubGateway Service Endpoint
- **File:** `src/services/activitypub_gateway.rs`
- **Change:** Deleted entire file (AP identity resolution)
- **Impact:** No AP identity resolution

#### 2. Removed AP Identity Types
- **File:** `src/types/activitypub.rs`
- **Change:** Deleted AP-specific types (ApActivity, ApObject, etc.)
- **Impact:** No AP type definitions

#### 3. Cleaned AP References from Identity Module
- **File:** `src/identity.rs`
- **Change:** Removed AP-specific identity handling
- **Impact:** Identity module now AT Protocol only

### Files Modified
- `src/identity.rs` — Removed AP identity handling
- `src/types/mod.rs` — Removed AP type exports

### Files Deleted
- `src/services/activitypub_gateway.rs`
- `src/types/activitypub.rs`

### Testing
- [x] Identity module works with AT Protocol only
- [x] No AP identity resolution errors
- [x] No regression in existing features

---

## Sprint 3: Clean Feed Aggregator (Remove Dead Lemmy Tombstones)

**Date:** 2026-07-29
**Duration:** 1 day
**Status:** ✅ Complete

### Changes Made

#### 1. Removed Dead Lemmy Tombstones
- **File:** `src/api/feed.rs`
- **Change:** Removed ~290 lines of dead Lemmy-related code
- **Impact:** Feed aggregator cleaned up

#### 2. Removed Lemmy Feed Integration
- **File:** `src/api/feed.rs`
- **Change:** Removed Lemmy community feed fetching
- **Impact:** No Lemmy content in feed

#### 3. Cleaned Feed Aggregator
- **File:** `src/api/feed.rs`
- **Change:** Removed unused imports and functions
- **Impact:** Cleaner, more maintainable code

### Lines Removed
- ~290 lines of dead Lemmy-related code

### Files Modified
- `src/api/feed.rs` — Removed dead code, cleaned imports

### Testing
- [x] Feed aggregator works without Lemmy content
- [x] No dead code references
- [x] No regression in existing features

---

## Sprint 4: Excise AP Federation Modules

**Date:** 2026-07-30
**Duration:** 2 days
**Status:** ✅ Complete

### Changes Made

#### 1. Removed AP Federation Modules
- **File:** `src/activitypub/` (entire directory)
- **Change:** Deleted all AP module files (inbox, outbox, delivery, signatures, webfinger, nodeinfo, actor, activities, types)
- **Impact:** Complete AP federation removal

#### 2. Removed AP Dependencies
- **File:** `Cargo.toml`
- **Change:** Removed `rsa` and `http-signature-normalization` crates
- **Impact:** No AP cryptographic dependencies

#### 3. Created Migration 053
- **File:** `migrations/053_drop_ap_tables.sql`
- **Change:** SQL migration to drop AP-related tables
- **Impact:** AP tables removed from database

#### 4. Archived FEDERATION.md
- **File:** `docs/FEDERATION.md`
- **Change:** Archived to `docs/archived/FEDERATION.md.archived`
- **Impact:** AP documentation archived

#### 5. Removed fetch_ap_outbox_events
- **File:** `src/api/feed.rs`
- **Change:** Removed AP outbox event fetching
- **Impact:** No AP content in feed

### Files Deleted
- `src/activitypub/inbox.rs`
- `src/activitypub/outbox.rs`
- `src/activitypub/delivery.rs`
- `src/activitypub/signatures.rs`
- `src/activitypub/webfinger.rs`
- `src/activitypub/nodeinfo.rs`
- `src/activitypub/actor.rs`
- `src/activitypub/activities.rs`
- `src/activitypub/types.rs`
- `src/activitypub/mod.rs`

### Dependencies Removed
- `rsa` (AP cryptography)
- `http-signature-normalization` (AP HTTP signatures)

### Migrations Created
- `migrations/053_drop_ap_tables.sql`

### Files Archived
- `docs/FEDERATION.md` → `docs/archived/FEDERATION.md.archived`

### Testing
- [x] Server starts without AP modules
- [x] No AP dependencies in Cargo.lock
- [x] Database migration runs successfully
- [x] No regression in existing features

---

## Sprint 5: Add AT-Only Constraints, Clean Dead AP Identities

**Date:** 2026-07-31
**Duration:** 1 day
**Status:** ✅ Complete

### Changes Made

#### 1. Added Unique Constraint on pds_accounts.user_id
- **File:** `migrations/054_add_pds_accounts_unique_constraint.sql`
- **Change:** Added UNIQUE constraint on pds_accounts.user_id
- **Impact:** Ensures one PDS account per user

#### 2. Added AT-Only Protocol CHECK
- **File:** `migrations/055_add_at_only_protocol_check.sql`
- **Change:** Added CHECK constraint to ensure only AT Protocol is used
- **Impact:** Database enforces AT-only protocol

#### 3. Cleaned Dead AP Identities
- **File:** `src/db/identities.rs`
- **Change:** Removed AP identity handling, cleaned dead code
- **Impact:** Identity module now AT Protocol only

### Files Modified
- `src/db/identities.rs` — Removed AP identity handling

### Migrations Created
- `migrations/054_add_pds_accounts_unique_constraint.sql`
- `migrations/055_add_at_only_protocol_check.sql`

### Testing
- [x] Database constraints work correctly
- [x] No AP identity handling errors
- [x] No regression in existing features

---

## Summary

### Total Changes

| Category | Count |
|----------|-------|
| Files Deleted | 12 |
| Files Archived | 2 |
| Files Modified | 8 |
| Migrations Created | 3 |
| Dependencies Removed | 2 |
| Lines Removed | ~2,700+ |

### Files Deleted
1. `src/oauth/lemmy.rs`
2. `src/services/activitypub_gateway.rs`
3. `src/types/activitypub.rs`
4. `src/activitypub/inbox.rs`
5. `src/activitypub/outbox.rs`
6. `src/activitypub/delivery.rs`
7. `src/activitypub/signatures.rs`
8. `src/activitypub/webfinger.rs`
9. `src/activitypub/nodeinfo.rs`
10. `src/activitypub/actor.rs`
11. `src/activitypub/activities.rs`
12. `src/activitypub/types.rs`
13. `src/activitypub/mod.rs`

### Files Archived
1. `docs/FEDERATION.md` → `docs/archived/FEDERATION.md.archived`
2. `docs/activitypub-compliance-review.md` → `docs/archives/activitypub-compliance-review.md.archived`

### Dependencies Removed
1. `rsa` — AP cryptography
2. `http-signature-normalization` — AP HTTP signatures

### Migrations Created
1. `053_drop_ap_tables.sql` — Drop AP-related tables
2. `054_add_pds_accounts_unique_constraint.sql` — Unique constraint on pds_accounts.user_id
3. `055_add_at_only_protocol_check.sql` — AT-only protocol CHECK constraint

---

## Post-Subtraction State

### Architecture
- **Protocol:** AT Protocol only
- **Mastodon:** Open web client (REST API only, no federation)
- **Bluesky:** AT Protocol client
- **PDS:** Source of truth for canonical content
- **AppView:** Derived index rebuildable from firehose

### What Remains
- AT Protocol PDS (complete)
- Mastodon OAuth integration (complete)
- Bluesky OAuth integration (complete)
- Import system (complete)
- Feed aggregation (complete)
- Profile system (complete)
- All AppView features (complete)

### What Was Removed
- ActivityPub federation (complete)
- Lemmy integration (complete)
- AP identity layer (complete)
- AP dependencies (complete)
- AP documentation (archived)

---

## Verification

### Build Verification
- [x] `cargo build` succeeds
- [x] `cargo clippy` passes
- [x] `cargo test` passes

### Functionality Verification
- [x] AT Protocol PDS works correctly
- [x] Mastodon OAuth integration works
- [x] Bluesky OAuth integration works
- [x] Import system works
- [x] Feed aggregation works
- [x] Profile system works

### Database Verification
- [x] AP tables dropped
- [x] Constraints applied correctly
- [x] No AP-related data remaining

---

## Next Steps

1. **Update documentation** — Ensure all docs reflect AT-only architecture
2. **Verify production** — Confirm no AP references in production deployment
3. **Monitor** — Watch for any AP-related errors in logs
4. **Celebrate** — AP Subtraction complete! 🎉
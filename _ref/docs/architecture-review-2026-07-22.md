# Bytescape Architecture Review — 2026-07-22

**Reviewer:** Orchestrator (adversarial, BMAD methodology)
**Scope:** Full codebase + architecture + design documents
**Method:** BMAD adversarial review (cynical, skeptical, find what's missing)

---

## Self-Critique (added post-review)

This review has several false positives — things flagged as gaps that are actually intentional design decisions:

1. **Imported posts not federating** — Flagged as HIGH gap. **Incorrect.** Importing a Facebook archive and federating all those posts to AP followers would spam the fediverse. This is an intentional design decision, not an oversight. Imported posts are AppView-only by design.

2. **AP bridge only handling posts** — Flagged as CRITICAL. **Overstated.** The architecture explicitly says the AP server is "~80% complete" and remaining work (likes, reposts, follows) is "days, not sprints." This is known incomplete work, not an architectural flaw.

3. **AppView not indexing local PDS records** — Flagged as HIGH. **Incorrect.** The AppView is intentionally a relay firehose consumer for external Bluesky content. Local posts go through the `posts` table. This is by design — the AppView and the local post index are separate concerns.

4. **Privacy circle federation** — Proposed implementing. **Incorrect.** The architecture explicitly says "Privacy circles are in-platform-only; cross-platform circle enforcement against remote ActivityPub actors is not attempted." ActivityPub has no concept of account-level visibility groups. This is a known limitation, not a gap.

5. **AP actor migration** — Proposed implementing. **Overstated.** Listed as a "Moderate" limitation in FEDERATION.md. Known and accepted.

6. **Transaction boundaries proposal** — Proposed wrapping the posting pipeline in a DB transaction. **Technically incorrect.** PDS writes involve MST commits and firehose events that can't be rolled back via a DB transaction. The proposal needs revision — the PDS write is not transactional with the DB write.

7. **No rate limiting** — Flagged as HIGH. **Overstated for current scale.** With invite codes and a small user base, this is a future concern, not a current blocker. Valid to add before public launch.

**Net assessment:** The review correctly identified real issues (identity model held together by string matching, god object in posts.rs, error swallowing, token refresh missing) but also flagged several intentional design decisions as gaps. The review would benefit from deeper familiarity with the architecture's explicit "Out of Scope" and "Known Limitations" sections.

---

## 1. Architectural Soundness and Validity

### 1.1 The "dual-protocol" architecture is "protocol + adapter" — AP is second-class

**Severity: HIGH** (downgraded from CRITICAL — AP is intentionally incomplete, not architecturally broken)

The AP bridge (`pds/ap_bridge.rs`) only handles `app.bsky.feed.post` records. The handle extraction from DID (line 26-29) breaks for usernames with dots. The `ap_domain()` env var vs `state.config.domain` inconsistency is real. But the architecture explicitly says AP is "~80% complete" — the remaining work is known and scoped.

**Real issue:** The `ap_domain()` vs `config.domain` inconsistency should be unified. The handle extraction bug should be fixed. These are bugs, not architectural flaws.

### 1.2 The feed pipeline has overlapping data sources

**Severity: HIGH**

The feed aggregates from `appview_posts`, `posts` table, external API calls, and `pds_indexed_records` with no clear single source of truth. Local posts go through 3 different paths and appear inconsistently.

**Real issue:** The feed needs a clear data flow diagram and consistent query paths. The `FeedPost` struct tries to be everything to everyone.

### 1.3 The identity model is held together by string matching

**Severity: HIGH**

The 4 identity layers (`users`, `ap_actors`, `pds_accounts`, `linked_accounts`) are related by string matching (`username` = `handle`), not FK constraints. OAuth-only signups create `"placeholder"` AP domain. No cascade, no validation.

**Real issue:** This is the most important structural problem. Sprint 9's `posting_identities` table is a step in the right direction but doesn't fix the underlying string-matching problem.

### 1.4 The AppView is a relay consumer, not a true AppView

**Severity: MEDIUM** (downgraded — this is by design, not a gap)

The AppView only indexes external Bluesky relay firehose data. It doesn't index local PDS records or expose XRPC endpoints. But this is intentional — the AppView is for discovering external Bluesky content, not for indexing local data.

**Real issue:** The naming is misleading. Calling it "AppView" implies AT Protocol AppView semantics (XRPC endpoints, local indexing) when it's actually just a relay firehose consumer. Consider renaming to "RelayConsumer" or "BlueskyIndex" for clarity.

---

## 2. Code Structure and Maintainability

### 2.1 God object in `posts.rs` (1,115 lines)

**Severity: HIGH**

`posts.rs` handles HTTP routing, request validation, DB writes, PDS integration, AP delivery, cross-posting, media upload, and error handling in one file. No separation of concerns.

**Recommendation:** Split into:
- `posts/handler.rs` — HTTP handlers
- `posts/pipeline.rs` — posting pipeline (PDS + AP + cross-post)
- `posts/media.rs` — media upload
- `posts/delete.rs` — deletion pipeline

### 2.2 Feed module fragmentation

**Severity: MEDIUM** (downgraded from HIGH — the rewrite helped, but mod.rs is still large)

`mod.rs` is 4,167 lines despite the 6-file rewrite. The `FeedPost` struct has 30+ fields with no validation.

**Recommendation:** Further split `mod.rs` by route handler. Consider an enum-based post type instead of the grab-bag struct.

### 2.3 Error handling is inconsistent and often swallowed

**Severity: MEDIUM**

`let _ =` pattern, `unwrap_or_default()`, `ok().flatten()` throughout. Critical failures (PDS write, AP delivery) are warned, not errored.

**Recommendation:** Establish error handling conventions. Distinguish between "best-effort" operations (cross-posts) and "critical" operations (PDS write, AP delivery). Critical failures should propagate.

### 2.4 Magic strings throughout

**Severity: LOW**

Hardcoded `"bluesky"`, `"mastodon"`, `"bytescape"`, `"public"`, etc. throughout the codebase.

**Recommendation:** Use constants or enums for platform identifiers and visibility levels.

---

## 3. Oversights, Gaps, and Limitations

### 3.1 No AP federation for non-post activities (likes, reposts, follows)

**Severity: HIGH** (known limitation, not an oversight)

The AP bridge only handles `app.bsky.feed.post`. Likes, reposts, follows, and profile updates don't federate. This is documented in FEDERATION.md as known incomplete work.

**Real issue:** This should be prioritized. Users expect likes and follows to federate. The current state means Bytescape users can't fully participate in the fediverse.

### 3.2 The identity model has no FK relationships between layers

**Severity: HIGH**

`users.username` maps to `ap_actors.username` and `pds_accounts.handle` by convention, not by FK. No cascade, no validation.

**Real issue:** Add FK constraints. This is a prerequisite for Sprint 9 to work correctly.

### 3.3 No token refresh in the posting pipeline

**Severity: HIGH**

OAuth tokens expire. The posting pipeline doesn't validate or refresh tokens before posting. Cross-posts fail silently.

**Real issue:** Add token validation + refresh before cross-posting. This is included in Sprint 9 (T17).

### 3.4 No rate limiting or spam prevention

**Severity: MEDIUM** (downgraded — not critical at current scale with invite codes)

No rate limiting on any endpoint. Valid concern for public launch but not a current blocker.

### 3.5 The `cross_posts` table is empty in production

**Severity: MEDIUM**

Cross-post tracking infrastructure exists but the table is empty. Delete propagation relies on it.

**Real issue:** Verify cross-posts are being stored after the recent Bluesky DPoP fix. If still empty, debug the storage path.

### 3.6 Imported posts don't federate to AP followers

**Severity: N/A** (intentional design decision — NOT a gap)

Imported posts (Facebook/Instagram archives) are AppView-only by design. Federating them would spam the fediverse with potentially hundreds of old posts. This was an explicit early decision.

---

## 4. Proposed Additions or Revisions

### 4.1 Fix the identity model with proper FK relationships

**Priority: HIGH**

Add FK constraints between `users`, `ap_actors`, `pds_accounts`, and `linked_accounts`. Replace string matching with FK lookups in the posting pipeline.

### 4.2 Implement full AP federation for all activity types

**Priority: HIGH**

Extend the AP bridge to handle likes, reposts, follows, and profile updates. This is the remaining 20% of the AP server.

### 4.3 Add token validation and refresh to the posting pipeline

**Priority: HIGH**

Before cross-posting, validate token freshness. If expired, attempt refresh. Return error if refresh fails. (Sprint 9 T17)

### 4.4 Split `posts.rs` into focused modules

**Priority: MEDIUM**

Separate HTTP handlers, posting pipeline, cross-posting, media upload, and deletion into distinct files.

### 4.5 Unify `ap_domain()` and `state.config.domain`

**Priority: MEDIUM**

The AP bridge uses `ap_domain()` (env var) while everything else uses `state.config.domain`. Unify to prevent URL mismatches.

### 4.6 Fix handle extraction for usernames with dots

**Priority: MEDIUM**

`ap_bridge.rs:26-29` splits DID on `.` to extract handle, which breaks for `john.doe`. Use a proper DID parser or store the handle separately.

### 4.7 Add rate limiting before public launch

**Priority: LOW** (current scale: invite-only)

Add rate limiting middleware for post creation, account linking, and feed requests.

### 4.8 Replace magic strings with constants/enums

**Priority: LOW**

Use enums for platform identifiers, visibility levels, and source categories.

---

## Overall Diagnosis

**The project is architecturally sound but implementationally messy.** The dual-protocol design is correct — AT Protocol for the Bluesky ecosystem, ActivityPub for the fediverse. The PDS-as-source-of-truth model is right. The import+find-friends killer feature is well-scoped as AppView-only.

The real problems are:
1. **Identity model** — held together by string matching, needs FK constraints (Sprint 9 addresses this)
2. **Code organization** — god objects in `posts.rs` and `feed/mod.rs`, needs splitting
3. **AP completeness** — only posts federate, needs likes/reposts/follows (known, scoped)
4. **Error handling** — critical failures swallowed, needs conventions
5. **Token management** — no refresh in posting pipeline (Sprint 9 T17)

None of these are architectural flaws — they're implementation debt. The architecture is correct; the code needs cleanup and completion.

**The project is not at risk.** The architecture decisions (dual-protocol, PDS source of truth, AppView-only imports, no imported post federation) are all correct. The implementation needs maturation, not redesign.

---

## Update: AP Subtraction Complete (2026-07-31)

**Sprints 1-5 completed the AP Subtraction.** ActivityPub federation has been removed from the codebase. The project is now AT Protocol only, with Mastodon as an open web client (REST API only, no federation).

**Issues resolved by AP Subtraction:**
- ✅ **AP completeness** — No longer relevant; AP removed
- ✅ **Dual-protocol complexity** — Single protocol (AT Protocol) only
- ✅ **AP federation gaps** — No longer relevant; AP removed
- ✅ **HTTP Signature interop** — No longer relevant; AP removed
- ✅ **AP OAuth linking** — No longer relevant; AP removed

**Current architecture:**
- AT Protocol PDS (source of truth)
- Mastodon as open web client (REST API for cross-posting)
- Bluesky as AT Protocol client
- AppView features (import, feed, profiles)

**See `docs/ap-subtraction-changelog.md` for full details on what was removed.**
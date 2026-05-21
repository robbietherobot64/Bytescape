# Systems Sprint v31 — Threadiverse Integration Coordination 🏗️

**Priority:** HIGH — Cross-track coordination for the first feature sprint  
**Depends on:** Sprint v30 complete  
**Estimated effort:** Small (1 task)  
**Goal:** Update architecture docs to reflect the simplified Threadiverse execution path based on v29+v30 foundations.

---

## Mission

The v29 identity-first architecture and v30 stabilization have significantly simplified the Threadiverse integration path. The old `architecture-threadiverse.md` (written before v29) describes per-platform connectors, separate auth flows for Lemmy/mbin/PieFed, and a modular backend architecture that no longer applies. This sprint updates the architecture doc to reflect the current reality.

---

## Task S31-1: Update architecture-threadiverse.md 🟡

The current `agent/prompts/architecture-threadiverse.md` (42 lines, written pre-v29) describes:
- Per-platform authentication (JWT for Lemmy, OAuth2 for mbin, custom for PieFed)
- A new `commands/threadiverse.rs` module
- Separate connector files per platform

**What changed (post-v29/v30):**
- Source enum was consolidated 11→5; there is no separate `Threadiverse` source variant
- All federation goes through the unified AP reader (`activitypub/reader.rs`)
- Subscriptions handle both `@user@instance` and `!community@instance`
- Authentication is handled by the existing `LinkedAccount` system + keychain
- `commands/threadiverse.rs` was decommissioned (its commands removed from `invoke_handler`)

**Do:**
1. Rewrite `architecture-threadiverse.md` to describe the simplified flow:
   - User subscribes to `!community@instance` (existing subscription model)
   - AP reader resolves community actor via WebFinger
   - AP reader fetches community outbox (not inbox)
   - Posts stored as `BytescapeItem { ap_kind: ForumPost, community_id, community_name }`
   - Interactions (upvote/downvote/comment) via AP `Like`/`Dislike`/`Create` activities
2. Remove all references to per-platform connectors, auth flows, and separate threadiverse modules.
3. Add a dependency diagram showing the data flow for community subscription → fetch → display.
4. Cross-reference the existing architecture docs that provide context:
   - `docs/tech_spec/identity-first-architecture.md` (Source enum, AP reader)
   - `docs/tech_spec/1_system_architecture_engine_lens.md` (Engine & Lens)
5. Add risk notes:
   - AP outbox pagination may be slow for large communities
   - Different fediverse platforms expose different metadata in actor objects
   - `!` prefix is a Bytescape convention; must not conflict with existing fediverse handle syntax

**Verification:** The updated `architecture-threadiverse.md` accurately describes the simplified v31 execution path and is consistent with the identity-first architecture in v29.

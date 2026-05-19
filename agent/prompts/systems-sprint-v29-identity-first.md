# Sprint v29: Identity-First Architecture — Systems Coordination

## Objective

Coordinate the identity-first architecture migration across Backend (Track A) and Frontend (Track B) agents. This sprint transforms Bytescape from a multi-account "linked platforms" model to a unified identity model where ActivityPub is the canonical ingestion path for all fediverse content.

## Architecture Reference

- **Full design doc:** `docs/tech_spec/identity-first-architecture.md`
- **Backend sprint:** `agent/prompts/backend-sprint-v29-identity-first.md`
- **Frontend sprint:** `agent/prompts/frontend-sprint-v29-identity-first.md`

## Cross-Track Dependency Map

```
┌─────────────────────────────────────────────────────────────────────┐
│                    CROSS-TRACK DEPENDENCIES                          │
├──────────────────────────┬──────────────────────────────────────────┤
│ Backend (Track A)        │ Frontend (Track B) depends on...         │
├──────────────────────────┼──────────────────────────────────────────┤
│ B29-1: Source enum 11→5  │ F29-1: Source type in types/index.ts     │
│ B29-2: Subscription model│ F29-1: Subscription/ContentSource types  │
│                          │ F29-2: SubscriptionProvider interface     │
│                          │ F29-7: useSubscriptionStore               │
│ B29-3: alsoKnownAs       │ F29-5: Identity section in Settings      │
│ B29-4: Local AP server   │ (no direct FE dep — backend only)        │
│ B29-5: Unified AP reader │ F29-3: kindFilter in FeedProvider        │
│                          │ F29-4: Content-kind chips in FeedScreen  │
│ B29-6: Archive connectors│ (no direct FE dep — backend only)        │
│ B29-7: LinkedAccount     │ F29-1: write_capable/archived fields     │
│                          │ F29-5: Write Accounts section            │
│ B29-8: Migration flow    │ F29-5: Import History section            │
│                          │ F29-11: Migration progress UI            │
│ B29-9: P2P AP delivery   │ (no direct FE dep — protocol layer)      │
│ B29-10: Feed aggregation │ F29-4: Content-kind filter wiring        │
└──────────────────────────┴──────────────────────────────────────────┘
```

## Execution Sequence

### Wave 1: Foundation (Day 1-2)
| Task | Agent | Blocks |
|------|-------|--------|
| B29-1: Source enum consolidation | Backend | F29-1 (Source type), F29-8 (platform.ts), F29-6 (SourceBadge) |
| B29-2: Subscription data model | Backend | F29-1 (Subscription type), F29-2 (SubscriptionProvider), F29-7 (subscription store) |
| F29-1: Add TypeScript types | Frontend | F29-2, F29-3, F29-4, F29-5, F29-6 |
| F29-7: Subscription store | Frontend | F29-5 (Settings), F29-9 (Right Panel) |

**Coordination note:** Frontend can start F29-1 immediately by mirroring the Rust structs from the architecture doc. Backend commits B29-1/B29-2 → Frontend verifies types match.

### Wave 2: Core Functionality (Day 3-4)
| Task | Agent | Blocks |
|------|-------|--------|
| B29-5: Unified AP reader | Backend | B29-10 (feed aggregation) |
| B29-3: alsoKnownAs | Backend | B29-8 (migration flow) |
| B29-7: LinkedAccount restructure | Backend | B29-8 (migration flow) |
| F29-2: SubscriptionProvider | Frontend | F29-5 (Settings) |
| F29-3: Feed kind filter | Frontend | F29-4 (content-kind chips) |
| F29-8: Platform utilities | Frontend | F29-6 (SourceBadge) |

### Wave 3: UI + Integration (Day 5-6)
| Task | Agent | Blocks |
|------|-------|--------|
| B29-4: Local AP server | Backend | B29-9 (P2P delivery) |
| B29-6: Archive connectors | Backend | (unblocks cleanup) |
| B29-8: Migration flow | Backend | F29-11 (migration UI) |
| B29-9: P2P AP delivery | Backend | (protocol layer) |
| B29-10: Feed aggregation | Backend | F29-4 (content-kind chips) |
| F29-4: Content-kind chips | Frontend | (feed UX) |
| F29-5: Settings rewrite | Frontend | (settings UX) |
| F29-6: Feed card badges | Frontend | (feed UX) |

### Wave 4: Polish (Day 7)
| Task | Agent | Notes |
|------|-------|-------|
| F29-9: Feed right panel | Frontend | Subscription sources grouped by kind |
| F29-10: Sidebar nav | Frontend | Remove per-platform nav items |
| F29-11: Migration progress UI | Frontend | Step progress + result display |

## Architectural Risks & Mitigations

### Risk 1: Source Enum Breakage (HIGH)
**Problem:** B29-1 changes `Source` from 11 to 5 variants. Every file referencing `Source::Mastodon`, `Source::Lemmy`, etc. breaks.
**Mitigation:** 
- Backend runs `cargo check` after every single file edit
- Frontend waits for Backend commit before updating `Source` type
- Use backward-compatible `from_name()` mapping: old strings → new variants

### Risk 2: AP Reader Content Detection (MEDIUM)
**Problem:** `detect_ap_kind()` heuristics may misclassify content (e.g., a `Page` that's not a forum post).
**Mitigation:**
- Start with Mastodon (most common, well-documented AP format)
- Add Lemmy/PieFed variants incrementally
- Default to `Microblog` for unknown types (safe fallback)

### Risk 3: Local AP Server Port Conflict (LOW)
**Problem:** Two local servers (Warp media + Axum AP) may conflict on port allocation.
**Mitigation:**
- AP server uses dynamic port allocation
- Store allocated port in `AppState`
- Document port in diagnostics output

### Risk 4: Migration Data Loss (MEDIUM)
**Problem:** Migration import could lose data if interrupted mid-process.
**Mitigation:**
- `MIGRATION_ARCHIVE_TABLE` records progress
- Migration is idempotent — safe to retry
- Posts stored with `imported=true` flag for dedup

### Risk 5: Frontend/Backend Type Drift (MEDIUM)
**Problem:** TypeScript types diverge from Rust structs over time.
**Mitigation:**
- Frontend F29-1 types are direct mirrors of Rust structs from architecture doc
- After Backend commits, Frontend verifies `npx tsc --noEmit` with actual invoke responses
- Add type contract tests in future sprint

## Systems-Specific Tasks

### S29-1: Protocol Extension Review
**File:** `src-tauri/src/protocol.rs`

Review B29-9's `AP_DELIVERY` message type addition:
- Ensure it fits within the existing 64 KiB payload limit (AP activities can be large)
- Consider adding a size limit for AP activities specifically
- Verify rate limiting applies to AP_DELIVERY messages

### S29-2: Cross-Store Consistency (from v28)
**File:** `docs/tech_spec/cross-store-consistency.md`

The v28 design doc for `BLOB_REFERENCE_VERIFY` and `verify_blob_integrity` is ready. Track whether Backend implements this in v29 or defers to a future sprint. If deferred, add to v30 queue.

### S29-3: Import.rs Decomposition (from v28)
**File:** `docs/tech_spec/import-decomposition-plan.md`

The v28 design doc for splitting `import.rs` into 5 submodules is ready. B29-8 (migration flow) adds new code to import.rs. Coordinate with Backend:
- If Backend decomposes import.rs first → migration flow goes in `commands/migration.rs`
- If Backend adds migration flow first → decomposition happens after

### S29-4: CSS Module Migration (from v28)
**File:** `docs/tech_spec/css-module-migration-plan.md`

Phase 1 (global.css, variables.css, layout.css) was v28 scope. Check if Frontend completed this. If not, add to v29 Wave 4 as F29-12.

## Verification Checklist

After all waves complete:

1. [ ] `cargo check` — zero errors
2. [ ] `npx tsc --noEmit` — zero errors
3. [ ] `pnpm test -- --run` — all tests pass
4. [ ] Source enum has 5 variants: Bytescape, ActivityPub, Bluesky, Rss, Archive
5. [ ] `activitypub/reader.rs` exists and compiles
6. [ ] `activitypub/server.rs` exists and compiles
7. [ ] `ApActor.alsoKnownAs` is populated in `to_activitystreams()`
8. [ ] Per-platform AP connectors are in `archived/`, not in `connectors/mod.rs`
9. [ ] `SUBSCRIPTIONS_TABLE` exists in `db/mod.rs`
10. [ ] `LinkedAccount` has `write_capable` and `archived` fields
11. [ ] `migrate_from_platform` command is registered
12. [ ] `AP_DELIVERY` variant exists in `protocol.rs` ServerRequest enum
13. [ ] Frontend shows content-kind chips instead of platform dropdown
14. [ ] Settings shows Identity + Subscriptions + Write Accounts + Imported History
15. [ ] `SourceBadge` and `platform.ts` work with new 5-variant Source enum
16. [ ] `useSubscriptionStore` exported from store barrel

## Guardrails

- Backend runs `cargo check` after EVERY file change
- Frontend runs `npx tsc --noEmit` after EVERY file change
- Bluesky connector is UNTOUCHED (separate protocol)
- Facebook/Instagram archive connectors are UNTOUCHED
- All new network requests use 10s timeouts
- AP server binds to `127.0.0.1` only
- Never log tokens, passwords, or private keys
- Commit with semantic messages

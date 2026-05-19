# Sprint v28: Post-Audit Code Stabilization — Systems Architecture

## Objective

Execute the architectural stabilization tasks identified in the 2026-05-17 comprehensive code audit. This sprint is about fixing structural debt before continuing feature work. All four agents (Systems, Backend, Frontend, Content) work in parallel on independent tasks within this sprint.

## Audit Context

The audit found both Rust and TypeScript compile cleanly (zero errors), 25 test files passing, but identified systemic technical debt that is making the codebase unstable:

| Severity | Count | Examples |
|----------|-------|----------|
| **Critical** | 4 | Open security vulns (SEC-8,9,10,12), no redb secondary indexes, cross-store consistency gap |
| **High** | 4 | import.rs monolith (3,530L), App.css monolith (5,346L), DataProvider monolith (119 methods), type system duplication |
| **Medium** | 7 | Component monoliths, dead deps, collab.rs blocking DB, duplicate types, missing test coverage |
| **Low** | 2 | 27 Cargo warnings, IPC batching inconsistencies |

## Architecture Reference

### Key Files You Need
| File | Role |
|------|------|
| `ROADMAP.md` | Updated delivery board with v28 stabilization phase |
| `TECHNICAL_SPEC.md` | Full architecture spec (Engine/Lens, Willow Vault, feed rebuild §6.2) |
| `KNOWN_ISSUES.md` | Tracked bugs + resolved issues |
| `agent/agents/Backend.agent.md` | Backend agent definition, workspace map |
| `agent/agents/Frontend.agent.md` | Frontend agent definition, workspace map |
| `agent/agents/Content.agent.md` | Content agent definition, workspace map |
| `agent/agents/Systems.agent.md` | Your agent definition |
| `agent/agents/security-addendum.md` | Security audit findings (SEC-8,9,10,12 are YOUR responsibility) |

### Agent Boundaries for v28
| Agent | Scope | Files |
|-------|-------|-------|
| **Systems (you)** | Architecture decisions, type unification, cross-store contract | `types/index.ts`, `store/nav.ts`, `store/auth.ts`, system docs |
| **Backend** | Security hardening, redb indexes, import.rs decomposition | `src-tauri/src/` — security.rs, activitypub/, commands/import.rs, db/ |
| **Frontend** | App.css module start, component decomposition start, dead dep removal | `src/` — App.css, ChatScreen, SettingsScreen, FeedEntryCard, package.json |
| **Content** | DataProvider split, type consolidation, return types | `src/providers/`, `src/types/index.ts`, `src/store/` |

## Tasks

### S28-1: Resolve `Screen` Type Duplication 🔴
**Files:** `src/types/index.ts`, `src/store/nav.ts`

**Problem:** `Screen` is defined in TWO places with DIFFERENT values:
- `types/index.ts:408` — 13 values (marked `@deprecated`): `feed, chat, vault, profile, import, settings, friends, peer_profile, profile_builder, audit, webview, profile_browser, article_reader`
- `store/nav.ts:6` — 17 values (active, adds 4): `webview, profile-view, forum, group`

Any code importing `Screen` from `types` gets a stale, incomplete type.

**Required:**
1. Consolidate to ONE `Screen` type in `types/index.ts` with all 17 values.
2. Remove the definition from `store/nav.ts` — import from `types` instead.
3. Remove the `@deprecated` annotation.
4. Verify all imports across the codebase point to `types/index.ts` (`grep_search "from.*types.*Screen"`).
5. Run `npx tsc --noEmit` to verify.

### S28-2: Resolve `AuthInfo` / `AuthStatus` Divergence 🔴
**Files:** `src/types/index.ts`, `src/store/auth.ts`

**Problem:** Two different auth types:
- `types/index.ts` → `AuthStatus`: `{ handle, did, source, local_username, identity_ready, web_did? }`
- `store/auth.ts` → `AuthInfo`: `{ handle, did, source, local_username, identity_ready }` (no `web_did`)

The store holds `AuthInfo` but providers return `AuthStatus`. This silently drops the `web_did` field.

**Required:**
1. Make `store/auth.ts` use `AuthStatus` from `types/index.ts` (import it, don't redefine).
2. Remove the `AuthInfo` interface from `store/auth.ts`.
3. Update `useAuthStore` to use `AuthStatus | null` instead of `AuthInfo | null`.
4. Run `npx tsc --noEmit` — fix any components that were destructuring `AuthInfo`-only fields.

### S28-3: Resolve `FeedTab` Import Chain 🔴
**Files:** `src/store/nav.ts`, `src/types/index.ts`

**Problem:** `store/nav.ts:3` imports `FeedTab` from `../hooks/useUnifiedFeed` but the type is defined in `types/index.ts:668`. This creates an unnecessary dependency on a hook file for a data type.

**Required:**
1. Verify `FeedTab` is properly exported from `types/index.ts`.
2. Change `store/nav.ts` to import `FeedTab` from `../types` instead of `../hooks/useUnifiedFeed`.
3. If `FeedTab` is NOT exported from `types/index.ts`, add the export. Do NOT change the type definition location.
4. Run `npx tsc --noEmit`.

### S28-4: Define Cross-Store Consistency Contract (redb ↔ Iroh) 🔴
**Files:** New file — `docs/tech_spec/cross-store-consistency.md`

**Problem:** `BytescapeItem.media_blobs[]` contains Iroh blob hashes, but there's no transactional boundary between redb and Iroh. Three failure modes exist:
- redb row deleted, Iroh blob survives → **orphan blob** (no cleanup path)
- Iroh blob lost (peer sync failure), redb row survives → **broken media reference**
- App crash mid-import (redb written, Iroh blob not stored) → **dangling hash**

**Required:**
1. Create `docs/tech_spec/cross-store-consistency.md` with:
   - Description of the dual-storage model (redb for indexes, Iroh for content-addressed blobs)
   - The three failure modes above, with concrete scenarios
   - Recommended remediation: background consistency check job comparing redb blob refs against Iroh blob inventory
   - Schema for a `BLOB_REFERENCE_VERIFY` audit table or Iroh doc entry
   - API contract for a `verify_blob_integrity` Tauri command (signature only — implementation is Backend agent's job)
   - Migration path: this becomes a no-op once the Willow migration unifies items + media under one store
2. Document the contract, don't implement the code. Backend agent will implement.

### S28-5: Redb Secondary Index Schema Design 🔴
**Files:** New file — `docs/tech_spec/redb-secondary-indexes.md`

**Problem:** All 17 redb tables use `TableDefinition<&str, &str>` — string key to JSON string value. Every non-key query (e.g. "list Facebook items sorted by date") requires: full table scan → JSON deserialize every row → in-memory filter → in-memory sort. At 50K+ items this becomes multi-second.

**Required:**
1. Create `docs/tech_spec/redb-secondary-indexes.md` with:
   - **`ITEMS_BY_SOURCE_TABLE`**: `TableDefinition<(&str, &str), &str>` — composite key `(source, original_id)` → item_id. Enables: "all Facebook items" without full scan.
   - **`ITEMS_BY_DATE_TABLE`**: `TableDefinition<(u64, &str), &str>` — composite key `(timestamp, item_id)` → item_id. Enables: "items sorted by date" without in-memory sort.
   - **Write pattern**: On every `save_item()` call, also index into both secondary tables.
   - **Query pattern**: `list_items_by_source(source, limit, offset)` and `list_items_by_date_range(start, end, limit)`.
   - **Migration**: Backfill existing items from `ITEMS_TABLE` on first startup after migration.
   - Explicit instruction: Backend agent implements this. Do NOT write Rust code in this doc — define the schema and behavior contract.
2. Include a note about future considerations: these secondary indexes become redundant after full Willow migration (path-native querying).

### S28-6: `import.rs` Decomposition Architecture 🔴
**Files:** New file — `docs/tech_spec/import-decomposition-plan.md`

**Problem:** `commands/import.rs` is 3,530 lines — a single file handling Facebook ZIP parsing, Instagram ZIP parsing, Bluesky live import, chat message import, `get_timeline` unified fetch, `commit_memories`, `parse_result` management, and dozens of helper functions.

**Required:**
1. Create `docs/tech_spec/import-decomposition-plan.md` with:
   - Map of what lives where in the current 3,530 lines (section-by-section)
   - Proposed module structure:
     ```
     commands/import/
     ├── mod.rs              — shared types (ImportProgress, ParseResult, etc.), barrel re-exports
     ├── facebook.rs         — Facebook ZIP parsing, HTML scraping, tracker detection
     ├── instagram.rs        — Instagram ZIP parsing, media extraction
     ├── bluesky.rs          — Bluesky live import, timeline sync
     ├── chat.rs             — Chat message import from archives
     └── helpers.rs          — Shared utilities (media path resolution, item dedup, mime detection)
     ```
   - Function mapping: which current functions go to which new file
   - Import graph: which modules depend on which (facebook/instagram/bluesky/chat are independent of each other, all depend on helpers.rs and shared types)
   - `lib.rs` registration impact: `pub mod import` becomes `pub mod import` with `pub use import::*` in `commands/mod.rs`
   - Explicit instruction: Backend agent implements. Do NOT move code — just define the plan.

### S28-7: `App.css` CSS Module Migration Architecture 🔴
**Files:** New file — `docs/tech_spec/css-module-migration-plan.md`

**Problem:** `App.css` is 5,346 lines in a single file with four complete theme definitions, every component's styles, and all responsive breakpoints. Every agent commit touches it.

**Required:**
1. Create `docs/tech_spec/css-module-migration-plan.md` with:
   - Current file structure analysis (which sections map to which components)
   - Proposed structure:
     ```
     src/
     ├── styles/
     │   ├── global.css               — resets, scrollbars, CSS custom properties defaults
     │   ├── layout.css               — AppLayout, TopBar, Sidebar, TabBar
     │   ├── themes/
     │   │   ├── cozy.css             — Cozy Mode (GeoCities)
     │   │   ├── desktop.css          — Desktop Mode (Win98)
     │   │   ├── midnight.css         — Midnight Mode
     │   │   └── hacker.css           — Hacker Theme
     │   └── variables.css            — All CSS custom properties (--bg-primary, etc.) extracted from themes
     ├── components/
     │   ├── FeedEntryCard.module.css
     │   ├── ComposeBox.module.css
     │   ├── ChatScreen.module.css
     │   ├── ... (one .module.css per component)
     └── ...
     ```
   - Migration order: (1) extract themes, (2) extract variables, (3) migrate components one by one, highest-impact first (FeedEntryCard → ChatScreen → SettingsScreen → ComposeBox → VaultScreen)
   - Explicit instruction: Frontend agent implements. Phase 1 (themes + variables extraction) in v28, Phase 2 (component modules) in v29.

## Guardrails
- You are a Systems agent — produce architecture docs, NOT implementation code. Delegate implementation to Backend/Frontend/Content agents.
- Every doc you create must include: problem statement, proposed solution, concrete file paths, and explicit handoff note to the implementing agent.
- Create files in `docs/tech_spec/` — never in `agent/prompts/` or `.github/`.
- Do NOT modify any source files. Your output is documentation only.
- Reference actual file paths and line numbers from the audit findings.
- Commit with `git add -A && git commit -m "docs(systems): v28 architecture plans for post-audit stabilization"`.

## Verification
1. All created docs in `docs/tech_spec/` exist and are valid markdown.
2. No source files modified (Rust, TypeScript, CSS).
3. Each doc explicitly delegates implementation to the correct agent.

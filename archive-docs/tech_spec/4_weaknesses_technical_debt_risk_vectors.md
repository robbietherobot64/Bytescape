## 4. Weaknesses, Technical Debt & Risk Vectors

### 4.1 🔴 Critical: No Secondary Indexes on redb

**Impact:** Every non-key query is a full table scan.

All 13 redb tables use `TableDefinition<&str, &str>` — string key to JSON string value. Queries like "all items from Facebook sorted by date" require:
1. Open a read transaction
2. Iterate every row in `ITEMS_TABLE`
3. Deserialize each JSON string to `BytescapeItem`
4. Filter by `source == Facebook`
5. Sort by `original_timestamp`

At 1,000 items this is fast. At 50,000 items (a realistic long-term vault with multi-year social history + archives), this becomes multi-second. The `header_cache` mitigates feed pagination but is invalidated on every write.

**Recommended path forward:** Either:
- Add secondary index tables in redb (e.g., `ITEMS_BY_SOURCE_TABLE`, `ITEMS_BY_DATE_TABLE` with composite keys)
- Move to SQLite/DuckDB for the local index layer while keeping redb for simple KV (keychain, preferences)
- Accelerate the Willow store migration, which would provide path-native querying

### 4.2 🟠 High: Cross-Store Consistency Gap

`BytescapeItem.media_blobs[]` contains Iroh blob hashes, but there's no foreign-key constraint or transactional guarantee between redb and Iroh. Failure modes:

| Scenario | Result |
|----------|--------|
| redb row deleted, Iroh blob survives | **Orphan blob** — wasted storage, no cleanup path |
| Iroh blob lost (peer sync failure), redb row survives | **Broken reference** — image shows as missing in feed |
| App crash mid-import (redb written, Iroh blob not yet stored) | **Dangling hash** — item references media that doesn't exist |

The Willow migration (unifying items + media under one store) is the long-term fix. In the interim, a consistency-check background job (compare redb blob references against Iroh blob inventory) would catch drift.

### 4.3 🟠 High: Monolithic CSS

6,478 lines in a single `App.css`. Four complete theme definitions. Every component style. Every responsive breakpoint. This is the #1 contributor to agent merge conflicts and style regressions.

**Recommended path forward:**
- CSS Modules (`.module.css` per component) for component-scoped styles
- Theme variables in a dedicated `themes/` directory (one file per theme)
- Keep a thin `global.css` for resets, custom properties, and scrollbar styles

### 4.4 🟡 Medium: IPC Serialization Overhead

Every Tauri `invoke()` call serializes arguments to JSON, passes them over the IPC bridge, deserializes in Rust, processes, serializes the result back to JSON, and deserializes in TypeScript. For a feed load with 50 items (each with 42+ fields, media arrays, facets), this is a non-trivial serialization tax.

Compounding factors:
- `useBlobUrl` fires individual IPC calls per blob hash (no batching)
- P2P keepalive polls `check_peer_connectivity` for each peer sequentially
- `useUnifiedFeed` may trigger multiple feed fetches (timeline + vault) and merge them in TypeScript

### 4.5 🟡 Medium: Frontend Component Monoliths

Three components exceed 600 lines each:
- `FeedEntryCard` (684 lines) — handles media grids, video, link previews, quote posts, engagement bar, audience pills, syndication, threads, reactions
- `ProfileBuilderScreen` (657 lines) — GrapesJS integration, custom blocks, preview mode
- `ChatScreen` (644 lines) — three-column layout, tabbed conversations, polling

These are hard to test, hard to review, and prone to cascading re-renders. `FeedEntryCard` especially should be decomposed: `MediaGrid`, `EngagementBar`, `SyndicationDrawer`, `ThreadReplies` could each be their own components.

### 4.6 🟡 Medium: 27 Cargo Warnings

Unused imports, dead code, unused variables across the Rust codebase. Not errors, but they obscure real issues during development. A `cargo clippy` pass with `#![deny(warnings)]` would clean this up.

### 4.7 🟡 Medium: Dead Dependencies

| Dependency | Status |
|-----------|--------|
| `wouter` (npm) | Installed, never imported. Remove it. |
| `hls.js` (npm) | Installed, but HLS resolution happens in Rust (`resolve_hls_video`). May be partially dead. Audit usage. |
| `willow_25` (Cargo, feature-gated) | Correctly gated. Not default. No action needed. |

---

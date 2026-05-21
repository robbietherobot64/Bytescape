## 2. Subsystem Health Assessment

### 2.1 Authentication & Identity — 🟢 Solid

| Component | Lines | Status |
|-----------|-------|--------|
| OAuth (DPoP/PKCE/PAR) | 1,008 | Full AT Protocol OAuth. 5-port fallback. DPoP-bound tokens. |
| App-Password Auth | 74 | Simple but functional legacy path. |
| Dual-Auth Dispatch | ~150 in lib.rs | Transparent branching — every XRPC call auto-selects Bearer or DPoP. |
| Encrypted Keychain | 965 | ChaCha20-Poly1305 + Argon2id. Full identity lifecycle + escrow recovery. |
| Local-Only Identity | — | `did:key` from Iroh Ed25519 keypair. No external dependency. |

**Assessment:** This is the most mature subsystem. Both auth modes are production-grade, the keychain encryption is strong, and the identity recovery flow (escrow bundle + 3-step restore) is fully implemented. The DID hierarchy (`did:plc` > `master_did` > `local_did`) is well-reasoned.

**Risk:** The dual-auth branching in `lib.rs` duplicates ~150 lines of near-identical dispatch code. As more XRPC operations are added, this will become a maintenance hazard. Consider extracting a trait-based dispatch layer.

### 2.2 Data Ingestion Pipeline — 🟡 Functional with Caveats

| Connector | Lines | Format | Archive | Live Feed | Vault Media |
|-----------|-------|--------|---------|-----------|-------------|
| Bluesky | 2,072 | API | ✅ Import | ✅ Timeline + Feeds | ✅ Blob hash |
| Facebook | 2,675 | HTML + JSON | ✅ ZIP parse | ❌ No live API | ✅ Blob + FS |
| Instagram | 507 | JSON | ✅ ZIP parse | ❌ No live API | ✅ Blob |
| ActivityPub | 1,271 (scaffold) | — | ❌ | ❌ | ❌ |
| RSS/Atom | 0 | — | ❌ | ❌ | ❌ |
| Threads | 0 | — | ❌ | ❌ | ❌ |

**Strengths:**
- The universal `BytescapeItem` schema (42+ fields) is comprehensive — it handles status, gallery, article, video, and link types with full syndication tracking via `share_history` event sourcing.
- Facebook connector handles both HTML and JSON export formats with resilient path lookup (normalized, prefixed, basename fallback), double-UTF-8 decoding, and off-Facebook tracker detection.
- Willow-style paths (`/{source}/{type}/{year}/{month}/{id}`) are auto-assigned on every write — this is the migration contract for the future Willow store swap.

**Weaknesses:**
- **No streaming/chunked import.** Large archives are parsed entirely in-memory. A 2GB Facebook ZIP with thousands of photos will spike memory and potentially OOM. The `import_facebook_zip` function processes the entire ZIP synchronously before emitting results.
- **Classification is heuristic-based.** `BytescapeType` assignment (Video > Gallery > Article > Link > Status) relies on field counting and MIME sniffing rather than semantic analysis — edge cases (e.g., a single photo with 600 chars of text) may misclassify.
- **No incremental import.** There's no diffing against previously imported archives — reimporting the same ZIP duplicates items unless the key (`{source}:{original_id}`) happens to collide.

### 2.3 Storage Architecture — 🟡 Functional with Caveats

```
┌─────────────────────────────────────────────────────────────────┐
│                     STORAGE TOPOLOGY                            │
├─────────────────────────────────────────────────────────────────┤
│                                                                 │
│  ┌─────────────────────────┐    ┌─────────────────────────┐    │
│  │      redb (Local)       │    │     Iroh (P2P-Synced)   │    │
│  │                         │    │                         │    │
│  │  ITEMS_TABLE ◄──────────┼────┼── media_blobs[] hashes  │    │
│  │  MESSAGES_TABLE         │    │                         │    │
│  │  VAULT_MESSAGES_TABLE   │    │  Iroh Blobs             │    │
│  │  CONTACTS_TABLE         │    │  ├─ {hash} → media      │    │
│  │  CONVERSATIONS_TABLE    │    │  └─ {hash}:thumb → WebP │    │
│  │  PEERS_TABLE            │    │                         │    │
│  │  COLLAB_DOCS_TABLE      │    │  Iroh Docs              │    │
│  │  PROFILE_LAYOUT_TABLE   │    │  └─ vault/file/{id}     │    │
│  │  GUESTBOOK_TABLE        │    │     → VaultFile JSON    │    │
│  │  AP_ACTORS_TABLE        │    │                         │    │
│  │  FOLLOWED_HASHTAGS      │    └─────────────────────────┘    │
│  │  WILLOW_WRITE_PARITY    │                                    │
│  │  POSTS_TABLE (legacy)   │                                    │
│  └─────────────────────────┘                                    │
│                                                                 │
│  ⚠️  Cross-store reference: BytescapeItem.media_blobs[]         │
│     contains Iroh blob hashes — no foreign key constraint.      │
│     Orphan blobs possible if redb row deleted without           │
│     cleaning Iroh.                                              │
│                                                                 │
│  ⚠️  All redb tables are &str → &str (JSON serialized).        │
│     No type safety at storage layer. No secondary indexes.      │
│     Every non-key query is a full table scan + filter.          │
│                                                                 │
└─────────────────────────────────────────────────────────────────┘
```

**Critical concern: Scale ceiling.** The `&str → &str` table design means every query except direct key lookup requires deserializing all rows. With 10,000+ items (realistic for a user with multi-year social history + archives), feed loads will degrade. The `header_cache` (in-memory copy of all item metadata) mitigates this for feed pagination but is invalidated on every write — a write-heavy import flow will thrash the cache.

**The Willow Migration Strategy (Option B — Hybrid Staged)** is the correct call. The `WILLOW_WRITE_PARITY` table is already capturing audit data for every write, and path-indexed queries are available behind the `BYTESCAPE_WILLOW_PATH_ONLY_READS` feature flag. The bridge is being built while the road stays open.

### 2.4 P2P Networking — 🟢 Solid

| Component | Implementation | Status |
|-----------|---------------|--------|
| Iroh Endpoint | QUIC + NAT traversal + relay fallback | ✅ Cross-network verified |
| Protocol Router | 4 ALPNs: docs, gossip, blobs, `bytescape/1.0` | ✅ |
| Custom Protocol | PING, PROFILE_EXCHANGE, CHAT_MESSAGE, FEED_REQUEST | ✅ |
| Rate Limiting (CRIT-4) | 3 conn/peer, 60 req/min, 64KB payload, stale eviction | ✅ |
| Blob Storage | Content-addressed, WebP thumbnails, dedup by hash | ✅ |
| Docs (CRDT) | Create/join namespace, tombstone deletion, compaction | ✅ |
| Gossip | Presence broadcast | ✅ (basic) |

**This is Bytescape's moat.** The P2P stack is the hardest part of the system and it works — verified across networks via Pkarr DHT relay, cross-platform (desktop ↔ Android APK). The protocol design is clean: a simple request-type enum with rate limiting, bidirectional profile exchange, and feed serving (capped at 50 items per request to prevent abuse).

**Risks:**
- **Tombstone accumulation in Iroh Docs.** CRDTs can't truly delete — tombstones pile up. The `compact_vault_files` function replaces deleted entries with small marker blobs, but this is a band-aid. Long-lived vaults will accumulate dead weight.
- **No offline queue for P2P messages.** If a peer is unreachable, the message send fails immediately. There's no store-and-forward buffer — this is a Phase 5 (Community Stations) dependency.
- **Gossip is underutilized.** Only presence broadcasts use it. The architecture spec describes gossip for group discovery, collaborative editing awareness, and network state events — none of these are implemented yet.

### 2.5 Frontend Architecture — 🟡 Functional with Caveats

| Aspect | Assessment |
|--------|------------|
| Component structure | 🟡 Large monoliths — FeedEntryCard (684L), ChatScreen (644L), ProfileBuilderScreen (657L) |
| State management | 🟢 Fine-grained Zustand stores (6 independent stores) — minimal cross-store coupling |
| Navigation | 🟡 Store-driven, no URL router. `byte://` scheme exists internally but isn't wired to browser URLs |
| Tab system | 🟢 Browser-style tabs with preserved React state (`display: none` swap) |
| Data fetching | 🟢 Stale-while-revalidate via `useUnifiedFeed` + TTL feed cache. Stale request cancellation. |
| Styling | 🟠 6,478-line monolithic CSS file. No modules, no splitting. 4 full themes in one file. |
| Bundle | 🟡 GrapesJS (~500KB) is lazy-loaded. `wouter` installed but never used. `hls.js` may be partially dead. |
| Memoization | 🟠 `FeedEntryCard` not wrapped in `React.memo` — parent re-renders cascade to all cards |
| Testing | 🟡 12 test files covering key components, but major screens (ChatScreen, VaultScreen, FeedScreen) untested |

**Strengths:** The adapter pattern (`BlueskyPost` → `FeedEntry`, `BytescapeItem` → `FeedEntry`) cleanly isolates backend data shapes from rendering. The feed cache store with 120-second TTL enables true stale-while-revalidate. The theme engine is surprisingly deep — 21 customizable CSS variables, 7 background presets, file upload for custom backgrounds.

**Weaknesses:**
- **Memory growth from simultaneous tab rendering.** All 13 screen types render at once; inactive tabs are `display: none` but their React trees, effect cleanup, and interval timers remain alive. A user with 5+ peer profile tabs will hold 5 concurrent sets of blob-resolution state, feed data, and polling timers.
- **Blob resolution waterfall.** `useBlobUrl` makes individual IPC calls per blob hash. A feed page with 20 images fires 20 sequential Tauri invocations. Batch resolution would cut IPC overhead significantly.
- **The 6,478-line CSS file** is a ticking maintenance bomb. Every agent commit touches it. Four complete theme definitions means every style change must be replicated four times.

### 2.6 Syndication & Publishing — 🟡 Functional with Caveats

**Implemented:**
- `syndicate_vault_item` posts to Bluesky via `createRecord` with rich text facets, image uploads, and link card embeds.
- `share_history` event log with `active` flags enables rollback detection (`verify_syndications`).
- Import deduplication: timeline importers skip re-importing already-syndicated items.

**Not implemented:**
- No background syndication job — syndication is currently synchronous per-item.
- No rate limiting or backoff for bulk syndication.
- No AP syndication (depends on A1.2).
- `PendingSyndication` status exists in the schema but there's no queue processor consuming it.

### 2.7 Collaborative Editing — 🟠 Partially Implemented

The Yrs (Yjs Rust port) integration is functional for **local, single-user** editing:
- Documents stored as base64-encoded Yjs binary state in `COLLAB_DOCS_TABLE`.
- Frontend `useCollabDoc` hook manages Y.Doc lifecycle with debounced persistence.
- `ArticleEditor` supports Tiptap collaboration extensions.

**Missing the critical path:** Real-time P2P sync via Gossip (C6.3), offline merge (C6.4), and Station relay (C6.5) are all unimplemented. Without gossip-based update broadcasting, "collaborative editing" is actually "local Yjs document persistence." The architecture is sound — Yjs handles conflict resolution automatically — but the transport layer connecting two editors isn't built yet.

**Fragility note:** `collab.rs` uses `blocking_read()`/`blocking_write()` on the redb database. If called from an async Tauri command handler (which they are), these can block the Tokio runtime thread. Under load, this could cause deadlocks or response timeouts.

### 2.8 ActivityPub Federation — 🟠 Partially Implemented

Seven modules (~1,271 lines) provide the structural foundation:
- ActivityStreams JSON-LD types, Actor model, HTTP Signatures (RSA-SHA256)
- Inbox processing, Outbox delivery, WebFinger resolution
- `ApActor` stored in `AP_ACTORS_TABLE`

**What's missing:** No live connection to any Mastodon/Lemmy instance. No Follow/Accept flow. No DM routing. The AP code compiles and has types, but there's no `connect_activitypub()` or live feed ingestion. This is scaffolding waiting for the A1.2 milestone.

### 2.9 Browser & WebView — 🔴 Runtime Broken

`commands/browser.rs` has 4 Rust commands. `WebViewScreen.tsx` invokes them. Everything compiles, 250 tests pass. **URLs don't load at runtime** — likely because `get_window("main")` returns `None` due to a window label mismatch in `tauri.conf.json`. This has been investigated 5 times with 5 different approaches. Only the Rust `WebviewBuilder` approach is architecturally correct — it needs focused debugging, not another rewrite.

---

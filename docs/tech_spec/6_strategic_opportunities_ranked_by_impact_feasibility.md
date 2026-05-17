## 6. Strategic Opportunities — Ranked by Impact × Feasibility

### Tier 1: High Impact, High Feasibility (Do Now)

| Opportunity | Impact | Effort | Rationale |
|-------------|--------|--------|-----------|
| **Batch blob resolution IPC** | Feed render speed ×5 | 1 session | Single biggest UX improvement per engineering hour |
| **CSS modularization** | Dev velocity, fewer regressions | 2-3 sessions | Eliminates #1 source of merge conflicts |
| **Window maximized on launch** | First impression | 5 minutes | One line in `tauri.conf.json` |
| **Wire export button** | Feature completion | 30 minutes | Backend exists, frontend button exists, just connect them |
| **Cargo warning cleanup** | Code health | 1 session | `cargo clippy --fix` + review |
| **Remove dead deps** | Bundle size, clarity | 15 minutes | `pnpm remove wouter`, audit `hls.js` |

### Tier 2: High Impact, Medium Feasibility (Next Sprint Cycle)

| Opportunity | Impact | Effort | Rationale |
|-------------|--------|--------|-----------|
| **Secondary indexes or SQLite migration** | Scale to 50K+ items | 3-5 sessions | Eliminates the performance ceiling on feed/vault queries |
| **Chunked archive import** | Handle large archives without OOM | 2-3 sessions | Critical for users with decade-long social histories |
| **AP live connection (A1.2)** | Doubles the federated network | 5-8 sessions | Unlocks Mastodon/Lemmy/Threads — the biggest user-facing expansion |
| **RSS/Atom connector** | New content type pipeline | 2-3 sessions | `feed-rs` crate is well-maintained; straightforward integration |
| **WebView debugging (B10.7)** | In-app browsing | 1-2 sessions | Root cause is likely window label mismatch — focused debugging, not rewrite |
| **Background syndication queue** | Reliable multi-network posting | 2-3 sessions | `PendingSyndication` exists in schema but has no consumer |

### Tier 3: High Impact, Long Horizon (Strategic Investment)

| Opportunity | Impact | Effort | Rationale |
|-------------|--------|--------|-----------|
| **AI-Enhanced Local Vault Search** | Killer feature — semantic search over private data | Research + 5-10 sessions | On-device LLM (ONNX/candle) for "find the photo of X." Zero-knowledge — data never leaves device. |
| **Community Station Protocol** | "The People's Cloud" — resilient P2P mesh | 10-15 sessions | Encrypted store-and-forward relay enables offline messaging, profile availability, and Yjs collab relay. |
| **Pluggable Lens Extension API** | Third-party ecosystem | 8-12 sessions | WASM/iframe sandbox for custom views (Kanban, Calendar, Analytics). Turns Bytescape into a platform. |
| **Willow Store Full Migration** | Architecture unification | 10+ sessions | Replace redb with Willow-native store for items + messages. Enables true P2P content sync. |
| **Geospatial Features (B4-B7)** | Hyperlocal social — unique market position | 15-20 sessions | Map-based discovery, local groups, marketplace. Requires `leaflet`/`maplibre-gl` + geohash indexing. |

### Tier 4: Moonshots (Research Phase)

| Opportunity | Notes |
|-------------|-------|
| **Content Provenance (C2PA)** | Prove photos are real, not AI-generated. Depends on C2PA Rust SDK maturity. |
| **Device Attestation** | Android Play Integrity / Apple DeviceCheck for bot resistance. Privacy implications need evaluation. |
| **DNS-over-HTTPS for WebView** | System-level DNS override for anti-tracking. Platform-dependent feasibility. |
| **WASM Web Portal** | Public profiles via WebAssembly Iroh node in browser. Iroh WASM support is experimental. |

---

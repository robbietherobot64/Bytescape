## Phase 5: Scale, Mobile & Web Portal 📱🌐 (MODIFIED)
**Goal:** Mobile native clients, account migration wizards, web portal, self-host packaging. Station Protocol for P2P mesh relay.

**Duration:** 8-12 weeks

### Mobile (Track M — new)

| ID | Task | Description | Effort |
|----|------|-------------|--------|
| **M-1** | Tauri Mobile lifecycle hooks | iOS `applicationWillResignActive` / Android `onTrimMemory` — trigger pre-suspend sync flush to relay within 25-second window. | 1 week |
| **M-2** | Push notification integration | APNs (iOS) + FCM (Android) registration with relay. Silent push to wake app for background sync. | 2 weeks |
| **M-3** | Responsive touch UI | CSS breakpoints, swipe gestures, pull-to-refresh, long-press context menus. Same React components. | 2-3 weeks |
| **M-4** | Mobile-optimized sync | Incremental sync with bandwidth awareness. WiFi: full sync. Cellular: headers-only, fetch bodies on demand. | 1 week |

### Account Migration (Track A)

| ID | Task | Description | Effort |
|----|------|-------------|--------|
| **A-M1** | Bluesky migration wizard | UI flow: connect existing account → export repo from source PDS → import to Bytescape PDS → sign PLC rotation → verify on network. | 2-3 weeks |
| **A-M2** | Mastodon migration wizard | UI flow: create alias on Bytescape AP instance → trigger Move from source → verify follower transfer. | 1-2 weeks |
| **A-M3** | Import existing archive | After migration, run existing archive import pipeline to pull full history into local vault. | 3-5 days |

### Web Portal (Track B)

| ID | Task | Description | Effort |
|----|------|-------------|--------|
| **B-W1** | `RestDataProvider` | HTTP `fetch()` implementation of DataProvider interface, talking to server REST API. | 1-2 weeks |
| **B-W2** | Server REST API | `axum` HTTP API serving same data as Tauri commands, for web clients. Auth via JWT. | 2-3 weeks |
| **B-W3** | Web SPA build | `pnpm build:web` — same React app with `RestDataProvider`, deployed as static assets behind Caddy. | 3-5 days |
| **B-W4** | WASM visitor portal | Read-only public profile viewer using Iroh WASM client to fetch public blobs. Blurred preview for non-authenticated visitors. | 2-3 weeks |

### Self-Host Packaging (Track I)

| ID | Task | Description | Effort |
|----|------|-------------|--------|
| **I-SH1** | One-command installer | `curl \| bash` installer — sets up Docker Compose, configures DNS prompts, generates secrets, starts stack. | 1 week |
| **I-SH2** | Admin CLI | `bytescape-admin` CLI for account management, invite codes, relay status, backup/restore. | 1-2 weeks |
| **I-SH3** | Backup/restore | Automated backup of Postgres, Iroh blob store, and config to local path or S3. Restore from backup. | 1 week |

### P2P Mesh & Station Protocol (retained from original Phase 5)

- [ ] **Station Protocol**: "Blind Relay" logic for encrypted store-and-forward. Extends the Iroh relay from Phase 4.5.
- [ ] **Collab Relay Extension**: Extend Station Protocol with Yjs document awareness relay and update buffering (enables C6.5 — always-on collaborative editing without simultaneous peer presence).
- [ ] **Auto-Docking**: Geohash-based discovery of nearest Community Station on account creation.
- [ ] **Erasure Coding**: Shard data across home station and adjacent regional nodes for redundancy.
- [ ] **Gossip Presence**: Real-time online status via `iroh-gossip` (implemented via Iroh relay).
- [ ] **Stealth Mode**: Toggle to sever all Station connections for pure device-to-device Iroh operation.

---

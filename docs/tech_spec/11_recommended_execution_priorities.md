## 11. Recommended Execution Priorities

Based on this analysis, here is the recommended priority ordering for the next development cycles:

### Immediate (This Week)
1. Add `"maximized": true` to `tauri.conf.json` window config
2. Wire the export button in SettingsScreen to `export_vault_data`
3. Remove `wouter` from package.json
4. Run `cargo clippy --fix` to clean 27 warnings

### Short-Term (Next 2 Sprints)
1. **Batch blob resolution** — new Tauri command `resolve_blob_urls_batch(hashes: Vec<String>)` returning `HashMap<String, String>`
2. **CSS modularization** — split `App.css` into per-theme and per-component files
3. **`React.memo` on FeedEntryCard** — prevent cascading re-renders in feed
4. **WebView window label fix** — check `tauri.conf.json` window labels against `get_window("main")` call

### Medium-Term (Next Quarter)
1. **RSS/Atom connector** — `feed-rs` crate, background polling, `BytescapeType::Article`
2. **ActivityPub live connection** — build on existing scaffold, target Mastodon read-only first
3. **Background syndication queue** — consume `PendingSyndication` with rate limiting + exponential backoff
4. **Secondary indexes or SQLite** — break the 10K-item performance ceiling
5. **Structured logging** — `tracing` crate with filterable spans for critical paths
6. **Email Engine (Mode A)** — linked IMAP/SMTP accounts via `async-imap` + `lettre` + `mail-parser`. ~3–4 weeks with 2 agents parallel. See §8 and Phase 6 in ROADMAP.

### Long-Term (Next 6 Months)
1. **Community Station Protocol** — encrypted store-and-forward relay
2. **Email Engine (Mode B/C)** — AP-address messaging + hosted `@bytescape.social` email (depends on Phase 5 hosting)
3. **AI local search** — on-device embedding model for semantic vault queries
4. **Lens Extension API** — WASM/iframe plugin system for third-party views
5. **Geospatial features** — map view, local groups, marketplace

---

*End of Systems Analysis. This document should be updated after each major sprint to reflect implementation progress and recalibrated priorities.*

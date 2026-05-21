## 9. Maturity Model — Where Bytescape Sits Today

| Dimension | Level | Evidence |
|-----------|-------|----------|
| **Core Data Model** | ██████████ 90% | `BytescapeItem` is comprehensive. Willow paths assigned. Share history event-sourced. |
| **Bluesky Integration** | ████████░░ 80% | Full OAuth, timeline, feeds, DMs, posting, syndication. Minor gaps (likes on feed items sometimes stale). |
| **Archive Import** | ███████░░░ 70% | FB + IG parsers work. Quality filtering improved. No chunked/streaming import. No incremental re-import. |
| **P2P Networking** | ████████░░ 80% | Iroh fully operational. Custom protocol with rate limiting. Cross-network verified. No store-and-forward. |
| **Identity & Auth** | █████████░ 90% | Dual-auth, encrypted keychain, DID hierarchy, escrow recovery. Production-grade. |
| **Feed UX** | ██████░░░░ 60% | 4-tab system works. Content filters functional. Performance cached but not profiled. |
| **Chat** | ██████░░░░ 60% | Bluesky DMs + P2P chat work. Archives imported. No offline queue. No read receipts. |
| **Vault/Files** | ███████░░░ 70% | Full file manager. Upload, preview, delete, dedup. No search. No tagging UI. |
| **Profile Builder** | █████░░░░░ 50% | GrapesJS integrated with custom widgets. Runtime broke once, fixed. No peer-to-peer serving. |
| **ActivityPub** | ██░░░░░░░░ 20% | Scaffold code. Types, signatures, inbox/outbox. No live connection. |
| **Collaborative Editing** | ███░░░░░░░ 30% | Yjs storage + Tiptap integration. No P2P sync. No awareness protocol. |
| **Browser/WebView** | █░░░░░░░░░ 10% | Compiles. Runtime broken. Window label mismatch. |
| **Geospatial** | ░░░░░░░░░░ 0% | Not started. |
| **Community Stations** | ░░░░░░░░░░ 0% | Not started. |

---

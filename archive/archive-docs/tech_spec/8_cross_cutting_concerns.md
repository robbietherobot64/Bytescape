## 8. Cross-Cutting Concerns

### 8.1 Error Handling Architecture

The Rust backend has a structured `BytescapeError` hierarchy:

```
BytescapeError
├── Auth(String)
├── Database(String)
├── Network(String)
├── Sync(String)
├── Import(String)
├── Io(std::io::Error)
├── SerdeJson(serde_json::Error)
├── Redb(redb::Error)
└── Other(String)
```

However, most Tauri commands return `Result<T, String>` — the structured error types are `.to_string()`'d before crossing the IPC bridge. The frontend catches all errors in generic `try/catch` blocks with toast-style display. There's no error categorization on the frontend (e.g., "retry-able network error" vs. "permanent auth failure").

### 8.2 Observability & Debugging

**Current state:** Minimal. No structured logging, no telemetry, no performance metrics.
- Rust uses `println!` / `eprintln!` for debug output
- No `tracing` crate integration (despite it being a standard Rust observability tool)
- Frontend has no performance monitoring (no `React.Profiler`, no `PerformanceObserver`)
- No way to inspect P2P connection state from the UI beyond "connected" / "disconnected"

**Recommended:** Add `tracing` with `tracing-subscriber` for structured, filterable logging. Emit span data for critical paths (feed fetch, archive import, P2P connection). This will be invaluable for debugging performance issues and P2P connectivity problems.

### 8.3 Testing Coverage Map

```
                    ┌──────────────────────────────┐
                    │        TEST COVERAGE          │
                    ├──────────────────────────────┤
                    │                              │
                    │  RUST BACKEND                │
                    │  ├── blob_hash.rs    ██████  │  17 tests
                    │  ├── oauth.rs        █████   │  30 tests
                    │  ├── error.rs        ███     │  
                    │  ├── classify.rs     ██      │  
                    │  ├── facebook.rs     ██      │  
                    │  ├── db.rs           █       │  
                    │  ├── iroh_sync.rs    █       │  
                    │  ├── keychain.rs     █       │  
                    │  └── (rest)          ░░░░░░  │  No tests
                    │                              │
                    │  FRONTEND                    │
                    │  ├── richtext.test   ████    │  Facet parsing
                    │  ├── useCharCount    ███     │  28 tests
                    │  ├── ThemeCustom.    ███     │  20 tests
                    │  ├── ThemePicker     ██      │  5 tests
                    │  ├── ComposeBox      ██      │  
                    │  ├── ArticleEditor   ██      │  
                    │  ├── useCollabDoc    ██      │  18 tests
                    │  ├── useLocation     █████   │  45 tests
                    │  ├── SourceBadge     █       │  
                    │  ├── RichText        █       │  
                    │  ├── ProfileBuilder  █       │  
                    │  ├── sanitize        █       │  
                    │  └── SCREENS         ░░░░░░  │  No tests
                    │                              │
                    └──────────────────────────────┘
```

**Gap:** No screen-level integration tests. `FeedScreen`, `ChatScreen`, `VaultScreen`, and `LoginScreen` — the four most important user-facing surfaces — have zero test coverage. The backend connectors (2,072L Bluesky, 2,675L Facebook) have minimal test coverage relative to their complexity.

---

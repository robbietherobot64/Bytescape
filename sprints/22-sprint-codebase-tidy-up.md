# Sprint 22: Codebase Tidy-Up (Pre-WDS-5)

**Target:** Backend + Frontend
**Type:** Maintenance / Tech Debt
**Priority:** Must complete before WDS-5 agentic development
**Audit Reference:** `docs/codebase-audit-2026-06.md`

---

## Background

WDS phases 0-4 produced comprehensive design documents (trigger map, UX scenarios, 43 page specs). Before implementing any of it, we need to clean up the codebase foundation. The audit found 17 risky production unwraps, 71 clippy warnings, a bloated frontend bundle, root directory clutter, and orphaned dependencies. Building on rubble would create more debt.

---

## Required Changes

### Task 1: Fix 71 Clippy Warnings (Backend)

Run `cargo clippy --fix --allow-dirty` first, then manually fix remaining warnings.

Key files: All `.rs` files in `bytescape-server/src/`

- 43 collapsible if statements → auto-fix
- 6 redundant closures → auto-fix
- 4 simplifiable map_or → auto-fix
- 7 unused variables → prefix with `_` or remove
- 1 unused import → remove
- 10 other → manual review

**Verification:** `cargo clippy` produces zero warnings.

### Task 2: Replace 17 Risky Production unwrap() Calls (Backend)

**Mutex lock unwraps (6):** Replace `.lock().unwrap()` with `.lock().map_err(|e| AppError::Internal(e.to_string()))?` or a helper:
- `oauth/bluesky.rs:43,53`
- `oauth/mastodon.rs:38,46`
- `api/events.rs:371,431`

**Auth user_id unwraps (4):** Replace with proper Option handling (return 401 if missing):
- `api/accounts.rs:177,332,411,514`

**Date/time unwraps (3):** Replace `.and_hms_opt(0,0,0).unwrap()` with `.and_hms_opt(0,0,0).ok_or(AppError::BadRequest("invalid date"))?`:
- `api/import_instagram.rs:48`
- `api/profile.rs:578,583`

**Socket bind unwrap (1):** Replace with proper error in `main.rs:103`:
- `socket.bind("0.0.0.0:8080".parse().unwrap())` → `let addr: SocketAddr = "0.0.0.0:8080".parse().expect("invalid bind address");` then handle bind error with `?`

**JSON/struct unwraps (2):** Replace with proper error propagation:
- `activitypub/webfinger.rs:58`
- `api/feed.rs:301`

**URL parse unwrap (1):** Replace with `Url::parse().map_err()`:
- `api/google_import.rs:42`

**Verification:** `grep -rn "\.unwrap()" bytescape-server/src/ --include="*.rs" | grep -v test | grep -v "Regex::new"` returns zero results.

### Task 3: Add Unified Error Types (Backend)

Create or expand `bytescape-server/src/error.rs` with a proper `AppError` enum using `thiserror`:

```rust
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Bad request: {0}")]
    BadRequest(String),
    #[error("Unauthorized")]
    Unauthorized,
    #[error("Not found: {0}")]
    NotFound(String),
    #[error("Internal error: {0}")]
    Internal(String),
    #[error("Lock poisoned: {0}")]
    LockPoisoned(String),
}
```

Implement `Into<axum::response::Response>` for proper HTTP status mapping (400, 401, 404, 500).

**Verification:** `cargo build` succeeds, error types are used in Task 2 changes.

### Task 4: Code-Split Frontend Bundle (Frontend)

Current: 1.3MB main JS chunk + 1.8MB WASM (matrix crypto) loaded unconditionally.

Changes in `bytescape-frontend/src/App.tsx`:
- Wrap each screen import with `React.lazy()`: EventsScreen, ForumsScreen, ExchangeScreen, ChatScreen, VaultScreen, ProfileScreen, AccountsScreen
- Wrap `Suspense` boundary with fallback spinner
- Lazy-load matrix crypto WASM: `const initMatrix = lazy(() => import('./utils/matrix'))`

Changes in `vite.config.ts`:
- Add `build.rollupOptions.output.manualChunks` to separate: vendor (react, react-dom), matrix-wasm, app

**Verification:** `npm run build` produces chunks < 500KB each, no chunk size warnings.

### Task 5: Clean Root Directory Clutter

Move files:
- `get-docker.sh` → `scripts/get-docker.sh`
- `kanban-diag.html` → `.kanban/kanban-diag.html`
- `kanban-viewer.html` → `.kanban/kanban-viewer.html`
- `FACEBOOK_PARSER_REDESIGN.md` → `docs/facebook-parser-redesign.md`
- `CADDYEOF` → delete (empty file)

Remove:
- `node_modules/` (root, 15MB, orphaned — no package.json)
- `CLAUDE.md` (legacy, superseded by AGENTS.md)

**Verification:** Root directory contains only: AGENTS.md, ARCHITECTURE.md, ROADMAP.md, README.md, KNOWN_ISSUES.md, DEPLOYMENT_GUIDE.md, opencode.json, magic-context.jsonc, start-server.sh, start-kanban-viewer.sh, plus directories.

### Task 6: Verify .gitignore (Already Done)

- `*.zip` pattern added
- `instagram-*/` and `facebook-*/` patterns updated
- Test archives (687MB) are untracked and will never be committed

**Verification:** `git status` does not show any .zip files.

---

## Files to Modify

| File | Change |
|------|--------|
| `bytescape-server/src/error.rs` | Add AppError enum with thiserror derives |
| `bytescape-server/src/api/accounts.rs` | Replace 4 auth unwraps |
| `bytescape-server/src/api/import_facebook.rs` | No change (Regex unwraps are acceptable) |
| `bytescape-server/src/api/import_instagram.rs` | Replace 1 date unwrap |
| `bytescape-server/src/api/profile.rs` | Replace 2 date unwraps |
| `bytescape-server/src/api/events.rs` | Replace 2 mutex unwraps |
| `bytescape-server/src/api/feed.rs` | Replace 1 reblog unwrap |
| `bytescape-server/src/api/google_import.rs` | Replace 1 URL parse unwrap |
| `bytescape-server/src/oauth/bluesky.rs` | Replace 2 mutex unwraps |
| `bytescape-server/src/oauth/mastodon.rs` | Replace 2 mutex unwraps |
| `bytescape-server/src/activitypub/webfinger.rs` | Replace 1 serde unwrap |
| `bytescape-server/src/main.rs` | Replace socket bind unwrap |
| `bytescape-frontend/src/App.tsx` | React.lazy() for screens, Suspense boundary |
| `bytescape-frontend/vite.config.ts` | manualChunks config |
| `.gitignore` | Already fixed |

---

## Verification Commands

```bash
# Backend
cd bytescape-server && cargo clippy 2>&1 | grep "warning:" | grep -v "generated" | wc -l  # Expect: 0
cd bytescape-server && cargo build 2>&1 | grep "warning:" | wc -l  # Expect: 0
cd bytescape-server && grep -rn "\.unwrap()" src/ --include="*.rs" | grep -v test | grep -v "Regex::new" | wc -l  # Expect: 0

# Frontend
cd bytescape-frontend && npm run build 2>&1 | grep "Some chunks are larger" | wc -l  # Expect: 0
cd bytescape-frontend && npx tsc --noEmit 2>&1 | wc -l  # Expect: 0

# Root hygiene
ls *.zip 2>/dev/null | wc -l  # Expect: 0 (or files exist but untracked)
git status --porcelain | grep "\.zip" | wc -l  # Expect: 0
```

---

## Boundaries

- **Do NOT** change any API behavior or endpoints — only error handling
- **Do NOT** refactor the tauri-browser crate (out of scope)
- **Do NOT** add new features
- **Do NOT** modify migration files
- **Do NOT** touch the Regex::new().unwrap() calls in import_facebook.rs (they're compile-time constants)
- **Do NOT** reorganize module structure (splitting api/ is future work)

---

## Post-Sprint Handoff

Update ROADMAP.md:
- Add "Codebase Tidy-Up" to Done section
- Update Known Issues to reflect unwraps resolved
- Note: Codebase is now contributor-ready (zero clippy warnings, zero risky unwraps, clean root)
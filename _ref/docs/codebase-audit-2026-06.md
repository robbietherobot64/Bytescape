# Bytescape Codebase Audit

**Date:** 2026-06-14
**Scope:** Pre-WDS-5 structural review before agentic development

---

## Executive Summary

The codebase compiles and runs, but has accumulated technical debt across 5 sprints of incremental work. Before building the WDS-4 scenarios on this foundation, we need to address: production unwrap() calls (39 in request paths), 71 clippy warnings, a 1.3MB frontend bundle, orphaned root node_modules, and missing .gitignore patterns for test archives. These are fixable in a single tidy-up sprint.

---

## Codebase Metrics

| Component | Files | Lines | Status |
|-----------|-------|-------|--------|
| bytescape-server (Rust) | 68 | 17,965 | Compiles with 12 warnings |
| bytescape-frontend (React/TS) | 66 | 6,554 | Builds clean, TypeScript passes |
| tauri-browser (Rust) | 69 | 31,865 | Not audited (desktop wrapper) |
| Migrations | 26 | N/A | Manual application (by design) |

---

## Issues Found

### CRITICAL — Fix Before Building

#### 1. Production unwrap() Calls (17 risky, 33 acceptable)

**Total non-test unwraps: 50.** After review, 33 are `Regex::new().unwrap()` (compile-time constants — acceptable), leaving **17 genuinely risky unwraps** that can panic on runtime input.

**Risky unwraps by category:**

| Category | Count | Files | Risk |
|----------|-------|-------|------|
| Mutex lock().unwrap() | 6 | oauth/bluesky.rs, oauth/mastodon.rs, api/events.rs | Panic if another thread panicked while holding lock |
| Auth user_id unwrap() | 4 | api/accounts.rs:177,332,411,514 | 500 on missing/invalid auth |
| Date/time unwrap() | 3 | api/import_instagram.rs:48, api/profile.rs:578,583 | Crash on malformed dates |
| Socket bind unwrap() | 1 | main.rs:103 | Crash instead of clean error if port taken |
| JSON/struct unwrap() | 2 | activitypub/webfinger.rs:58, api/feed.rs:301 | Crash on malformed AP objects |
| URL parse unwrap() | 1 | api/google_import.rs:42 | Crash on bad OAuth URL |

**Acceptable unwraps (33):** `Regex::new().unwrap()` in api/import_facebook.rs — these are static patterns that either compile or the code is broken. Equivalent to a compile error.

**Fix:** Replace risky unwraps with `?` operator and proper error propagation, or `.lock().map_err()` for mutex.

#### 2. Inconsistent Error Handling

The `error.rs` module exists but is barely referenced. Most API handlers likely use ad-hoc error types or inline `Result<_, Box<dyn Error>>`. A unified error enum (thiserror-based) covering all API error variants would make error handling consistent and enable proper HTTP status code mapping.

---

### HIGH — Fix Soon

#### 3. Frontend Bundle Size (1.3MB main JS + 1.8MB WASM)

The matrix crypto WASM (1.8MB) loads unconditionally even for users who never use E2EE chat. The main JS bundle (1.3MB) includes all screens without code-splitting.

**Fix:**
- Lazy-load matrix crypto WASM: `const MatrixCrypto = lazy(() => import('./utils/crypto'))`
- React.lazy() for route-level code splitting on screens
- Vite manual chunks to separate vendor (React, etc.) from app code

#### 4. Test Archive Files in Project Root

```
facebook-rabiezaater-2025-01-12-TwiR2QHB.zip  673MB
instagram-xxlovingislivingxx-2026-02-14-mJPT9jCF.zip  14MB
```

Not tracked by git (good), but the .gitignore patterns only match directories (`facebook-*/`), not `.zip` files. Fixed: added `*.zip` to .gitignore.

#### 5. Orphaned Root node_modules (15MB)

No root package.json exists, yet 38 packages are installed in `node_modules/` at the project root (likely from magic-context or kanban dependencies). Should be moved to a proper location or removed and re-installed via a root package.json.

---

### MEDIUM — Fix During Tidy-Up

#### 6. Clippy Warnings (71 total)

| Category | Count | Auto-fixable? |
|----------|-------|---------------|
| Collapsible if statements | 43 | Yes (`cargo clippy --fix`) |
| Redundant closures | 6 | Yes |
| Simplifiable map_or | 4 | Yes |
| Unused variables | 7 | Yes |
| Unused imports | 1 | Yes |
| Other | 10 | Mostly yes |

**Fix:** `cargo clippy --fix --allow-dirty` handles ~50 of 71 automatically. Manual review for remaining.

#### 7. Root Directory Clutter

Files that don't belong in the project root:
- `get-docker.sh` (22KB) — move to `scripts/`
- `kanban-diag.html` / `kanban-viewer.html` — move to `.kanban/`
- `CADDYEOF` — remove or move to `docs/`
- `FACEBOOK_PARSER_REDESIGN.md` — move to `docs/`
- `CLAUDE.md` — legacy, content now in AGENTS.md

#### 8. Large API Module (10,342 lines)

The `api/` directory has 16 files. Some files are large and could be split:
- `api/import_facebook.rs` — parser + handler in one file
- `api/import_instagram.rs` — same pattern
- `api/accounts.rs` — handles link + signup + multiple OAuth flows

---

### LOW — Nice to Have

#### 9. Tauri Browser AP Code Duplication

`tauri-browser/src/activitypub/` has its own AP parsing (parser.rs, outbox.rs, actor.rs) that may duplicate logic in `bytescape-server/src/activitypub/`. This should be audited for consistency when the desktop app is revived.

#### 10. Missing Formal Migrations for ALTER TABLE Changes

Per KNOWN_ISSUES, `posts.start_time`, `end_time`, and `location` columns were added via ALTER TABLE but need formal migration files. The `posts.original_platform` column was changed from enum to text without a migration.

---

## .gitignore Fixes Applied

```diff
- instagram-gostaticband-*/
- facebook-*/
+ instagram-*/
+ facebook-*/
+ *.zip
```

This ensures:
- Any pattern of instagram/facebook directory or zip is ignored
- All .zip files are ignored (test archives won't leak into commits)

---

## Recommended Tidy-Up Sprint

### Priority Order

| # | Task | Effort | Impact |
|---|------|--------|--------|
| 1 | Fix .gitignore (DONE) | Done | Prevents 687MB leak |
| 2 | Fix 71 clippy warnings | 30 min | Clean compilation |
| 3 | Replace 17 risky production unwrap() calls | 2-3 hrs | Server stability |
| 4 | Add unified error types (thiserror) | 2-3 hrs | Consistent error handling |
| 5 | Code-split frontend bundle | 1-2 hrs | 60%+ bundle reduction |
| 6 | Lazy-load matrix crypto WASM | 30 min | 1.8MB saved for non-chat users |
| 7 | Clean root directory clutter | 30 min | Contributor onboarding |
| 8 | Remove orphaned root node_modules | 5 min | 15MB cleaned |
| 9 | Add missing formal migrations | 1 hr | Schema consistency |

### Total Estimated Effort: ~8-10 hours

---

## Status: COMPLETE

All tasks from this audit have been executed in Sprint 22. See `sprints/22-sprint-codebase-tidy-up.md`.

### Results
- Clippy warnings: 71 → 0 ✓
- Production unwraps: 17 → 0 (remaining unwraps are test-only or Regex::new compile-time) ✓
- Unified error types: AppError enum with thiserror added ✓
- Frontend main bundle: 1.3MB → 233KB (+ lazy-loaded chunks) ✓
- Matrix WASM: lazy-loaded on demand ✓
- Root directory: cleaned ✓
- Orphan node_modules: removed ✓
- .gitignore: *.zip added ✓

---

## Contributor Readiness Checklist

After the tidy-up sprint, the codebase should pass these checks:

- [ ] `cargo clippy` — zero warnings
- [ ] `cargo build` — zero warnings
- [ ] `npm run build` (frontend) — no chunk size warnings
- [ ] No `.unwrap()` in production request paths (tests are fine)
- [ ] `.gitignore` covers test archives, ZIPs, and build artifacts
- [ ] Root directory is clean (only project-level files)
- [ ] Error handling is consistent (unified error enum)
- [ ] CONTRIBUTING.md or AGENTS.md explains how to set up and run the project
- [ ] New contributor can clone, build, and run in under 15 minutes
# Known Issues

Tracked bugs and feature gaps that are acknowledged but not yet resolved.

---

## ISSUE-002: Client hangs at loading screen after Sprint v29 (2026-05-18) 🔥

**Priority:** Critical  
**Status:** Open — investigation in progress  
**Track:** Backend (A) — startup path  
**Reported:** 2026-05-18  

### Description

After completing Sprint v29 (identity-first architecture), the Tauri client displays "Starting bytescape..." with an hourglass and never advances. `setLoading(false)` at `App.tsx:294` never executes — `checkAuth()` at `App.tsx:275` either crashes or the backend `check_auth_status` command panics/hangs.

### Verified Working
- `npx tsc --noEmit`: zero errors ✅
- `cargo check`: clean ✅ (2 warnings fixed)
- Vite build: succeeds ✅
- Frontend tests: 289/289 ✅, Backend tests: 31/31 ✅

### Suspected Root Causes

1. **Keychain deserialization:** `LinkedAccount` gained `write_capable`/`archived` with `#[serde(default)]` — safe, but needs fresh keychain test.
2. **AP server background panic:** `activitypub/server.rs` spawned at `lib.rs:853` with 2s delay. If `ApServer::start()` panics inside spawn, it's silently swallowed but shouldn't hang main thread.
3. **Mutex deadlock in `check_auth_status`:** `EncryptedKeychain` uses `std::sync::Mutex`. `check_auth_status` calls `load_session()` (locks then drops), then `ensure_web_did()` (locks again). But `check_auth_status` runs on Tokio thread — `std::sync::Mutex::lock()` blocks the OS thread. If the background AP server spawn (also Tokio) holds the keychain lock while sleeping on a 2s timer, the main task deadlocks on the OS thread.

### Debugging Plan
1. Add `eprintln!` to each tier of `check_auth_status` to see where it stalls.
2. Test with fresh app data (delete keychain.json, db.redb, master_key).
3. Disable AP server startup in `lib.rs` temporarily to isolate.
4. Check for keychain mutex contention from background tasks.

### Files Involved
- `src/App.tsx:171,275-295` — loading state + checkAuth
- `src-tauri/src/commands/auth.rs:110-150` — check_auth_status
- `src-tauri/src/keychain_encrypted.rs:928-951` — load_session
- `src-tauri/src/keychain_encrypted.rs:445-472` — ensure_web_did
- `src-tauri/src/lib.rs:851-882` — AP server background spawn
- `src-tauri/src/activitypub/server.rs:50-97` — ApServer::start()

---

## ISSUE-001: Bluesky rich link embeds not rendering

**Priority:** Low  
**Status:** Open  
**Track:** Frontend (B) / Backend (A) — cross-track  
**Reported:** 2026-03-16  

### Description

When sharing a post to Bluesky via the RepostModal "share as link" flow, URLs in the post body appear as bare text links instead of rich preview cards.

### Files involved
- `src/components/RepostModal.tsx` — `buildLinkCard()`, `extractExternalUrls()`
- `src-tauri/src/commands/posting.rs` — `publish_post_v2`, embed builder (lines 372-390)
- `src-tauri/src/commands/unfurl.rs` — `unfurl_link` command

---

## Resolved Issues

1. **P2P Keepalive Concurrency Exhaustion** — Refactored to parallel `Promise.allSettled()`.
2. **Database Lock Race Condition** — `await Promise.allSettled()` before releasing import guard.
3. **Memory Leak in FeedCacheStore** — LRU eviction with `MAX_CACHE_TABS = 15`.
4. **Mastodon Feed Pagination Failure** — Added `max_id` cursor propagation.
5. **HMR State Collision** — Replaced counter with crypto-safe random ID generator.

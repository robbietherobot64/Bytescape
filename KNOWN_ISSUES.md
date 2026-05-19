# Known Issues

Tracked bugs and feature gaps that are acknowledged but not yet resolved.

---

## ISSUE-002: Client hangs at loading screen after Sprint v29 (2026-05-18) 🔥

**Priority:** Critical  
**Status:** Partial fix applied — needs runtime verification  
**Track:** Backend (A) — startup path  
**Reported:** 2026-05-18  
**Last Updated:** 2026-05-19  

### Description

After completing Sprint v29 (identity-first architecture), the Tauri client displays "Starting bytescape..." with an hourglass and never advances. `setLoading(false)` at `App.tsx:294` never executes — `checkAuth()` at `App.tsx:275` either crashes or the backend `check_auth_status` command panics/hangs.

### Verified Working
- `npx tsc --noEmit`: zero errors ✅
- `cargo check`: clean ✅
- Vite build: succeeds ✅
- Frontend tests: 289/289 ✅, Backend tests: 31/31 ✅

### Fixes Applied (2026-05-19)

1. **OAuth restore timeout (auth.rs:132-145):** Added `tokio::time::timeout(10s, ...)` around `state.oauth_manager.restore_session(&did)`. Previously this call had no timeout and could hang indefinitely if the Bluesky OAuth server was unreachable or the session was invalid. Now it fails after 10s and the command continues.

2. **Diagnostic logging:** Added `eprintln!` instrumentation throughout the startup path:
   - `lib.rs` setup block: `[lib.rs setup] START` / `COMPLETE`
   - `setup_iroh_node` (node.rs): `[setup_iroh_node] START` → `Loading Iroh secret` → `Endpoint bound` → `COMPLETE`
   - `load_session` (keychain_encrypted.rs): `[load_session] START` → `Lock acquired` → `Cache hit/miss` → `Disk load OK`
   - `load_encrypted` (keychain_encrypted.rs): `[load_encrypted] START` → `Deriving key (Argon2)` → `Key derived` → `Decrypted OK`
   - `check_auth_status` (auth.rs): `[check_auth_status] START` → `Tier 1/2/3` → `Returning AuthStatus` / `None`

### How to Debug Next Session

Run `cargo tauri dev` and check stderr for the `[...]` prefixed logs. The last log printed before the hang identifies the stuck operation:
- If `[setup_iroh_node]` never prints `COMPLETE` → Iroh endpoint binding is hanging
- If `[load_session]` never prints `Lock acquired` → keychain mutex deadlock from background task
- If `[load_encrypted]` hangs at `Deriving key (Argon2)` → Argon2 is slow (expected ~100ms, not infinite)
- If `[check_auth_status]` hangs at `OAuth session detected, restoring...` → OAuth restore was the culprit (now has 10s timeout)
- If `[check_auth_status]` never prints `START` → `setup_iroh_node` is blocking the IPC queue

### Remaining Suspected Root Causes

1. **Keychain deserialization on existing data:** `LinkedAccount` gained `write_capable`/`archived` with `#[serde(default)]` — should be backward compatible, but test with fresh keychain to rule out.
2. **AP server background panic:** `activitypub/server.rs` spawned at `lib.rs:853` with 2s delay. If `ApServer::start()` panics inside spawn, it's silently swallowed but shouldn't hang main thread.
3. **Mutex deadlock:** `EncryptedKeychain` uses `std::sync::Mutex`. If a background task holds the lock while sleeping, the main IPC thread blocks. The diagnostic logs will confirm if this is the case.

### Files Changed
- `src-tauri/src/commands/auth.rs` — Added 10s timeout to OAuth restore + tier logging
- `src-tauri/src/commands/node.rs` — Added step-by-step logging to `setup_iroh_node`
- `src-tauri/src/keychain_encrypted.rs` — Added logging to `load_session` and `load_encrypted`
- `src-tauri/src/lib.rs` — Added setup block START/COMPLETE markers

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

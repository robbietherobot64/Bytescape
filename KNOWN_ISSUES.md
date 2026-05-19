# Known Issues

Tracked bugs and feature gaps that are acknowledged but not yet resolved.

---

## ISSUE-002: Client hangs at loading screen after Sprint v29 (2026-05-18) 🔥

**Priority:** Critical  
**Status:** Resolved  
**Track:** Backend (A) + Frontend (B)  
**Reported:** 2026-05-18  
**Fixed:** 2026-05-19  

### Root Cause (confirmed via terminal logs)

Three compounding issues:
1. **`std::sync::Mutex` deadlock**: `check_auth_status` held the keychain lock during Argon2 key derivation (~100ms). React StrictMode double-invoked `initApp()`, causing two concurrent calls to deadlock on the OS thread.
2. **Blocking startup sequence**: `initApp()` sequentially `await`ed `setup_iroh_node` and `migrate_willow_paths` before calling `checkAuth()`. If either hung, the loading screen persisted indefinitely.
3. **No timeout on `check_auth_status`**: The IPC invoke had no timeout, so a hung backend command would block the frontend forever.

### Fixes Applied
- Release lock before `load_encrypted()`/`save_encrypted()` in 6 startup-path methods
- Fire-and-forget `setup_iroh_node` and `migrate_willow_paths` so `checkAuth()` runs immediately
- 15s `Promise.race` timeout on `check_auth_status` IPC invoke
- 10s `tokio::time::timeout` on OAuth `restore_session()`
- 20s safety timeout in `initApp` useEffect as last-resort fallback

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

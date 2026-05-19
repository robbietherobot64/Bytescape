# Known Issues

Tracked bugs and feature gaps that are acknowledged but not yet resolved.

---

## ISSUE-002: Client hangs at loading screen after Sprint v29 (2026-05-18) 🔥

**Priority:** Critical  
**Status:** Fixed — root cause identified and resolved  
**Track:** Frontend (B) — startup sequencing  
**Reported:** 2026-05-18  
**Fixed:** 2026-05-19  

### Root Cause

`initApp()` in `App.tsx` sequentially `await`ed two potentially long-running IPC commands **before** calling `checkAuth()`:

```typescript
await invoke('setup_iroh_node');      // Could hang on network bind
await invoke('migrate_willow_paths'); // Could hang on DB scan
await checkAuth();                    // Never reached if either hangs
```

`setLoading(false)` lives at the end of `checkAuth()`. If `setup_iroh_node` or `migrate_willow_paths` hung (even briefly on a slow network or large database), the loading screen would persist indefinitely.

### Fix Applied

1. **Fire-and-forget background tasks** (`App.tsx:220-237`): `setup_iroh_node` and `migrate_willow_paths` now run as unawaited promises. `checkAuth()` is called immediately, unblocking the loading screen.

2. **15-second timeout on `check_auth_status`** (`App.tsx:280-284`): Added `Promise.race` with a 15s timeout as a safety net. If the Rust command hangs for any reason, the app still proceeds.

3. **10-second timeout on OAuth restore** (`commands/auth.rs:132-145`): Added `tokio::time::timeout` around `oauth_manager.restore_session()` to prevent indefinite network hangs.

### Diagnostic Logging Added

`eprintln!` instrumentation throughout the startup path (for future debugging):
- `lib.rs` setup block: `[lib.rs setup] START` / `COMPLETE`
- `setup_iroh_node`: `[setup_iroh_node] START` → `Endpoint bound` → `COMPLETE`
- `load_session`/`load_encrypted`: cache hit/miss, Argon2 timing
- `check_auth_status`: tier 1/2/3 progress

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

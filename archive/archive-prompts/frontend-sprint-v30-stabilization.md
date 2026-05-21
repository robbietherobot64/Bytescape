# Frontend Sprint v30 — Performance Stabilization & Debt Cleanup

**Priority:** HIGH — Stabilization before any new features  
**Depends on:** Sprint v29 complete  
**Estimated effort:** Small (3-4 tasks)  
**Goal:** Fix v29-introduced double-init in development, remove callers of dead commands, clean up diagnostic noise.

---

## Mission

v29 landed the identity-first UI (SubscriptionsScreen, content-kind chips, Settings rewrite). The frontend works but:
1. **React StrictMode causes double-init** in development — two IPC calls to `check_auth_status`, `setup_iroh_node`, etc. This doubles startup work and was a contributing factor to the loading screen bug.
2. **Some components still reference removed per-platform concepts** — old source dropdown items, per-platform nav items, dead import paths.
3. **Diagnostic console.log spam** from the loading screen bugfix is still present.

**This sprint cleans up v29 frontend debt before v31 feature work begins.**

---

## Task F30-1: Add useRef Guard to Prevent Double-Init 🔴 CRITICAL

React StrictMode (development only) intentionally double-invokes `useEffect` callbacks. This causes `initApp()` to run twice, doubling IPC calls and contributing to the startup performance regression.

**Do:**
1. Add a `useRef(false)` guard in `App.tsx` that prevents `initApp()` from running more than once.
2. The pattern: `const initializedRef = useRef(false); useEffect(() => { if (!initializedRef.current) { initializedRef.current = true; initApp(); } }, []);`
3. This is safe because StrictMode double-invocation is development-only behavior. In production, the effect runs once. The ref guard is harmless either way.

**Verification:** In `cargo tauri dev` (development with StrictMode), the terminal should show exactly ONE `[check_auth_status] START` log, not two. `setup_iroh_node` should appear once.

---

## Task F30-2: Remove Frontend Callers of Dead Backend Commands 🟡

The backend sprint (B30-1) removes live Mastodon/Threadiverse commands from `lib.rs`. The frontend should not call commands that no longer exist.

**Do:**
1. Search `src/` for any `invoke()` calls to commands being removed in B30-1:
   - `mastodon_get_timeline`, `mastodon_get_following`, `mastodon_get_followers`
   - `mastodon_favourite`, `mastodon_unfavourite`, `mastodon_reblog`, `mastodon_unreblog`
   - `mastodon_follow`, `mastodon_unfollow`, `mastodon_follow_hashtag`, `mastodon_unfollow_hashtag`
   - `fetch_lemmy_feed`, `fetch_forums_feed`
   - `link_threadiverse_account`, `login_lemmy`, `subscribe_lemmy_community`
2. If found in live components, remove the callers.
3. If found in `DataProvider` or `TauriDataProvider`, remove the methods.
4. If found in `MockDataProvider` (for tests), remove the mock methods.
5. Run `npx tsc --noEmit` and `pnpm test` to verify.

**Verification:** No TypeScript errors about missing commands. Tests still pass.

---

## Task F30-3: Clean Up Diagnostic console.log Spam 🟡

The loading screen bugfix added `console.log` and `console.error` statements to `checkAuth()`, `loadArchiveStats()`, and `initApp()`. These produce noisy output on every startup.

**Do:**
1. Keep ONLY the `console.error` for the safety timeout: `[SAFETY] initApp took >20s, forcing app to proceed`
2. Remove all `[checkAuth]` prefixed logs
3. Remove all `[loadArchiveStats]` prefixed logs
4. Keep the `try/catch` structure (don't change the logic, just remove log lines)

**Verification:** Browser console is clean on startup (only the safety timeout log remains as an error-level guard).

---

## Task F30-4: Performance — Remove StrictMode in Development (Optional) 🟢

If the `useRef` guard (F30-1) is insufficient to resolve the double-init performance issue, remove `<React.StrictMode>` from `main.tsx` as a fallback.

**Do:**
1. Check `src/main.tsx` for `<React.StrictMode>` wrapper.
2. If present, remove it (wrap children directly in `<DataProviderRoot>` instead).
3. This is acceptable because StrictMode's double-invocation is a development tool, not a production behavior. The value of detecting side-effect bugs is outweighed by the confusion and performance cost it's causing.

**Verification:** `initApp()` runs exactly once in development. No duplicate IPC calls.

---

## Verification Checklist

- [ ] `npx tsc --noEmit` passes with zero errors
- [ ] `pnpm test` — all 289 frontend tests pass
- [ ] App starts with exactly ONE `[check_auth_status] START` in terminal (not two)
- [ ] No `TypeError: ... is not a function` or missing-command errors in browser console
- [ ] Browser console is clean on startup (minimal noise)
- [ ] App navigates to login/feed screen promptly after startup

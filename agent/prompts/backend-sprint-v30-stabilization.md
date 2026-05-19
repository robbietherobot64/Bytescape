# Backend Sprint v30 — Performance Stabilization & Debt Cleanup

**Priority:** HIGH — Stabilization before any new features  
**Depends on:** Sprint v29 complete  
**Estimated effort:** Medium (6-8 tasks)  
**Goal:** Fix v29-introduced performance regression, remove dead code, close open security items.

---

## Mission

v29 landed the identity-first architecture (Source enum 11→5, AP reader, AP server, subscription model). It works, but:
1. **The app is measurably slower** — cumulative Argon2 derivation on keychain reads, AP server starts unconditionally, dead legacy commands still registered.
2. **Four security findings (SEC-8/9/10/12) from the May 17 audit are still open.**
3. **Legacy per-platform commands contradict the v29 architecture** — Mastodon and Threadiverse live commands are still registered and callable.

**This sprint pays down v29 debt before v31 feature work begins.**

---

## Task B30-1: Remove Live Per-Platform Commands 🔴 CRITICAL

The architecture says Mastodon/Lemmy/PieFed/mbin are all `ActivityPub`. But `lib.rs` still registers:
- `mastodon_get_timeline`, `mastodon_get_hashtag_timeline`, `mastodon_get_following`, `mastodon_get_followers`, `mastodon_favourite`, `mastodon_unfavourite`, `mastodon_reblog`, `mastodon_unreblog`, `mastodon_reply`, `send_ap_dm`, `send_mastodon_dm`, `mastodon_follow`, `mastodon_unfollow`, `mastodon_follow_hashtag`, `mastodon_unfollow_hashtag`, `mastodon_get_followed_tags` (and several more)
- `fetch_lemmy_feed`, `fetch_forums_feed`
- `link_threadiverse_account`, `login_lemmy`, `subscribe_lemmy_community`

**Do:**
1. Remove all Mastodon live-timeline/interaction/follow commands from `lib.rs` invoke_handler registration.
2. Remove all Threadiverse live commands from registration.
3. Mark the command functions as `#[allow(dead_code)]` or delete them entirely if no migration utility references them.
4. Keep Mastodon **auth/session/hashtag** commands that are needed for migration flow (`mastodon_register_app`, `mastodon_complete_auth`, `mastodon_get_session`, `mastodon_disconnect`).
5. Run `cargo check` to confirm no dangling imports.
6. Run `npx tsc --noEmit` to confirm frontend doesn't call removed commands.

**Verification:** `cargo check` passes, no warnings about unused `mod` or `pub use`, frontend compiles.

---

## Task B30-2: Amortize Key Derivation in check_auth_status 🔴 CRITICAL

The encrypted keychain calls `derive_key()` (Argon2id) on every `load_encrypted()` call. Within a single `check_auth_status` invocation, `load_encrypted()` is called indirectly through:
- `load_session()` (Tier 1)
- `get_identity_recovery_status()` (Tier 2)
- `get_local_username()` (Tier 2 if local identity exists)
- `get_mastodon_session()` (Tier 3)
- `get_web_did()` / `ensure_web_did()` (Tier 1 & 2 return paths)

Each costs ~100ms CPU for Argon2. That's 300-500ms cumulative.

**Do:**
1. Add a `session_key: RefCell<Option<[u8; 32]>>` field to `EncryptedKeychain`.
2. In `derive_key()`, check `session_key` first. If present, return cached key.
3. In `load_encrypted()`, derive the key once at first call, cache it, and reuse for all subsequent calls within the same session.
4. Clear the session key on `save_encrypted()` (because the salt changes on each save).
5. The key is already zeroized by `zeroize::Zeroizing` on the master password — ensure `session_key` uses `zeroize::Zeroizing` too.

**Verification:** Startup terminal should show `[check_auth_status] START` → `[check_auth_status] Returning ...` (or `No session found`) in under 200ms cumulative for the auth check, not 500ms+.

---

## Task B30-3: Gate AP Server Startup on Identity Existence 🟡

The axum AP server (`activitypub/server.rs`, 244 lines) spawns **unconditionally** on every app launch (2s delay), even for users with no AP identity. This is wasteful.

**Do:**
1. In `lib.rs` setup (line 852-883), before spawning the AP server, check `state.keychain.get_local_username()`.
2. Only spawn if the user has an identity (local_username is Some).
3. Also check if `ensure_web_did()` returns Some — skip if not.
4. Log: `"Startup: AP server skipped (no identity)"` when gated.

**Verification:** Fresh install should NOT start the AP server. Existing user with identity should still start it.

---

## Task B30-4: Close Open Security Findings 🟡

From the May 17 audit, four security items are still open:
- **SEC-8**: Input validation gaps (specifics in audit report)
- **SEC-9**: Rate limiting gaps
- **SEC-10**: Sensitive data exposure risk
- **SEC-12**: Dependency vulnerability

**Do:**
1. Review each finding, implement the fix specified in the audit report.
2. If a finding requires architectural decisions beyond this sprint, document the decision and close with rationale.
3. Update SECURITY.md with closed status.

**Verification:** All four items status changed from Open to Resolved (or Documented with rationale).

---

## Task B30-5: Fix commands/mastodon.rs Imports 🟡

`commands/mastodon.rs` still references `connectors::mastodon::...` even though `connectors/mastodon.rs` moved to `connectors/archived/mastodon.rs`. This works because of re-export but is incorrect architecture.

**Do:**
1. Update imports to point to `connectors::archived::mastodon` if still needed.
2. Remove the re-export in `connectors/mod.rs` that papers over this.
3. Remove any live API calling code that shouldn't be used post-v29.

**Verification:** `cargo check` passes with correct import paths.

---

## Task B30-6: Convert Diagnostic Logging to trace/info Levels 🟡

The `eprintln!` diagnostic logs from the bugfix are verbose and always-on. Convert to proper logging.

**Do:**
1. Replace `eprintln!("[check_auth_status] ...")` with `tracing::info!` or `log::info!`.
2. Replace `eprintln!("[load_session] ...")` , `[load_encrypted] ...`, etc. with `tracing::debug!`.
3. Start the app with `RUST_LOG=info` to see auth flow, `RUST_LOG=debug` for full crypto timing.

**Verification:** Startup is clean without `RUST_LOG` set, diagnostic info appears with `RUST_LOG=info`.

---

## Verification Checklist

- [ ] `cargo check` passes with zero errors and zero warnings
- [ ] `cargo test` — all 31 tests still pass
- [ ] `npx tsc --noEmit` passes with zero errors
- [ ] `cargo clippy -- -D warnings` passes (no new warnings)
- [ ] App starts in under 3 seconds (auth check completes quickly)
- [ ] Fresh install does NOT spawn AP server
- [ ] Existing user WITH identity still gets AP server
- [ ] No Mastodon live-timeline commands in `lib.rs` invoke_handler
- [ ] All four SEC- items resolved
- [ ] No `eprintln!` diagnostic noise on clean startup

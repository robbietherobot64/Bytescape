# Sprint 13 — Post-Mortem: Fix Fediverse Login Failures

## What we did

Fixed three concrete failures from Sprint 12 user testing:

1. **Mastodon/Pixelfed silent failure** → Better error handling in `fediverse_authorize`, detects app registration failure (403/404) and returns clear `BadRequest` with actionable message. Added OAuth success redirect handling at app level (auto-opens Accounts tab with success notification).

2. **Lemmy login works but no subscriptions** → Fixed Lemmy authentication to use `?auth=JWT` query parameter instead of `Authorization: Bearer` header (Lemmy's actual auth method). Added tracing to see API responses. Log subscription creation failures instead of swallowing them.

3. **PieFed 404 on app registration** → Removed PieFed from OAuth flow, returns clear error "PieFed does not support third-party app registration."

## Changes made

### Backend (13a)
- `api/oauth.rs` — Better error handling for Mastodon/Pixelfed app registration failure, remove PieFed OAuth
- `oauth/lemmy.rs` — Fix auth to use `?auth=JWT` query param, add tracing
- `api/accounts.rs` — Log Lemmy subscription creation failures
- `oauth/mastodon.rs` — Add tracing to `start_oauth_flow`

### Frontend (13b)
- `App.tsx` — OAuth success redirect handling at app level (notification toast, auto-open Accounts tab)
- `AccountsScreen.tsx` — Error sanitization (strip HTML, truncate), sessionStorage tracking for OAuth pending state
- `LoginFlow.tsx` — OAuth success redirect handling to continue with setup flow

## Verification
- `cargo check` — passed (0 errors)
- `cargo test` — passed (14/14)
- `npx tsc --noEmit` — passed (0 errors)

## Post-Mortem Questions

1. **What did you think of the result?**
2. **What should we change about the process?**
3. **What should the next sprint focus on?**

---

Please test the following and mark them working or not in `sprints/user-feedback.md`:

1. **Mastodon on restrictive instance**: Try an instance that blocks app registration → verify clear error message (not silent failure)
2. **Mastodon on permissive instance**: Try an instance that allows app registration → verify OAuth flow starts, after authorization returns to app with success notification, account appears in Accounts tab
3. **Lemmy**: Login with Lemmy credentials → verify communities appear in sidebar Feeds section
4. **PieFed**: Try a PieFed instance → verify clear error message about unsupported platform

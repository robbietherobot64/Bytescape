# Sprint 12 — Post-Mortem: Fix Fediverse Login

## What we did

Fixed the broken Fediverse login approach from Sprint 11a. The credential-based approach failed for all platforms due to three root causes:

1. **Mastodon password grant deprecated** (removed in 4.3+) → switched to OAuth flow
2. **Platform detection silently fell back to Mastodon** → now returns clear errors
3. **PieFed unsupported** → added to detection list

## Changes made

### Backend (12a)
- `oauth/nodeinfo.rs`: Removed silent Mastodon fallback, added PieFed/Friendica/Akkoma/Pleroma detection, support nodeinfo 2.1, better error messages
- `oauth/mastodon.rs`: Added `start_oauth_flow` function
- `api/oauth.rs`: Added `POST /api/auth/fediverse/authorize` endpoint
- `api/accounts.rs`: Updated `"fediverse"` arm to reject Mastodon/Pixelfed credentials (redirect to OAuth), keep Lemmy JWT login

### Frontend (12b)
- `api.ts`: Added `fediverseAuthorize` function
- `AccountsScreen.tsx`: Two-step flow (detect → OAuth or credential)
- `LoginFlow.tsx`: Same two-step flow for onboarding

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

1. **Mastodon OAuth**: Accounts screen → "Fediverse Account" → enter `mastodon.social` → "Continue" → should redirect to Mastodon OAuth
2. **Lemmy credential**: Accounts screen → "Fediverse Account" → enter `lemmy.world` → "Continue" → should show credential form → enter credentials → should link account + import communities
3. **Pixelfed OAuth**: Same with `pixelfed.social` → should redirect to OAuth
4. **Unknown instance**: Enter invalid URL → should show clear error (not silent fallback)
5. **Back button on Lemmy form**: From Lemmy credential form → "Back" → should return to instance input

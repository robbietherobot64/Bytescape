# Sprint 11 — Post-Mortem: Generic ActivityPub Account Linking

## What we did (final state)

Implemented credential-based and OAuth-based linking for Mastodon, Pixelfed, and Lemmy with platform auto-detection via nodeinfo. After multiple rounds of bugfixing, all platforms are functional except PieFed (no public API for third-party apps).

## Final working features

### Mastodon/Pixelfed
- OAuth flow: register app → authorize URL redirect → exchange code → import follows + hashtags
- Profile stats (followers/following/posts) stored from verify_credentials
- Root cause of "silent failure" bug: `authorize_url` and `exchange_code` were building URLs without `https://` prefix, causing relative redirects on the frontend
- Hashtags and follows cleaned up on unlink

### Lemmy
- JWT login via email+password → profile fetch from `/api/v3/site` (some instances don't return user info in login response)
- Communities imported as sidebar subscriptions (category="subscriptions") with pagination (limit=50 per page)
- Root cause of "no communities" bug: limit=500 exceeded Lemmy's max; fixed to 50 with pagination
- Root cause of "no username" bug: login response on some instances doesn't include user info; added `/api/v3/site` fallback
- Feed posts via `fetch_lemmy_timeline` with normalized format (title / community / username)
- Communities cleaned up on unlink

### Platform Detection
- nodeinfo 2.0/2.1 probing → software.name matching
- Supported: Mastodon, Pixelfed, Lemmy, Friendica, Akkoma, Pleroma
- PieFed: detected but returns clear "unsupported" error (no dynamic app registration)

### Frontend
- Two-step flow: instance → detect platform → OAuth redirect or credential form
- AccountsScreen + LoginFlow both handle Fediverse linking
- OAuth callback success/error handling at app level with notification toast

### Known Issues
- Media gallery display not working (code in place, needs debugging)
- Mastodon stats require re-linking existing accounts
- `frontend_url` config must match Vite dev server port
- PieFed needs token-based auth (separate feature)

## Key Files Modified
- `bytescape-server/src/oauth/mastodon.rs` — OAuth flow, stats, https normalization
- `bytescape-server/src/oauth/lemmy.rs` — JWT login, profile fetch, communities, post fetching
- `bytescape-server/src/oauth/nodeinfo.rs` — platform detection
- `bytescape-server/src/api/oauth.rs` — fediverse_authorize endpoint, mastodon_callback stats
- `bytescape-server/src/api/accounts.rs` — "fediverse" provider arm, hashtag/Lemmy cleanup on unlink
- `bytescape-server/src/api/feed.rs` — Lemmy timeline + normalization
- `bytescape-server/src/db/subscriptions.rs` — delete_mastodon_hashtags
- `bytescape-frontend/src/screens/AccountsScreen.tsx` — two-step Fediverse form
- `bytescape-frontend/src/screens/LoginFlow.tsx` — Fediverse onboarding flow
- `bytescape-frontend/src/App.tsx` — OAuth success/error redirect handling
- `bytescape-frontend/src/components/PostCard.tsx` — media gallery + lightbox
- `bytescape-frontend/src/styles.css` — media + lightbox styles
- `bytescape-frontend/src/utils/api.ts` — fediverseAuthorize

# Sprint 08 — Content Integration: Server Proxy + OAuth + Real Feed

## What Was Built

### Server (bytescape-server) — ~1500 new lines across 12 files

| File | Purpose |
|------|---------|
| `migrations/002_content_integration.sql` | linked_accounts + subscriptions tables |
| `src/config.rs` | Bluesky OAuth + Mastodon redirect URI config vars |
| `src/oauth/mod.rs` | DPoP proof generation, JWK, keypair utility |
| `src/oauth/bluesky.rs` | Bluesky OAuth client (PKCE + DPoP), AT Protocol XRPC client, public API client |
| `src/oauth/mastodon.rs` | Mastodon OAuth client (app registration, code exchange), API client |
| `src/db/accounts.rs` | LinkedAccountRow CRUD |
| `src/db/subscriptions.rs` | SubscriptionRow CRUD |
| `src/api/oauth.rs` | Bluesky/Mastodon authorize + callback endpoints, client metadata |
| `src/api/accounts.rs` | List/unlink linked accounts |
| `src/api/subscriptions.rs` | CRUD + toggle subscriptions |
| `src/api/feed.rs` | Aggregated feed, Bluesky/Mastodon timelines, hashtag search, discover, content normalization (Bluesky + Mastodon → unified FeedPost) |

### Frontend (bytescape-frontend) — ~600 new lines across 8 files

| File | Purpose |
|------|---------|
| `src/utils/api.ts` | Extended API layer: feedApi, oauthApi, accountApi, subscriptionApi + types |
| `src/components/PostCard.tsx` | Rich media post rendering (images, galleries, YouTube, SoundCloud, Bandcamp, link cards) |
| `src/components/FeedColumn.tsx` | Real data wiring with loading/error/empty states |
| `src/components/CategorySidebar.tsx` | Chip UI from real subscriptions, sidebar header with hamburger |
| `src/components/FeedLayout.tsx` | Data orchestrator — fetch subscriptions + feed, manage OAuth callback, hamburger dropdown |
| `src/components/OAuthCallback.tsx` | OAuth redirect handler with auto-poll |
| `src/screens/LoginFlow.tsx` | Working Bluesky + Mastodon OAuth via server authorize endpoint |
| `src/styles.css` | +200 lines: post cards, embeds, chips, sidebar dropdown, accounts screen |

## Decisions Made

| Decision | Choice |
|----------|--------|
| Content fetching | Server proxy (bytescape-server fetches + normalizes) |
| Bluesky auth | Full OAuth with DPoP + PKCE (not app passwords) |
| Mastodon auth | Standard OAuth with per-instance app registration |
| Feed discovery | Aggregated from linked accounts; fall back to public discover feed |
| Content normalization | Server-side unified FeedPost format |
| Account management | Sidebar hamburger menu (Profile/Settings/Accounts/Logout) |
| Subscription UI | Chip buttons in collapsible sidebar categories |

## What Is NOT Working Yet

- Bluesky OAuth hasn't been tested end-to-end (needs an AT Protocol OAuth client registration)
- Mastodon OAuth hasn't been tested end-to-end
- Chat (Column 3) still uses placeholder data
- No functional search bar in sidebar (mock only)
- No post composer
- No responsive/mobile layout
- Subscription chips don't actually filter the feed yet (UI only)
- Friends list is still placeholder

## What Was Learned

- DPoP-bound OAuth for Bluesky AT Protocol is complex but implementable with existing deps (ed25519-dalek + base64)
- Server builds clean with 0 errors despite 50+ pre-existing warnings
- The existing activitypub/ed25519.rs has good patterns for key generation
- `rand::rng()` not `OsRng` is the patterns used in this codebase

---

## Phase D — Post-Mortem Q&A

1. **What did you think of the result?** We went from an empty 3-column shell to a server-side content proxy with real Bluesky/Mastodon OAuth and a feed that renders rich media. Do the OAuth flows and feed rendering match what you envisioned?

2. **What should we change about the process?** This was a long, autonomous sprint (12 server files + 8 frontend files + CSS). Was there anything unclear or missing from the Q&A that would have helped?

3. **What should the next sprint focus on?** Options include: testing/debugging the OAuth flows end-to-end, implementing the chat system (E2E encrypted via WebSockets), building the post composer, adding functional subscription search, or making the layout mobile-responsive.

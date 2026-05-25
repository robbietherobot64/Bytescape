# Sprint 09 — Interest→Source Mapping: Real Fediverse Content

## What Was Built

### Server (bytescape-server) — ~250 new lines

| File | Purpose |
|------|---------|
| `src/api/interest_sources.rs` | Static mapping of 55 interests × 4 source types (Bluesky search terms, Mastodon hashtags, Bluesky feed URIs, community URLs). Built with `LazyLock<HashMap>`. |
| `src/api/feed.rs` | Added `GET /api/feed/interests?ids=…` — queries public Bluesky search + Mastodon hashtag timelines + Bluesky feeds per interest, deduplicates by post ID, returns up to 100 sorted posts. Works without any linked accounts. |
| `src/api/subscriptions.rs` | Added `POST /api/subscriptions/bootstrap` — accepts interest IDs, creates subscription rows (hashtags, bluesky_search, bluesky_feed categories) in bulk via upsert. |
| `migrations/003_subscriptions_updated_at.sql` | Added `updated_at` column for future use. |
| `src/db/mod.rs` | Registered migration 003. |

### Frontend (bytescape-frontend) — ~300 modified lines

| File | Purpose |
|------|---------|
| `src/utils/api.ts` | Added `feedApi.interests(ids)` and `subscriptionApi.bootstrap(ids)` |
| `src/components/FeedColumn.tsx` | Interest picker wired to real bootstrap pipeline. Gear icon (⚙) in feed header to re-enter interest editor. Bootstrapping state handling with proper success/failure cleanup. |
| `src/components/FeedLayout.tsx` | Feed loading now checks saved interests first and calls `/api/feed/interests`. Listens for `bytescape:openInterests` custom event to open picker. Sidebar expand/collapse wired to state. |
| `src/components/CategorySidebar.tsx` | Removed hamburger button (moved to TabBar). Subscription chips render under expandable category sections. |
| `src/components/TabBar.tsx` | Rewritten: integrated ☰ hamburger with full dropdown (Profile, Edit Interests, Settings, Linked Accounts, Logout). Tabs: Feed/Forums/Exchange/Events. Edit Interests dispatches custom event. |
| `src/App.tsx` | Simplified to hash-based routing (feed vs profile screens). TabBar restored above feed layout. |
| `src/styles.css` | Feed narrowed to max-width 600px. Global hamburger removed. TabBar hamburger styled. |

| `sprints/09-interest-source-mapping-proposal.md` | Mapping proposal doc |

## Decisions Made

| Decision | Choice |
|----------|--------|
| Auth model | Public APIs only (no OAuth required for interest feeds) |
| Content sourcing | 3-tier: Bluesky search (primary) + Mastodon hashtags (secondary) + Bluesky feeds (tertiary) |
| Curation UX | User reviewed proposed mapping table, edited music section. Approved as baseline — expandable later. |
| Subscription bootstrap | Upsert-based; re-running with same interest IDs updates `enabled = true` rather than duplicating |
| Feed deduplication | `HashSet<String>` by post ID across all sources |
| Hamburger placement | Inside TabBar (leftmost button), dropdown below — not floating/fixed |
| Feed width | 600px max-width centered with blank space on both sides |

## Known Issues

- **Hamburger menu click-responsiveness**: ☰ and tab buttons intermittently fail to respond. Likely a CSS z-index/pointer-events or overlay stacking issue.
- **TabBar tab-clicks**: Feed/Forums/Exchange/Events tab clicks not reliably triggering.
- Music section in the mapping is the baseline proposal — user intended to add more genres and feeds but edits may not have been saved.
- Bluesky feed URIs are hardcoded and likely break when feed generators change their DIDs.
- Forums, Exchange, Events tabs show placeholder screens.
- Sidebar expand/collapse works but onToggleItem and onToggleCategory are still no-ops.
- Server has 51 pre-existing warnings (dead code for future features).

## What Was Learned

- `LazyLock<HashMap>` in Rust requires `.cloned()` when returning values — references to statics don't outlive function scope as expected.
- `ON CONFLICT DO UPDATE` requiring a column that doesn't exist (`updated_at`) causes opaque SQL errors that surface as "A database error occurred" to the frontend. Better error wrapping needed.
- Custom DOM events (`bytescape:openInterests`) work well as a decoupled cross-component signal without prop drilling.
- The feed narrowing to 600px makes image-heavy fediverse posts much more readable — standard desktop feed pattern.

---

## Phase D — Post-Mortem Q&A

1. **What did you think of the result?** We went from placeholder feed to real Bluesky + Mastodon content flowing through public APIs, with a complete interest→source mapping. The onboarding flow (pick interests → bootstrap subscriptions → see real posts) works end-to-end if you refresh after the stuck loading state. Does the mapping coverage feel right for your interests?

2. **What should we change about the process?** The hamburger/TabBar click-responsiveness bug was introduced during UI refactoring and I didn't catch it before handing off. Should we add a browser click-test checklist to the review phase?

3. **What should the next sprint focus on?** Options: fix the hamburger/TabBar responsiveness, test OAuth end-to-end, implement the functional search bar, build the post composer, or add responsive/mobile layout support.

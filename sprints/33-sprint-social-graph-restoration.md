# Sprint 33 — Scenario 04: Social Graph Restoration (Revised)

**Scenario:** Exile's Social Graph Restoration
**Goal:** Wire existing RSS infrastructure into the import flow, main feed, and following list. RSS subscriptions should feel like native follows — same feed, same interactions, own filter.

## Status: COMPLETE (with deferrals)

### What Was Built
- ✅ Contact categorization (matched/rss_candidate/unreachable)
- ✅ Social graph 3-bucket response with rss_candidates
- ✅ RSS items in main combined and aggregated feeds
- ✅ RSS source filter chip (permanent platform chips)
- ✅ RSS subscribe prompt in ImportResults
- ✅ FollowingScreen with source filter tabs (hamburger menu)
- ✅ RSS subscriptions included in following list API
- ✅ YouTube/Reddit/Mastodon RSS feed support (Atom + RSS)
- ✅ Auto-convert platform URLs to RSS feed URLs

### What Was Deferred
- ❌ Instagram/Threads/Facebook RSS subscriptions — these platforms don't have public RSS feeds. Requires RSS-Bridge integration (self-hosted scraping proxy) deployed on production server.
- ❌ Import-results compact page (04.3) — deferred to later sprint
- ❌ Import-history page (04.4) — deferred to later sprint

### Known Limitations
- Instagram/Threads/Facebook contacts are marked as `unreachable` (not `rss_candidate`) because these platforms don't offer public RSS feeds
- RSS-Bridge integration is needed for profile-based subscriptions — this requires a production server deployment with session cookies

## Background

Scenario 01 (first import) is done. The vault is done. Sprint 34/35 work was lost (never committed). This sprint covers the data model + API + following list for social graph restoration.

### What Already Exists (No Changes Needed)

| Component | Status | Location |
|-----------|--------|----------|
| RSS subscriptions table | ✅ | `migrations/020_rss_subscriptions.sql` → `subscriptions` table with `category='rss'` |
| RSS DB CRUD | ✅ | `db/subscriptions.rs` (create, find_by_category, delete) |
| RSS feed items table | ✅ | `rss_feed_items` table with `subscription_id`, `pub_date`, `content` |
| RSS feed items CRUD | ✅ | `db/rss.rs` (`RssFeedItemRow::create`, `feed_for_user`) |
| RSS API endpoints | ✅ | `api/rss.rs` — GET/POST/DELETE `/api/rss/subscriptions`, GET `/api/rss/feed` |
| RSS background polling | ✅ | `api/rss_sync.rs` — `poll_all_rss_feeds` runs every 5 min |
| RSS manual subscribe in AccountsScreen | ✅ | `AccountsScreen.tsx` line 46 — has `rssUrl` input field |
| Social graph API | ✅ | `api/import.rs:841` — returns `matches` + `unmatched_with_handles` |
| Import results UI | ✅ | `ImportResults.tsx` — shows matches with Follow All |
| Following API | ✅ | `api/follow.rs` — `GET /api/following` returns follows from `follows` table |
| Combined feed | ✅ | `feed.rs:949` — merges Bluesky + Mastodon + Lemmy + imported + interests |
| Hamburger menu | ✅ | `TabBar.tsx` — `HAMBURGER_TABS` array, dropdown menu |

## WDS Page Specs

- `_bmad-output/C-UX-Scenarios/04-exiles-social-graph-restoration/04.3-import-results-compact/04.3-import-results-compact.md`
- `_bmad-output/C-UX-Scenarios/04-exiles-social-graph-restoration/04.5-following-list/04.5-following-list.md`

## Scope

This sprint covers: contact categorization, RSS in feed, RSS in import results, RSS in following list, and FollowingScreen.

### Backend Cards

**BS-280: Contact categorization during import**
- Migration 035: `ALTER TABLE imported_contacts ADD COLUMN IF NOT EXISTS category TEXT DEFAULT 'unreachable';`
- After import completes and social graph matching runs, categorize each contact:
  - `matched` → has a `social_graph_matches` entry
  - `rss_candidate` → has a derivable RSS URL (YouTube, Reddit, Mastodon)
  - `unreachable` → default
- RSS URL derivation rules:
  - Reddit: `https://www.reddit.com/user/{username}/submitted/.rss`
  - Mastodon: `{instance}/users/{username}.atom`
  - Facebook/Instagram/Threads: mark `unreachable` (no public RSS)
- Files: `migrations/035_contact_category.sql`, `bytescape-server/src/api/import.rs`, `bytescape-server/src/db/imported_contacts.rs`

**BS-281: Social graph 3-bucket response**
- Add `rss_candidates` to `SocialGraphResponse` struct
- Query `imported_contacts WHERE category = 'rss_candidate'` for the session
- Each RSS candidate includes: `contact_name`, `contact_handle`, `source`, `feed_url`
- Keep existing `matches` and `unmatched_with_handles` unchanged
- Response becomes: `{ stats, matches, rss_candidates, unmatched_with_handles }`
- Files: `bytescape-server/src/api/import.rs`

**BS-282: RSS items in main combined feed**
- Add a fourth section to `combined_feed` (after imported posts, before interest content):
  - Query `rss_feed_items` for the user, join with `subscriptions` where `category = 'rss'` and `enabled = true`
  - Normalize each item into a `FeedPost` with `source: "rss"`, `content_type: "link"`, `url` pointing to source
  - Include in the `all_posts` vec, deduped by `seen_ids`
  - Sort by `pub_date` alongside all other posts
- Also add RSS to `aggregated_feed` (same pattern)
- Files: `bytescape-server/src/api/feed.rs`

**BS-286: RSS in following list API**
- Update `GET /api/following` to also return RSS subscriptions from `subscriptions` table where `category = 'rss'`
- Each RSS entry: `source: "rss"`, `feed_url` in `source_platform`, label as name
- Merge with existing follows, sort by `created_at` descending
- Files: `bytescape-server/src/api/follow.rs`

### Frontend Cards

**BS-283: RSS source filter chip**
- In `FeedColumn.tsx`, extend the source filter to always show RSS as a chip option
- Add "📡 RSS" chip alongside the existing import source chips
- Filter posts where `source === 'rss'`
- Also show Bluesky/Mastodon/Lemmy as permanent filter chips
- Files: `bytescape-frontend/src/components/FeedColumn.tsx`

**BS-284: RSS subscribe prompt in ImportResults**
- After the existing "Bytescape friends matched" section, add a new section:
  - "X more people have public feeds you can follow"
  - List of RSS candidates with name, platform, feed URL
  - "Subscribe to all" button (calls `rssApi.create` for each)
  - "Review individually" link (shows individual subscribe buttons)
- Uses existing `rssApi.create()` from `api.ts`
- Files: `bytescape-frontend/src/components/ImportResults.tsx`

**BS-285: FollowingScreen + hamburger menu**
- New component `FollowingScreen.tsx`:
  - Source filter tabs: All | Bluesky | Mastodon | Lemmy | RSS
  - Each card: avatar, name, handle, source badge, unfollow/unsubscribe button
  - RSS cards: show platform name, "Last updated: X ago", unsubscribe button
  - Fetches from existing `GET /api/following` (after BS-286 adds RSS) and `GET /api/rss/subscriptions`
- Add `'Following'` to `TabName` type in `TabBar.tsx`
- Add to `HAMBURGER_TABS` array with icon `👥`
- Wire into `App.tsx` as a lazy-loaded tab
- Files: `bytescape-frontend/src/screens/FollowingScreen.tsx`, `bytescape-frontend/src/components/TabBar.tsx`, `bytescape-frontend/src/App.tsx`, `bytescape-frontend/src/styles.css`

## Files to Modify

| File | Change |
|------|--------|
| `bytescape-server/migrations/035_contact_category.sql` | NEW — add category column to imported_contacts |
| `bytescape-server/src/db/imported_contacts.rs` | Add `category` field to struct, add categorization helper |
| `bytescape-server/src/api/import.rs` | Add rss_candidates to SocialGraphResponse, categorize contacts after import |
| `bytescape-server/src/api/feed.rs` | Add RSS items to combined_feed and aggregated_feed |
| `bytescape-server/src/api/follow.rs` | Include RSS subscriptions in following list |
| `bytescape-frontend/src/components/ImportResults.tsx` | Add RSS candidates section with subscribe buttons |
| `bytescape-frontend/src/components/FeedColumn.tsx` | Add RSS source filter chip |
| `bytescape-frontend/src/screens/FollowingScreen.tsx` | NEW — following list with source tabs |
| `bytescape-frontend/src/components/TabBar.tsx` | Add 'Following' to TabName and HAMBURGER_TABS |
| `bytescape-frontend/src/App.tsx` | Add FollowingScreen route |
| `bytescape-frontend/src/styles.css` | FollowingScreen styles |
| `bytescape-frontend/src/utils/api.ts` | Add FollowingScreen API types if needed |

## Verification

```bash
cd bytescape-server && cargo build && cargo clippy && cargo test
cd bytescape-frontend && npm run build
```

Manual checks:
1. Import an archive → ImportResults shows RSS candidates section with subscribe buttons
2. Subscribe to RSS → items appear in main feed interleaved with other posts
3. Filter by "📡 RSS" → only RSS items show
4. Hamburger menu → "Following" opens new tab with source-filtered list
5. Unsubscribe from RSS in FollowingScreen → items disappear from feed

## Boundaries

- Do NOT build import-results compact page (04.3) or import-history page (04.4) yet
- Do NOT implement automatic RSS polling for new subscriptions (existing `rss_sync` handles this)
- Do NOT build cross-posting (Scenario 05)
- Do NOT change the profile widget layout

## Post-sprint handoff

After this sprint, update `ROADMAP.md` and `_bmad-output/_progress/00-design-log.md` to mark Scenario 04 partially complete (following list + RSS integration done; import-results compact + import-history still pending). Note that Instagram/Threads/Facebook RSS requires RSS-Bridge integration on production server.

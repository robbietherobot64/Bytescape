# Sprint 8: Feed Architecture Rework

## Goal
Transform the feed from a slow (30-60s) sequential query system into a fast (<1s) pre-computed feed with discovery/ranking, background prefetch, and proper handle resolution.

## Tasks

### T1: Pre-computed Feed Tables + Background Worker
- Create `feed_cache` table: (user_id, post_uri, source, interest_id, score, created_at)
- Background worker runs every 60s: fetches from AppView (hashtags), Mastodon (hashtags), Bluesky (feeds) and populates feed_cache
- `combined_feed` reads from feed_cache instead of running 27 queries per request
- Expected: 30s → <800ms

### T2: Discovery/Ranking Algorithm
- Default feed: "Popular" — posts ranked by engagement (likes + reposts + replies)
- Filter option: "Chronological" — reverse chronological (current behavior)
- Filter option: "New" — posts from last hour only
- Score = likes_count * 3 + reposts_count * 2 + replies_count * 1
- Posts with score > threshold (configurable, default 10) shown in "Popular" feed
- Posts with 0 engagement shown in "Chronological" feed only

### T3: Background Handle Resolution
- Background job resolves NULL author_handle posts in batches of 100
- Uses local appview_did_handle table first, falls back to PLC directory
- Rate-limited (1 request/sec) to avoid hitting API limits
- Expected: 14.2M NULL handles → resolved over time

### T4: Timestamp Fix
- Posts show "now" instead of actual post time
- Check frontend formatting: created_at field parsing
- Check backend: is created_at being set correctly in appview_search?

### T5: Mobile Dropdown Context
- Feed screen: sources panel (current behavior)
- Chat screen: friends list
- Profile screen: settings
- Accounts screen: advanced settings
- Each screen renders its own dropdown content

## Acceptance Criteria
- AC-1: Feed loads in <2s on first load
- AC-2: Feed loads in <500ms on subsequent loads (cached)
- AC-3: "Popular" feed shows different posts on each refresh
- AC-4: "Chronological" feed shows newest posts first
- AC-5: Posts show correct timestamps (not "now")
- AC-6: 80%+ of posts have real handles (not @unknown) within 24h
- AC-7: Mobile dropdown shows context-specific content per screen

## Out of Scope
- External API calls in the request path (stays in background worker)
- Full-text search (Sprint 9)
- User-to-user messaging (Sprint 9)
- Profile widget redesign (Sprint 9)

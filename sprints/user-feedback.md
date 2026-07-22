# Sprint 5 User Feedback

**Sprint:** 5 — Dual-Protocol Integration + Conversation Coherence  
**Date:** July 2026  

## Summary for Rob

Sprint 5 is complete. The dual-protocol foundation is DONE. ATProto and ActivityPub are fully bidirectional — posts federate both ways, replies maintain conversation coherence, and everything goes through the firehose + derived index.

### What this means
A user on Bytescape can:
- Post via PDS `createRecord` → reaches ATProto firehose subscribers + AP followers
- Receive AP replies → stored as PDS records with reply metadata → visible in ATProto threads
- Use OAuth (PAR + DPoP) to authenticate clients
- Read records from the derived index (firehose-consumer-maintained)

### Test results
All 8 acceptance criteria pass. Conversation coherence verified end-to-end: ATProto post → AP delivery → AP reply → PDS record with reply metadata → firehose event. 17/17 existing tests pass.

### What's next: Sprint 6+ (FEATURES!)
The protocol foundation is complete. The next sprints build user-facing features:
- **BS-7**: Import refinement + find-friends sharpening — THE killer feature ("import your history, find your friends")
- **BS-8**: Broad AP OAuth linking (GoToSocial, Akkoma, PeerTube, Misskey)
- **BS-9**: Widget-grid profile PDS migration (profiles become portable ATProto data)
- **BS-10**: Custom lexicons (com.bytescape.* — forums, events, marketplace, video)

**This is where user testing starts.** Sprint 6+ is where we build the features that make Bytescape usable by real people. The import + find-friends feature already exists from v1.0 — Sprint 6+ refines it for v2.0.

### Kanban state
- BS-1 through BS-5: Done
- BS-6 (Sprint 5: Integration): Review — awaiting your sign-off
- BS-7 (Sprint 6+: Import + find-friends): Next

### What I need from you
1. **Approve BS-6** — integration sprint ready for review
2. **Approve Sprint 6+ dispatch** — import refinement + find-friends is next, and this is where user testing begins!
## Sprint 7: Native AT Protocol AppView + Feed Redesign

- [W] Bluesky relay firehose consumer (6M+ posts indexed)
- [W] Local AppView search endpoints (searchPosts, getAuthorFeed, getFeed)
- [W] Hashtag-based feed matching (no more "hot dogs" matching "dogs")
- [W] Reply posts filtered from topic feeds
- [W] NSFW label filtering
- [W] Image embeds with CDN URLs
- [W] HLS video player (hls.js)
- [W] Quote post embeds
- [W] Link previews with thumbnails
- [W] Image carousel (single cover, arrows, swipe)
- [W] Clickable links in post content
- [W] Left panel with 5 categories (Following, Feeds, Hashtags, Communities, RSS)
- [W] Per-category search bars
- [W] Multi-select filtering
- [W] Delete confirmation popup
- [W] Mobile slide-out drawer
- [W] Mobile bottom nav bar
- [W] Bluesky OAuth (full flow, handle resolution, follows import)
- [W] Git/CI/CD setup (GitLab, deploy script, pipeline)
- [B] Feed load time (15-20s, needs background worker optimization)
- [B] Mobile dropdown context-specific content (Sprint 8)
- [B] Profile follower/following counts not showing Bluesky data
- [B] Bluesky timeline fetch (may still fail with scope errors for some endpoints)
- [B] Chat sync (401 "unknown auth scheme" — needs DPoP fix for chat endpoints)

Notes: Bluesky OAuth required 4 layers of fixes (PDS endpoint, DPoP nonce, PAR scopes, client metadata scopes). Feed performance is the top priority for Sprint 8 — Oracle analysis recommends pre-computed feed tables + background worker.

## Sprint 7: AppView + Feed Redesign
- [W] Bluesky OAuth (handle + 203 follows imported)
- [W] AppView firehose consumer (14M+ posts indexed)
- [W] Local search endpoints
- [W] NSFW filtering
- [W] Image/video/quote embeds
- [W] Handle resolution (DIDs → handles)
- [W] Left panel: 5 categories, search, multi-select, delete
- [W] Mobile: bottom nav, hamburger dropdown, slide-out drawer
- [W] Git/CI/CD pipeline
- [W] Profile following count (203)
- [B] Feed load speed (30-60s — needs architectural improvement)
- [B] Feed shows same posts on refresh (needs discovery/ranking)
- [B] Timestamps show "now" instead of actual time
- [B] Mobile dropdown context-specific content
- [B] External API calls disabled (Mastodon hashtags, Bluesky feeds)
- Notes: Feed architecture needs rework — pre-computed tables, background prefetch, ranking algorithm

---

# Sprint 8 User Feedback

**Sprint:** 8 — Feed Redesign  
**Date:** 2026-07-21  

## Summary
The feed is now working well enough that Rob said "these look perfect now!" after the Popular/New redesign. Major accomplishments: feed architecture rewrite (6-file module vs single 4272-line file), two-phase loading with seed+full, word-boundary hashtag matching, global search with mode filters and # detection, comprehensive NSFW filter (40+ tags with final-stage sweep), multi-author filter with engagement sort.

## Feature Tally

- [W] Popular feed (Bluesky hot-classic + Mastodon trending, interest-filtered, engagement-scored)
- [W] New feed (followed accounts + hashtag-matched AppView + Mastodon public timelines)
- [W] No raw firehose in either feed
- [W] Author filter (50 posts per user via DB + Bluesky API fallback)
- [W] Multi-author filter (select multiple Following users, merged)
- [W] Global Search/add bar (People, Hashtags, Feeds, Communities with mode filters)
- [W] Per-category filter bars (local substring match on existing items)
- [W] Smart # detection (auto-switches to hashtag mode)
- [W] Click-out dismiss + Escape key for search results
- [W] Toast notifications for add source success/failure
- [W] Interest sync (global search add → also saves to interests → feed picks up)
- [W] Word-boundary hashtag matching (#ska ≠ #skandal)
- [W] NSFW filter (40+ tags, final-stage sweep on all feed paths)
- [W] Cursor-based pagination (base64 (created_at, uri) tuples)
- [W] Profile following count (203)
- [ ] YouTube embeds (link card only, no inline player)
- [ ] Mobile context panel (deferred)
- [ ] Follow/unfollow/mute/report from PostCard menu (deferred)
- [W] Word-boundary in sources_feed (sidebar hashtag click, same fix as combined feed)
- [W] Interest picker preserves manually-added hashtags (source: bootstrap_hashtag vs hashtag)
- [W] Duplicate subscription prevention (hasBootstrapSubs now checks both source types)
- [W] Mobile gear icon visible (hide source/sort selects ≤550px)
- [W] Interest chip visual deselection (key forces React DOM update on both desktop + LoginFlow)
- [W] Cancel button closes interest picker (onCloseInterests callback)
- [W] Feed polish foundations (cursor pagination, two-phase loading, sort modes, author filter)
- [ ] YouTube embeds (link card only, no inline player)
- [ ] Mobile context panel (deferred)
- [ ] Follow/unfollow/mute/report from PostCard menu (deferred)
- [ ] Handle resolver backfill (background worker still running)
- [ ] Feed polish pass — embeds, dedup edge cases, performance (deferred)

- [W] Bluesky cross-post fixed (repo:app.bsky.feed.post?action=create scope added)
- [W] Following list cleanup on account unlink/relink
- [W] Interest picker preserves manually-added hashtags
- [ ] Mobile feed: Popular/New filter missing (carried to Sprint 9)

## Kanban
- BS-8: Done

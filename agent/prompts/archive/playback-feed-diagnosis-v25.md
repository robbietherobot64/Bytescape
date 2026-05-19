# Playback + Video Feed Stability Diagnosis — v25

Date: 2026-05-16
Owner: PM / Systems
Scope: Feed playback smoothness + video-only feed population stability

---

## Executive Summary

The memory-cap stabilization succeeded, but two quality regressions remain and share a common root: lifecycle and pagination logic currently optimize for memory bounds at the expense of continuity.

Primary causes:

1. Video decode pipelines are being destructively reset too often during normal scrolling/filter transitions.
2. Video-only filtering is applied after the mixed feed is hard-capped, so the video lens only sees a tiny, unstable subset.
3. Unified feed pagination contract is partially implemented (cursor only), while vault paging input exists but is not wired from the frontend.

This produces the observed symptoms:

- stuttery/janky video playback while audio remains mostly continuous;
- video lens showing only a couple videos, then replacing/disappearing entries during refresh/load-more.

---

## Concrete Evidence (Code Forensics)

### A. Video playback resets are too aggressive (high confidence)

1. Global DOM teardown on media-filter change in feed:
- [bytescape/src/screens/FeedScreen.tsx](bytescape/src/screens/FeedScreen.tsx#L90)
- [bytescape/src/screens/FeedScreen.tsx](bytescape/src/screens/FeedScreen.tsx#L91)

This force-pauses every video element and clears src globally (`pause + removeAttribute('src') + load()`), even when only lens state changes.

2. Visibility-driven destructive teardown inside VideoPlayer:
- [bytescape/src/components/VideoPlayer.tsx](bytescape/src/components/VideoPlayer.tsx#L265)
- [bytescape/src/components/VideoPlayer.tsx](bytescape/src/components/VideoPlayer.tsx#L268)
- [bytescape/src/components/VideoPlayer.tsx](bytescape/src/components/VideoPlayer.tsx#L269)

When visibility/document activity changes, the player tears down and clears resolvedUrl. Combined with intersection jitter during scroll, this repeatedly restarts decode pipelines.

3. Preload policy is eager for autoplay entries:
- [bytescape/src/components/VideoPlayer.tsx](bytescape/src/components/VideoPlayer.tsx#L339)

`preload='auto'` on feed autoplay increases decode/buffer contention when multiple videos are near viewport.

---

### B. Video lens population is inherently unstable in current feed model (high confidence)

1. Feed is hard-capped before media filtering:
- [bytescape/src/hooks/useUnifiedFeed.ts](bytescape/src/hooks/useUnifiedFeed.ts#L344)
- [bytescape/src/hooks/useUnifiedFeed.ts](bytescape/src/hooks/useUnifiedFeed.ts#L61)

2. Video filter is applied later in FeedScreen:
- [bytescape/src/screens/FeedScreen.tsx](bytescape/src/screens/FeedScreen.tsx#L275)
- [bytescape/src/screens/FeedScreen.tsx](bytescape/src/screens/FeedScreen.tsx#L284)

Result: video lens only includes videos present in the top mixed 150 entries, not a true video timeline. As new non-video items enter, video entries can churn out of the capped window.

3. Load-more cap logic keeps tail entries (drops head/newest) once over cap:
- [bytescape/src/hooks/useUnifiedFeed.ts](bytescape/src/hooks/useUnifiedFeed.ts#L373)
- [bytescape/src/hooks/useUnifiedFeed.ts](bytescape/src/hooks/useUnifiedFeed.ts#L376)

This can invert expectations and contributes to perceived replacement/disappearance behavior.

---

### C. Unified pagination contract is incomplete across sources (high confidence)

1. Frontend always passes vaultOffset as zero:
- [bytescape/src/hooks/useUnifiedFeed.ts](bytescape/src/hooks/useUnifiedFeed.ts#L221)

2. Backend supports vault offset, but requires caller progression:
- [bytescape/src-tauri/src/commands/feed_aggregation.rs](bytescape/src-tauri/src/commands/feed_aggregation.rs#L386)
- [bytescape/src-tauri/src/commands/feed_aggregation.rs](bytescape/src-tauri/src/commands/feed_aggregation.rs#L416)
- [bytescape/src-tauri/src/commands/feed_aggregation.rs](bytescape/src-tauri/src/commands/feed_aggregation.rs#L423)
- [bytescape/src-tauri/src/commands/feed_aggregation.rs](bytescape/src-tauri/src/commands/feed_aggregation.rs#L427)

So timeline cursor advances, but vault slice does not. This repeatedly remixes the same vault segment on subsequent calls.

3. Feed aggregation file itself documents pagination inconsistency as existing tech debt:
- [bytescape/src-tauri/src/commands/feed_aggregation.rs](bytescape/src-tauri/src/commands/feed_aggregation.rs#L28)

---

### D. Secondary instability contributors (medium confidence)

1. fetchPage callback dependency list omits effectiveSourceFilter:
- [bytescape/src/hooks/useUnifiedFeed.ts](bytescape/src/hooks/useUnifiedFeed.ts#L319)

This can produce stale closures and inconsistent request parameters in some filter transitions.

2. The so-called virtualized list currently renders the full bounded list (no true windowing):
- [bytescape/src/components/feed/VirtualizedFeedList.tsx](bytescape/src/components/feed/VirtualizedFeedList.tsx#L74)

This is acceptable with low counts, but raises rerender cost sensitivity when media cards churn.

---

## Root Cause Ranking

1. Pre-filter hard cap on mixed feed + post-cap video filter (primary for "only two videos")
2. Destructive video teardown policies on normal view transitions (primary for playback jank)
3. Cursor-only pagination with non-advancing vault offset from frontend (primary for feed churn)
4. Load-more cap direction bug (high)
5. Stale closure / full-list rerender sensitivities (secondary)

---

## v25 Stabilization Strategy

1. Introduce media-aware feed retrieval path for video lens (query-time filtering, stable pagination).
2. Split feed cache by query signature (tab + source + media lens + filter chips) rather than one mixed cache per tab.
3. Replace destructive visibility teardown with tiered lifecycle:
- offscreen: pause only;
- inactive tab/unmount: full teardown.
4. Fix unified pagination contract:
- carry both timeline cursor and vault offset in frontend state;
- return/consume both deterministically.
5. Correct load-more cap behavior to preserve newest-first semantics.

---

## Done Criteria for v25

- Video lens can continuously populate older videos without replacing visible items unexpectedly.
- Playback remains smooth during scroll and lens switches; no repeated decode restarts for in-view videos.
- Pagination over mixed sources is deterministic across repeated load-more calls.
- 15-minute feed soak (video lens + scroll + load-more) shows stable ordering and no jarring card replacement.

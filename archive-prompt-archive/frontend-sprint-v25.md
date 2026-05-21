# Frontend Sprint v25 — Smooth Playback + Stable Video Lens (Lens)

Sprint: v25 (post-memory stabilization)
Track: B (frontend React/TypeScript)
Date: 2026-05-16
Active analysis: [playback-feed-diagnosis-v25.md](playback-feed-diagnosis-v25.md)

---

## Sprint Goal

Eliminate playback stutter and video-lens feed churn by fixing media lifecycle behavior and by making feed retrieval/cache keyed to the active lens query rather than one mixed cache.

No new product features in this sprint.

---

## P0 — Remove Destructive Global Video Teardown on Lens Toggle

### Problem

Feed lens changes currently run a global DOM sweep that clears every video src, forcing hard decoder resets.

### Required changes

1. Remove global querySelectorAll('video') teardown from mediaFilter change effect.
2. Keep cache cleanup bounded and scoped, but avoid destructive DOM operations for normal lens switches.
3. Preserve hard teardown for true unmount/tab-inactive lifecycle only.

### Files to modify

- [bytescape/src/screens/FeedScreen.tsx](bytescape/src/screens/FeedScreen.tsx)

---

## P1 — Tiered Video Lifecycle (pause offscreen, teardown inactive)

### Problem

VideoPlayer currently tears down too aggressively on visibility/document transitions, creating playback jank during normal scroll.

### Required changes

1. Offscreen behavior:
- pause only;
- keep resolvedUrl and src while still in active tab/session.

2. Inactive tab or component unmount:
- full teardown (pause + clear src + load).

3. Autoplay buffering policy:
- switch feed autoplay preload toward metadata/controlled buffering;
- prevent near-viewport videos from overfetching.

4. Keep one-active-video policy intact.

### Files to modify

- [bytescape/src/components/VideoPlayer.tsx](bytescape/src/components/VideoPlayer.tsx)

---

## P2 — Query-Keyed Feed Cache + Media-Filter-Aware Fetching

### Problem

The cache is per-tab, while media filtering is client-side after cap, so video mode sees an unstable subset.

### Required changes

1. Introduce query-keyed cache identity for feed state:
- tab + source filter + selected feed chips + selected hashtag chips + mediaFilter

2. For all-tab video lens, request backend media-filtered timeline (v25 backend contract) instead of filtering only client-side.

3. Store and advance cursor per query key so switching lenses does not remix a shared cursor stream.

### Files to modify

- [bytescape/src/hooks/useUnifiedFeed.ts](bytescape/src/hooks/useUnifiedFeed.ts)
- [bytescape/src/screens/FeedScreen.tsx](bytescape/src/screens/FeedScreen.tsx)
- [bytescape/src/store/index.ts](bytescape/src/store/index.ts) only if cache model requires extension

---

## P3 — Correct Cap and Ordering Semantics in Load More

### Problem

Current load-more cap path can drop newest entries when over cap and contributes to perceived replacement behavior.

### Required changes

1. Keep newest-first semantics consistently in fetch and load-more paths.
2. Apply cap in one consistent direction (do not invert head/tail retention between paths).
3. Ensure lens-filtered view does not silently discard target media due to mixed-feed cap policy.

### Files to modify

- [bytescape/src/hooks/useUnifiedFeed.ts](bytescape/src/hooks/useUnifiedFeed.ts)

---

## P4 — Correctness Tests + Manual Playback Trace

At minimum add/update tests for:

1. Lens switch no longer triggers global destructive video src teardown.
2. Query-keyed cache keeps cursor/state isolated per lens.
3. Load-more cap preserves newest-first ordering.

Manual verification note required:

- 15-minute video-lens scroll/playback trace with before/after behavior summary.

---

## Constraints

Do:
- Keep changes in Track B scope.
- Coordinate on shared contract changes with backend via PM.
- Prioritize continuity over aggressive resource reclamation in active view.

Do not:
- Do not modify Rust files in src-tauri/src/.
- Do not add unrelated UI redesign work.

---

## Verification

Run before handoff:

- cd bytescape && npx tsc --noEmit
- cd bytescape && pnpm test -- --run
- cd bytescape/src-tauri && cargo check

Behavior checks:

1. Video playback remains smooth while scrolling within video lens.
2. Switching between all and video lenses does not hard-reset in-view playback unnecessarily.
3. Video lens can load older videos without disappearing/replacing visible cards unexpectedly.

---

## Deliverables

1. Frontend commit(s) implementing P0-P4.
2. Short playback trace note plus cursor/lens behavior summary.
3. Update [progress.md](progress.md) with evidence and residual risks.

# Systems v25 Contract — Feed Query + Playback Lifecycle

Date: 2026-05-16
Owner: Systems
Scope: S0, S1, S3 for sprint v25

---

## Purpose

Define one cross-track runtime contract for:

1. Unified feed query identity and cursor progression.
2. Playback lifecycle behavior by visibility/activity state.
3. PM sign-off criteria that require playback continuity evidence, not only memory stability.

This document is normative for Track A and Track B changes in v25.

---

## S0 — Unified Feed Query Contract

### Query Identity (cache key inputs)

A unified feed request identity is the tuple:

- `tab`: `all | following | subscribed | groups | rss`
- `source_filter`: normalized source or `null`
- `media_filter`: `all | images | video | short | long | articles`
- `selected_feed_uris`: normalized ordered list
- `selected_hashtag_filters`: normalized ordered list
- `follows_disabled`: boolean
- `limit`: numeric page size

Frontend and backend must treat this as a distinct query stream. Cursor/cached pages from one identity must never be reused for another identity.

### Cursor Semantics

Cursor is opaque to frontend consumers.

Preferred v25 cursor payload (encoded string) contains:

- `v`: cursor schema version
- `timeline_cursor`: optional upstream timeline cursor
- `vault_offset`: numeric local-vault offset
- `query_fingerprint`: hash of query identity fields

Backend must reject or reset mismatched `query_fingerprint` safely (no mixed-stream continuation).

### Deterministic Ordering

Final response ordering must be stable and deterministic:

1. Primary: `timestamp DESC`
2. Secondary tie-breaker: stable key derived from `id`, else `original_url`, else deterministic fallback

Identical query + cursor inputs must yield the same prefix ordering unless underlying data has changed.

### Media Filter Behavior

For v25, video lens stability requires server-aware filtering in the retrieval pipeline.

- `media_filter != all` must influence retrieval and paging stream identity.
- Client-side post-cap filtering may still exist for presentation, but must not be the sole source for video-lens fetch progression.

### v24 Compatibility Rules

During migration:

1. If an incoming cursor is not decodable as v25 opaque cursor, treat it as legacy timeline cursor.
2. Legacy path defaults `vault_offset` to caller value or `0`.
3. On legacy path, backend should emit a v25 opaque next cursor when possible.

---

## S1 — Playback Lifecycle Contract

### State Matrix

| State | Pause | Keep `src` | Clear `src` + `load()` teardown | Cache cleanup |
|---|---|---|---|---|
| Active tab + visible in viewport | Allowed only by user action | Yes | No | No |
| Active tab + offscreen | Yes (automatic) | Yes | No | No |
| Inactive tab (still mounted) | Yes (automatic) | No | Yes | Optional bounded cleanup |
| Component unmount | Yes | No | Yes | Optional bounded cleanup |

### Operational Rules

1. Offscreen transitions in active tab must be continuity-oriented (pause-only by default).
2. Destructive teardown is reserved for inactive-tab and unmount boundaries.
3. Lens toggles (`all -> video` and back) must not trigger global `querySelectorAll('video')` destructive sweeps.
4. One-active-video policy remains valid, but enforcing it must not hard-reset unrelated in-view elements.

---

## S3 — Regression Governance

Every media-affecting sprint report must include:

1. Memory stability evidence (existing v24 baseline).
2. Playback continuity evidence (v25 churn gate).
3. Feed ordering/cursor progression evidence for at least five load-more steps.

PM must not mark media sprint complete without both evidence tracks.

---

## PM Acceptance Checklist (v25)

1. Query-key isolation verified across at least two lens states.
2. Cursor progression verified across at least five load-more cycles.
3. Video lens does not replace already-visible cards unexpectedly during steady interaction.
4. No recurring hard playback resets for in-view active video during scroll.
5. Memory regressions remain within v24 accepted envelope.

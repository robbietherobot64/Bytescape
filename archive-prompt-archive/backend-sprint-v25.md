
# Backend Sprint v25 — Playback/Feed Determinism (Engine)

Sprint: v25 (post-memory stabilization)
Track: A (backend Rust)
Date: 2026-05-16
Active analysis: [playback-feed-diagnosis-v25.md](playback-feed-diagnosis-v25.md)

---

## Sprint Goal

Fix backend feed contract gaps that cause video-lens population churn by making unified pagination deterministic across timeline + vault, and by adding server-side media filtering support for stable video retrieval.

This sprint is stability work, not feature expansion.

---

## P0 — Unified Cursor Contract (timeline + vault)

### Problem

The current command accepts both timeline cursor and vault_offset, but the frontend only advances timeline cursor, so repeated requests remap the same vault slice.

### Required backend changes

1. Replace split pagination inputs with an opaque unified cursor payload:
- decode incoming cursor into { timeline_cursor, vault_offset }
- encode next cursor from returned state
- keep old fields backward-compatible short-term, but prefer opaque cursor path

2. Track vault pagination progression:
- capture vault page has_more from DB call
- increment vault offset when vault contributes items

3. Compute has_more from both sources (not timeline only).

### Files to modify

- [bytescape/src-tauri/src/commands/feed_aggregation.rs](bytescape/src-tauri/src/commands/feed_aggregation.rs)
- [bytescape/src-tauri/src/models/mod.rs](bytescape/src-tauri/src/models/mod.rs) only if response typing needs extension
- [bytescape/src-tauri/src/lib.rs](bytescape/src-tauri/src/lib.rs) if command signature changes

---

## P1 — Media-Aware Unified Feed Query

### Problem

Video lens in frontend currently filters after mixed-feed cap, so it cannot fetch a stable video timeline.

### Required backend changes

1. Add optional media filter parameter to unified timeline command:
- accepted values: all, images, video, short, long, articles (or minimally video for this sprint)

2. Apply media filter in backend after normalization + dedupe, before final page response is formed.

3. Ensure filtering logic uses both media_kinds and resilient fallbacks for legacy vault items where MIME is absent.

### Files to modify

- [bytescape/src-tauri/src/commands/feed_aggregation.rs](bytescape/src-tauri/src/commands/feed_aggregation.rs)

---

## P2 — Deterministic Windowing in Unified Response

### Problem

Unified feed currently merges large source batches and returns unstable sets between calls.

### Required backend changes

1. Apply deterministic windowing at command boundary:
- enforce request limit as final response size cap after sort/dedupe/filter
- keep newest-first ordering stable

2. Use a deterministic tie-breaker when timestamps are equal:
- add secondary key (id/original_url) so ordering does not jitter between calls

3. Remove duplicated vault-dedup branch logic by extracting a shared helper to reduce divergence risk.

### Files to modify

- [bytescape/src-tauri/src/commands/feed_aggregation.rs](bytescape/src-tauri/src/commands/feed_aggregation.rs)

---

## P3 — Diagnostics for Feed Cursor Churn

### Problem

We lack visibility into cursor progression and source contribution behavior during jitter reports.

### Required backend changes

Add lightweight diagnostics command for unified feed state sampling, returning:

- decoded unified cursor fields (timeline cursor present, vault offset)
- source contribution counts per request (timeline/custom/vault)
- dedupe drop counts
- post-filter retained count

No heavy logging in hot path; diagnostics should be explicit on request.

### Files to modify

- [bytescape/src-tauri/src/commands/feed_aggregation.rs](bytescape/src-tauri/src/commands/feed_aggregation.rs)
- [bytescape/src-tauri/src/lib.rs](bytescape/src-tauri/src/lib.rs)

---

## Constraints

Do:
- Keep changes within Track A scope.
- Preserve backward compatibility for existing callers while frontend migrates.
- Prefer opaque cursor encoding over adding multiple public cursor fields.

Do not:
- Do not modify frontend files under src/.
- Do not introduce unrelated connector/federation changes.

---

## Verification

Run before handoff:

- cd bytescape/src-tauri && cargo check
- cd bytescape && npx tsc --noEmit
- cd bytescape && pnpm test -- --run

Behavior checks:

1. Sequential load-more calls must advance both timeline and vault progression.
2. Video-filtered unified requests must return consistent oldest/newest ordering across repeated calls.
3. Equal-timestamp items must not reorder between identical queries.

---

## Deliverables

1. Backend commit(s) implementing P0-P3.
2. Short trace showing cursor progression across at least 5 pages.
3. Update [progress.md](progress.md) with command outputs and residual risks.

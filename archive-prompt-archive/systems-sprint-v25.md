# Systems Sprint v25 — Feed/Playback Stability Contract

Sprint: v25 (post-memory stabilization)
Track: Systems
Date: 2026-05-16
Active analysis: [playback-feed-diagnosis-v25.md](playback-feed-diagnosis-v25.md)
Runtime contract: [systems-v25-feed-playback-contract.md](systems-v25-feed-playback-contract.md)
Soak runbook: [playback-feed-soak-runbook-v25.md](playback-feed-soak-runbook-v25.md)

---

## Sprint Goal

Establish a cross-track runtime contract that guarantees smooth video playback and deterministic video-lens population, then gate completion with a repeatable soak scenario.

---

## S0 — Cross-Track Feed Query Contract

### Problem

Frontend and backend currently disagree on effective pagination state for unified feed (cursor-only progression on client, cursor+offset internals on server).

### Required systems work

1. Define and publish v25 unified feed contract:
- opaque cursor semantics
- query identity fields
- media filter behavior
- deterministic ordering requirements

2. Ensure both tracks use the same query-key model and cursor progression expectations.

3. Record compatibility rules for migration from v24 callers.

### Files likely involved

- [playback-feed-diagnosis-v25.md](playback-feed-diagnosis-v25.md)
- [systems-v25-feed-playback-contract.md](systems-v25-feed-playback-contract.md)
- [progress.md](progress.md)

---

## S1 — Playback Lifecycle Contract (Continuity vs Reclamation)

### Problem

Memory-oriented teardown rules now conflict with playback continuity in active view.

### Required systems work

1. Define explicit lifecycle matrix:
- active + visible
- active + offscreen
- inactive tab
- unmount

2. Mark allowed operations per state:
- pause
- keep src
- clear src/load teardown
- cache cleanup

3. Require both frontend implementation and PM validation to reference this matrix.

### Files likely involved

- [systems-v25-feed-playback-contract.md](systems-v25-feed-playback-contract.md)
- [progress.md](progress.md)

---

## S2 — Video Lens Soak + Churn Gate

### Problem

We need a deterministic gate for the exact regressions reported by the user.

### Required systems work

1. Define a repeatable 15-minute scenario:
- switch all -> video lens
- play/pause multiple videos while scrolling
- execute at least 5 load-more cycles

2. Capture metrics snapshots at fixed intervals:
- visible video count
- active playback element count
- feed list length and first/last item identifiers
- backend cursor diagnostics sample

3. Pass criteria:
- no jarring replacement of already-visible cards during steady interaction
- stable ordering progression between load-more calls
- no recurring hard playback resets for in-view active video

### Files likely involved

- [playback-feed-soak-runbook-v25.md](playback-feed-soak-runbook-v25.md)
- [bytescape/debug_feed_playback_v25.js](../../../bytescape/debug_feed_playback_v25.js)
- [progress.md](progress.md)

---

## S3 — Regression Governance

### Required systems work

1. Add PM review checklist item for lens-specific feed behavior, not only memory footprint.
2. Require each media-affecting sprint to report both:
- memory stability evidence
- playback continuity evidence

3. Keep v24 memory soak assets as baseline but add v25 playback/feed gate as required complement.

---

## Constraints

Do:
- Focus on contract clarity and verification rigor.
- Coordinate backend/frontend changes without adding feature scope.

Do not:
- Do not implement unrelated UX or connector work.
- Do not accept anecdotal validation without defined scenario evidence.

---

## Verification

Run before handoff:

- cd bytescape && npx tsc --noEmit
- cd bytescape && pnpm test -- --run
- cd bytescape/src-tauri && cargo check

Required systems output:

1. v25 contract note (cursor/query/lifecycle expectations).
2. completed 15-minute churn/playback soak report using the v25 runbook.
3. explicit pass/fail verdict with residual risks.

---

## Deliverables

1. Systems commit(s) implementing S0-S3 artifacts.
2. Updated [progress.md](progress.md) with verification evidence.
3. PM-ready acceptance checklist for user-facing playback/feed sign-off.

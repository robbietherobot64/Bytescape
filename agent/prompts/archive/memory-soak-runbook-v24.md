# Memory Soak Runbook v24 — Deterministic Gate

Date: 2026-05-16
Owner: Systems
Depends on: `get_media_runtime_diagnostics` backend command

---

## Goal

Produce repeatable, evidence-backed pass/fail for memory leak regression checks.

---

## Prerequisites

1. App running in Tauri dev mode:

```bash
cd bytescape
pnpm tauri dev
```

2. Backend telemetry command available:
- `invoke('get_media_runtime_diagnostics')`

3. Scenario dataset:
- Media-heavy feed entries
- Profile media with lightbox navigation available
- Vault files with image/video previews

---

## Scenario (30 Minutes)

Run the full sequence in one uninterrupted session.

### Phase 0 (0-5 min) — Warmup

1. Open `Feed`.
2. Scroll continuously through mixed media.
3. Start snapshot logging (every 60s).

### Phase 1 (5-15 min) — Tab Churn Loop

Repeat for 10 minutes:
1. Open `Feed`, scroll 20 seconds.
2. Switch to `Profile`, open media section for 20 seconds.
3. Switch to `Vault`, open list/grid and idle 20 seconds.
4. Return to `Feed`.

### Phase 2 (15-25 min) — Profile Lightbox Stress

1. In `Profile`, open media lightbox.
2. Trigger next/prev navigation in a tight loop (target: 200 total transitions).
3. Keep snapshots running every 60 seconds.

### Phase 3 (25-30 min) — Vault Modal Loop

1. In `Vault`, repeatedly open/close preview modal on large media files.
2. Target: at least 40 open/close cycles.
3. End with 2 minutes idle on `Feed`.

---

## Snapshot Fields

Collect these every 60 seconds:

```json
{
  "ts": "2026-05-16T00:00:00Z",
  "phase": "phase-1",
  "active_screen": "feed",
  "process_rss_mb": 0,
  "js_heap_mb": 0,
  "diag": {
    "blob_cache_bytes": 0,
    "blob_cache_files": 0,
    "in_flight_exports": 0,
    "recent_exports": 0,
    "last_eviction_ts": null
  },
  "object_url_count": null,
  "notes": "optional"
}
```

If a metric is temporarily unavailable, write `null` and note why.

---

## Memory Gate (Pass/Fail)

Fail if any condition is true:

1. RSS trend breach:
- After warmup (minute 5), process RSS increases by more than 300 MB and does not stabilize within 5 consecutive snapshots.

2. Export churn breach:
- `in_flight_exports > 0` across 3 consecutive idle snapshots.

3. Object URL breach:
- `object_url_count` increases monotonically for the final 10 minutes with no downward correction.

4. Runtime stability breach:
- UI freeze/crash, or repeated unresponsive periods over 10 seconds.

Pass only if none of the above occurs.

---

## Required Artifact Output

Write one run artifact under `.github/agents/prompts/` containing:

1. Scenario start/end timestamps.
2. Snapshot table or NDJSON excerpt.
3. Gate verdict (`PASS` / `FAIL`).
4. Residual risks and missing telemetry (if any).

Suggested filename:
- `memory-soak-report-v24-YYYY-MM-DD.md`

---

## DevTools Helper (Optional)

Run in Tauri WebView DevTools console to sample backend diagnostics manually:

```js
await window.__TAURI__.core.invoke('get_media_runtime_diagnostics')
```

If this command is missing, mark soak gate as `BLOCKED` and escalate to Track A.

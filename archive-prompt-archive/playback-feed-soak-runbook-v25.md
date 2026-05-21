# Playback + Feed Soak Runbook v25

Date: 2026-05-16
Owner: Systems
Purpose: S2 churn/playback gate for video lens stability

---

## Scope

Validate the exact user-reported regressions:

1. Video lens population churn/disappearance.
2. Playback hard resets while interacting with in-view videos.
3. Ordering instability across repeated load-more.

Duration: 15 minutes.

---

## Prerequisites

1. App running:

```bash
cd bytescape
pnpm tauri dev
```

2. DevTools available for the running app.
3. Helper script loaded from `bytescape/debug_feed_playback_v25.js`.

Optional backend diagnostic command:

- preferred: `get_timeline_unified_diagnostics`

If unavailable, run the gate with DOM-only metrics and mark backend cursor diagnostics as missing.

---

## Scenario (15 minutes)

### Phase A (0-2 min): Baseline setup

1. Open `All` tab.
2. Switch lens to `Video`.
3. Capture initial snapshot.

### Phase B (2-9 min): Scroll + play/pause churn

Repeat continuously:

1. Scroll down in `feed-scroll-container`.
2. Play/pause multiple visible videos.
3. Keep at least one video interaction every 20-30 seconds.

### Phase C (9-13 min): Load-more progression

1. Trigger `Load Older Posts` at least 5 times.
2. After each click, capture snapshot once feed settles.

### Phase D (13-15 min): Lens switch continuity check

1. Switch `Video -> All -> Video`.
2. Interact with in-view video(s).
3. Capture final snapshots.

---

## Snapshot Schema

Capture at fixed interval (60s recommended), and after each load-more:

```json
{
  "ts": "2026-05-16T00:00:00Z",
  "phase": "B",
  "active_tab": "all",
  "media_lens": "video",
  "visible_video_count": 0,
  "active_playback_count": 0,
  "feed_list_length": 0,
  "first_item_identifier": "",
  "last_item_identifier": "",
  "backend_cursor_diag": null,
  "notes": ""
}
```

Item identifiers can be stable UI-derived fingerprints if raw post IDs are not exposed in DOM.

---

## Pass/Fail Gates

Fail if any condition occurs:

1. Visible-card churn:
- During steady interaction (no lens/tab switch), already-visible cards are replaced/jump unexpectedly more than once per minute.

2. Ordering instability:
- Across load-more cycles, first/last identifiers oscillate or regress in a way inconsistent with monotonic older-page progression.

3. Playback hard-reset recurrence:
- In-view active videos repeatedly restart from near-zero without user seek/replay intent.

Pass only if none of the above occurs and evidence is recorded.

---

## Required Report Artifact

Create one report file under `.github/agents/prompts/`:

- `playback-feed-soak-report-v25-YYYY-MM-DD.md`

Include:

1. Start/end timestamps.
2. Snapshot table excerpt.
3. PASS/FAIL verdict.
4. Residual risks and missing diagnostics.

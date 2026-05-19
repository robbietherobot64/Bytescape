# Systems v24 Runtime Contract — Tab Lifecycle + Media Boundaries

Date: 2026-05-16
Owner: Systems
Scope: S0 + S1 architecture contract for frontend implementation and verification

---

## Purpose

Define one authoritative lifecycle policy for tabs/screens so media resources have deterministic release boundaries. This contract is the source of truth for Track B implementation in `App.tsx` and `VideoPlayer.tsx`.

---

## Current-State Findings (Kickoff Audit)

1. `App.tsx` keeps all tabs mounted and hides inactive tabs with `display: none`.
2. `TabActiveContext.tsx` comments claim provider wiring exists, but app shell does not currently provide it.
3. `VideoPlayer.tsx` does not currently consume tab-active context; playback behavior is only viewport-driven.

---

## Lifecycle Modes

- `keepalive`: mounted while inactive; no heavy native resources allowed.
- `suspend`: mounted while inactive but must release heavy resources (`video` src pipelines, object URLs, timers, subscriptions).
- `unmount`: inactive tab is not rendered.

---

## Screen Policy Matrix

| Screen | Mode | Reason |
|---|---|---|
| `feed` | `unmount` | Highest media density and scroll-state memory pressure |
| `profile` | `unmount` | Lightbox/media preview state accumulates under long sessions |
| `vault` | `unmount` | File preview and modal media state are heavy |
| `webview` | `unmount` | Embedded browser/runtime memory should never be hidden-mounted |
| `peer-profile` | `unmount` | Similar media profile pressure to local profile |
| `profile-browser` | `unmount` | Multi-profile traversal can retain large render state |
| `profile-builder` | `suspend` | Heavy editor state; preserve only if resource teardown is explicit |
| `chat` | `suspend` | Preserve convo context but release media/timers when inactive |
| `friends` | `suspend` | Keep interaction context; release polling/media resources |
| `forum` | `suspend` | Moderate state; bounded resource usage required when inactive |
| `group` | `suspend` | Moderate state; bounded resource usage required when inactive |
| `settings` | `keepalive` | Lightweight state, no hot media path |
| `import` | `keepalive` | Lightweight/transactional, no persistent media decode path |
| `audit` | `keepalive` | Lightweight status UI |
| `profile-view` | `suspend` | Remote profile content may include media-rich embeds |

Notes:
- `suspend` means Track B must prove explicit release behavior in inactive state.
- Any screen with unresolved suspend semantics can be temporarily promoted to `unmount` until proven safe.

---

## App Shell Contract (Track B)

1. Add `TAB_LIFECYCLE_POLICY: Record<Screen, LifecycleMode>` in `App.tsx` or store metadata.
2. Render behavior by mode:
- `keepalive`: always render; hide inactive via CSS.
- `suspend`: always render; provide `TabActiveContext` with `false` when inactive.
- `unmount`: render only when active.
3. For all mounted modes (`keepalive`, `suspend`), wrap tab content in `TabActiveContext.Provider`.

Pseudo-flow:

```ts
const mode = TAB_LIFECYCLE_POLICY[tab.screen] ?? 'suspend';
if (mode === 'unmount' && !isActive) return null;

return (
  <TabActiveContext.Provider value={isActive}>
    <div style={isActive ? activeStyle : inactiveStyle}>{renderTabScreen(tab)}</div>
  </TabActiveContext.Provider>
);
```

---

## Video Contract (Track B)

`VideoPlayer` must consume `useTabActive()` and enforce release-on-inactive:

1. On tab inactive:
- `pause()`
- `removeAttribute('src')`
- `load()`
- release global active-video ownership
2. On tab active:
- allow normal visibility/autoplay logic
3. Keep fullscreen guard to avoid destructive teardown while fullscreen is active in active tab.

---

## Backend Dependency (Track A)

Soak gate requires `get_media_runtime_diagnostics` with stable shape:

```json
{
  "blob_cache_bytes": 0,
  "blob_cache_files": 0,
  "in_flight_exports": 0,
  "recent_exports": 0,
  "last_eviction_ts": null
}
```

Track B must not finalize memory gate sign-off without this telemetry.

---

## S0/S1 Acceptance Criteria

1. Inactive `unmount` screens are removed from DOM.
2. `TabActiveContext.Provider` exists on all mounted tab panes.
3. `VideoPlayer` reacts to inactive tabs with deterministic teardown.
4. No stale comments remain that claim context wiring is active if not true.

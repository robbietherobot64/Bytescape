# Frontend Sprint v24 — Media Leak Closure (Lens)

Sprint: v24 (stabilize mode)
Track: B (frontend React/TypeScript)
Date: 2026-05-16
Active analysis: [memory-leak-analysis-v24.md](memory-leak-analysis-v24.md)

---

## Sprint Goal

Close the remaining frontend leak vectors by fixing object URL ownership, replacing byte-over-IPC preview flows with URL-based previews, and enforcing deterministic media teardown when tabs/views deactivate.

No new profile features in this sprint.

---

## P0 — Fix Object URL Ownership Bugs

### Problem

Current profile/vault preview paths can create object URLs without guaranteed revocation.

Key evidence:
- [bytescape/src/screens/ProfileScreen.tsx](bytescape/src/screens/ProfileScreen.tsx#L1458)
- [bytescape/src/screens/ProfileScreen.tsx](bytescape/src/screens/ProfileScreen.tsx#L1503)
- [bytescape/src/components/VaultFileModal.tsx](bytescape/src/components/VaultFileModal.tsx#L75)

### Required changes

1. Profile lightbox:
- Revoke previous `lightboxUrl` before replacing with a new one.
- Ensure next/prev navigation cannot accumulate orphaned blob URLs.

2. VaultFileModal:
- Refactor preview effect cleanup to avoid stale closure on `previewUrl`.
- Maintain a ref for current URL (or use functional cleanup pattern) so revoke always targets the latest URL.

3. Add explicit cleanup on component unmount for every object URL created in these flows.

### Files to modify

- [bytescape/src/screens/ProfileScreen.tsx](bytescape/src/screens/ProfileScreen.tsx)
- [bytescape/src/components/VaultFileModal.tsx](bytescape/src/components/VaultFileModal.tsx)

---

## P1 — Move Preview Surfaces to URL-First APIs

### Problem

Preview surfaces still call `vault_get_file_data` and materialize `number[]` in JS for routine viewing.

### Required changes

1. Switch profile lightbox and vault modal preview to URL-based path (`vault_get_file_url` once backend lands).
2. Keep byte-based path only for explicit operations that truly require bytes.
3. Preserve image/video/audio/document preview behavior.

### Files to modify

- [bytescape/src/screens/ProfileScreen.tsx](bytescape/src/screens/ProfileScreen.tsx)
- [bytescape/src/components/VaultFileModal.tsx](bytescape/src/components/VaultFileModal.tsx)
- [bytescape/src/providers/TauriDataProvider.ts](bytescape/src/providers/TauriDataProvider.ts) if needed for typed wrapper

---

## P2 — Deterministic Video Teardown on Inactive Views

### Problem

`VideoPlayer` currently avoids `src` teardown on unmount, while some screens still perform ad-hoc DOM teardown.

### Required changes

1. Reintroduce deterministic teardown in `VideoPlayer` for inactive/unmounted state:
- `pause()`
- `removeAttribute('src')`
- `load()`

2. Wire this to visibility/tab-active lifecycle (with Systems sprint context wiring).
3. Remove duplicated ad-hoc cleanup where centralized lifecycle is sufficient, but keep safety nets until systems integration is verified.

### Files to modify

- [bytescape/src/components/VideoPlayer.tsx](bytescape/src/components/VideoPlayer.tsx)
- [bytescape/src/screens/FeedScreen.tsx](bytescape/src/screens/FeedScreen.tsx) minimal adjustments only if required
- [bytescape/src/screens/PeerProfileScreen.tsx](bytescape/src/screens/PeerProfileScreen.tsx) minimal adjustments only if required

---

## P3 — Bound Media Grid Work in Profile Screen

### Problem

Profile media view keeps the full media list in memory and renders full grid structure even when previews are capped.

### Required changes

1. Add bounded initial render window for media tiles (with incremental "load more" chunks).
2. Keep thumbnail fetch bounded and decoupled from full list size.
3. Ensure switching away from media tab releases preview URLs and any temporary state.

### Files to modify

- [bytescape/src/screens/ProfileScreen.tsx](bytescape/src/screens/ProfileScreen.tsx)
- [bytescape/src/components/profile/MediaGallery.tsx](bytescape/src/components/profile/MediaGallery.tsx) if needed

---

## P4 — Regression Tests

At minimum add/update tests for:

1. VaultFileModal preview URL is revoked on file change/unmount.
2. Profile lightbox next/prev does not leak object URLs.
3. URL-first preview path is used instead of byte IPC in modal/lightbox code paths.

If full unit coverage is impractical for DOM URL revocation, provide a focused manual verification note in progress log.

---

## Constraints

Do:
- Prioritize memory stability over UX embellishments.
- Keep changes localized to media lifecycle and preview paths.
- Coordinate with backend command additions from v24 Track A.

Do not:
- Do not modify Rust files in `src-tauri/src/`.
- Do not add new profile modules/themes/features.
- Do not reintroduce full-image fallback in thumbnail grids.

---

## Verification

Run before handoff:

- `cd bytescape && npx tsc --noEmit`
- `cd bytescape && pnpm test -- --run`
- `cd bytescape/src-tauri && cargo check`

Behavior checks:

1. Open profile media lightbox and press next/prev 200 times: no progressive memory climb.
2. Open/close vault modal repeatedly on large images/videos: memory should settle.
3. Tab-switch between feed/profile/vault repeatedly: no retained playback/pipeline buildup.

---

## Deliverables

1. Frontend commit(s) implementing P0-P4.
2. A short manual soak report with exact scenario, duration, and observed memory behavior.
3. Update [progress.md](progress.md) with evidence and any residual risks.

# Memory Leak Root-Cause Analysis — v24 Stabilize Mode

Date: 2026-05-16
Owner: PM / Systems
Scope: Desktop runtime memory growth, media jank, freeze-level regressions

---

## Executive Summary

The leak pattern is very likely multi-causal, but two regressions stand out as primary:

1. App-wide tab persistence keeps all screens mounted with `display: none`, so media-heavy screens are hidden, not torn down.
2. Media lifecycle teardown is inconsistent: some paths release pipelines/URLs, others do not.

A third contributor magnifies spikes:

3. Several preview paths still fetch raw file bytes via IPC (`number[]`) instead of URL/path streaming, creating large transient allocations and decode pressure.

This is why users can observe both "memory leak" and "janky playback" at the same time.

---

## Concrete Evidence (Code Forensics)

### A. Hidden-tab retention architecture (high confidence)

- [bytescape/src/App.tsx](bytescape/src/App.tsx#L676) documents that all tabs are rendered simultaneously and inactive tabs are hidden with `display: none`.
- [bytescape/src/App.tsx](bytescape/src/App.tsx#L907) maps all tabs and keeps inactive panes mounted.

Impact:
- Media elements and component state remain alive across tab switches.
- Any stale object URLs, video elements, decoded frames, and cached URLs persist longer than expected.

### B. Video teardown regression path (high confidence)

- [bytescape/src/components/VideoPlayer.tsx](bytescape/src/components/VideoPlayer.tsx#L117) unmount cleanup pauses video but does not clear `src` + `load()`.
- The file-level comment explicitly avoids destructive teardown for smoothness.
- Feed/peer screens still do explicit teardown on filter changes:
  - [bytescape/src/screens/FeedScreen.tsx](bytescape/src/screens/FeedScreen.tsx#L89)
  - [bytescape/src/screens/PeerProfileScreen.tsx](bytescape/src/screens/PeerProfileScreen.tsx#L112)

Impact:
- Lifecycle behavior is inconsistent and brittle.
- Hidden tabs + non-destructive unmount can leave native media resources resident.

### C. Object URL lifecycle defects in profile/vault flows (high confidence)

1) Profile lightbox navigation
- [bytescape/src/screens/ProfileScreen.tsx](bytescape/src/screens/ProfileScreen.tsx#L1458) creates object URLs for full media preview.
- [bytescape/src/screens/ProfileScreen.tsx](bytescape/src/screens/ProfileScreen.tsx#L1503) calls `openLightbox(next)` during nav without revoking previous URL first.
- [bytescape/src/screens/ProfileScreen.tsx](bytescape/src/screens/ProfileScreen.tsx#L1484) revokes only on explicit close.

Likely outcome: each next/prev can leak previous blob URL until close (or indefinitely if replaced repeatedly).

2) VaultFileModal stale cleanup closure
- [bytescape/src/components/VaultFileModal.tsx](bytescape/src/components/VaultFileModal.tsx#L75) effect depends on `selectedFile?.id` but cleanup references `previewUrl` from closure.
- [bytescape/src/components/VaultFileModal.tsx](bytescape/src/components/VaultFileModal.tsx#L103) attempts revoke in cleanup.

Likely outcome: cleanup often sees stale/null `previewUrl`, leaving created URLs unreleased.

### D. Full-file byte IPC in preview paths (high confidence)

- [bytescape/src/screens/ProfileScreen.tsx](bytescape/src/screens/ProfileScreen.tsx#L1463) lightbox loads bytes via `vault_get_file_data`.
- [bytescape/src/components/VaultFileModal.tsx](bytescape/src/components/VaultFileModal.tsx#L89) modal preview does the same.
- [bytescape/src/screens/ProfileScreen.tsx](bytescape/src/screens/ProfileScreen.tsx#L824) and [bytescape/src/screens/ProfileScreen.tsx](bytescape/src/screens/ProfileScreen.tsx#L880) also read full bytes for picker/upload workflows.

Impact:
- `Vec<u8> -> number[] -> Uint8Array -> Blob -> object URL` is memory-expensive.
- Large files produce transient peaks and GC pressure.
- This is exactly the wrong data path for routine preview in a long-lived UI session.

### E. Backend hot-path risks still present (medium confidence)

- [bytescape/src-tauri/src/commands/media.rs](bytescape/src-tauri/src/commands/media.rs#L1773) `resolve_blob_urls_batch` can still export uncached blobs in loop.
- Semaphore exists, but there is no request coalescing per hash. Repeated misses across consumers can duplicate work.
- [bytescape/src-tauri/src/commands/media.rs](bytescape/src-tauri/src/commands/media.rs#L366) `get_media_blob_bytes` still supports large IPC payload returns (guarded, but expensive by design).

### F. Architecture drift signal (medium confidence)

- [bytescape/src/contexts/TabActiveContext.tsx](bytescape/src/contexts/TabActiveContext.tsx#L1) describes a context-gated strategy for inactive tabs.
- No active consumer wiring found in app shell/video player.

Impact:
- Intented safety architecture exists on paper but not in active path.

---

## Root Cause Ranking

1. Tab persistence with hidden mounted media screens (primary)
2. Inconsistent video/resource teardown (primary)
3. Object URL lifecycle leaks in profile/vault preview paths (primary)
4. Full-byte IPC preview strategy creating allocation spikes (primary)
5. Batch export/coalescing gaps in backend media resolver (secondary)
6. Missing soak-test guardrails allowing regressions to re-enter (secondary)

---

## Stabilization Strategy (What must happen in v24)

1. Make media lifecycle deterministic at screen/tab boundaries.
2. Replace byte-over-IPC preview paths with URL/path-based preview APIs.
3. Fix object URL ownership with explicit create/revoke pairing.
4. Add backend in-flight de-duplication for blob export requests.
5. Add a systems-owned memory soak harness and acceptance budgets.

---

## Done Criteria for “once and for all”

- No monotonic RSS growth during 30-minute tab-switch/media-browse soak.
- No progressive increase in live `video` element decoders after repeated navigation.
- No object URL accumulation during 200 lightbox next/prev operations.
- Thumbnail surfaces never trigger full-file byte IPC.
- Preview surfaces use URL-based streaming path by default.
- CI/diagnostics catch regressions before merge.

# Backend Sprint v24 — Media Leak Finalization (Engine)

Sprint: v24 (stabilize mode)
Track: A (backend Rust)
Date: 2026-05-16
Active analysis: [memory-leak-analysis-v24.md](memory-leak-analysis-v24.md)

---

## Sprint Goal

Eliminate backend contributors to recurring memory regressions by removing heavy preview IPC paths, deduplicating blob export work, and adding enforceable runtime diagnostics.

This sprint is not feature work. It is leak closure and stability hardening.

---

## P0 — URL-First Preview APIs (replace byte IPC for routine preview)

### Problem

Frontend preview flows still rely on `vault_get_file_data` (`Vec<u8>` over IPC). This creates large transient allocations and decode pressure.

### Required backend changes

1. Add `vault_get_file_url(file_id)` command:
- Resolves `VaultFile` by ID.
- Ensures file exists in `blob_cache` (streaming export path only).
- Returns localhost media server URL (`http://127.0.0.1:{port}/{filename}`), not bytes.

2. Add `vault_get_thumbnail_url(file_id)` command:
- Returns stable URL for persisted thumbnail when available.
- If missing thumbnail and file is image, attempt bounded generation (respect size cap).
- Return `None` instead of expensive fallback if generation is not possible.

3. Keep `vault_get_file_data` for explicit export/download only.
- Update docs/comments to mark it non-default for preview surfaces.
- Keep size guard in place.

### Files to modify

- [bytescape/src-tauri/src/commands/vault.rs](bytescape/src-tauri/src/commands/vault.rs)
- [bytescape/src-tauri/src/lib.rs](bytescape/src-tauri/src/lib.rs)
- Supporting helper(s) in [bytescape/src-tauri/src/commands/media.rs](bytescape/src-tauri/src/commands/media.rs) only if needed

---

## P1 — In-flight Blob Export Coalescing

### Problem

`get_media_blob` and `resolve_blob_urls_batch` can perform duplicate export work for the same hash under concurrent misses.

### Required backend changes

1. Introduce in-flight request coalescing keyed by normalized hash:
- First request performs export.
- Concurrent requests await the same completion result.
- Avoid duplicate export attempts for identical hash/path in the same window.

2. Keep existing semaphore cap, but add per-hash coalescing on top.

3. Ensure coalescing map is cleaned on success/failure (no stale entries).

### Files to modify

- [bytescape/src-tauri/src/commands/media.rs](bytescape/src-tauri/src/commands/media.rs)

---

## P2 — Safe Batch Resolution Behavior

### Problem

`resolve_blob_urls_batch` currently attempts expensive export fallback for cache misses during a hot UI path.

### Required backend changes

1. Add explicit behavior flag to batch resolver (or default behavior change):
- Default hot-path mode: cache-only resolution for misses (no export).
- Optional explicit mode for background prefetch that permits export.

2. Ensure unresolved cache-miss entries return cleanly and do not trigger heavy work in render loops.

3. Preserve existing behavior for direct single-item resolves where explicit fetch is intended.

### Files to modify

- [bytescape/src-tauri/src/commands/media.rs](bytescape/src-tauri/src/commands/media.rs)
- [bytescape/src-tauri/src/lib.rs](bytescape/src-tauri/src/lib.rs) if command signature changes

---

## P3 — Runtime Diagnostics Command (for soak verification)

### Problem

We lack a first-class backend diagnostic surface to prove leak closure over long sessions.

### Required backend changes

Add `get_media_runtime_diagnostics` command returning:
- blob cache directory size (bytes)
- blob cache file count
- in-flight export request count
- recent export count/window
- optional last eviction timestamp

This should be lightweight and safe in production builds.

### Files to modify

- [bytescape/src-tauri/src/commands/media.rs](bytescape/src-tauri/src/commands/media.rs)
- [bytescape/src-tauri/src/lib.rs](bytescape/src-tauri/src/lib.rs)

---

## Constraints

Do:
- Use streaming export (`export_media_to_file`) and header reads (`get_media_header`) only.
- Keep cache and resolver behavior deterministic.
- Preserve source compatibility for existing feed/media surfaces.

Do not:
- Do not modify frontend files in `src/`.
- Do not add unrelated connector/federation work.
- Do not reintroduce full-blob reads in hot paths.

---

## Verification

Run before handoff:

- `cd bytescape/src-tauri && cargo check`
- `cd bytescape && npx tsc --noEmit`
- `cd bytescape && pnpm test -- --run`

Behavior checks:

1. Repeated calls to `vault_get_file_url` for same file should not duplicate export work.
2. Batch resolve in default mode must not trigger uncached blob export churn.
3. Diagnostics command should report stable cache/in-flight values during idle.

---

## Deliverables

1. Backend commit(s) with P0-P3 implemented.
2. Short diagnostics log snapshot proving no runaway export churn in a repeated media browse scenario.
3. Update [progress.md](progress.md) with exact commands and outcomes.

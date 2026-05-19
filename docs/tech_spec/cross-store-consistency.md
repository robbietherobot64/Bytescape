# Cross-Store Consistency Contract: redb ↔ Iroh

## Problem Statement

Bytescape uses a dual-storage model:
- **redb** — local key-value store for item indexes, metadata, and application state (17 tables, all `&str → &str` JSON serialization).
- **Iroh Blobs** — content-addressed blob store for media files (images, videos, attachments) distributed across the P2P network.

`BytescapeItem.media_blobs[]` contains Iroh blob hashes that reference media content. However, there is **no transactional boundary** between redb writes and Iroh blob storage. This creates three critical failure modes with no detection or recovery path.

## Dual-Storage Model

```
┌─────────────────────────────────────────────────────────────┐
│                       Bytescape Item                        │
│  ┌───────────────────────────────────────────────────────┐  │
│  │ redb (ITEMS_TABLE)                                     │  │
│  │  key: item_id (UUID string)                            │  │
│  │  value: JSON-serialized BytescapeItem                  │  │
│  │    ├── source, original_id, title, content, ...        │  │
│  │    └── media_blobs: ["<iroh-hash-1>", "<iroh-hash-2>"] │  │
│  └───────────────────────────────────────────────────────┘  │
│                          │                                   │
│         media_blobs[] references                              │
│                          ▼                                   │
│  ┌───────────────────────────────────────────────────────┐  │
│  │ Iroh Blob Store (content-addressed)                    │  │
│  │  hash → blob bytes (images, video, attachments)        │  │
│  │  Distributed via P2P sync (Iroh protocol)              │  │
│  └───────────────────────────────────────────────────────┘  │
└─────────────────────────────────────────────────────────────┘
```

**Write path (current):**
1. Media blob stored in Iroh → returns hash
2. Hash appended to `BytescapeItem.media_blobs[]`
3. Item serialized to JSON → written to redb `ITEMS_TABLE`

**Read path (current):**
1. Item deserialized from redb
2. For each hash in `media_blobs[]`, resolve via Iroh blob store
3. If blob not found locally, attempt P2P sync fetch

## Failure Modes

### FM-1: Orphan Blob (redb row deleted, Iroh blob survives)

**Scenario:** User deletes a post with 3 attached images. The redb row is removed, but the 3 Iroh blobs remain in the local blob store and continue to replicate to peers.

**Impact:**
- Wasted local disk space (unbounded — no cleanup path exists)
- Wasted P2P bandwidth (orphan blobs still sync to peers)
- No way to discover or reclaim orphan blobs

**Detection:** Iroh blob exists on disk, but no redb item references its hash.

### FM-2: Broken Media Reference (Iroh blob lost, redb row survives)

**Scenario:** Iroh blob is evicted from local cache, peer sync fails to re-fetch, or the blob was never successfully stored. The redb item still lists the hash in `media_blobs[]`, but the blob cannot be resolved.

**Impact:**
- Feed cards show broken images / loading spinners indefinitely
- Vault displays missing media placeholders
- User experience degrades silently — no error feedback

**Detection:** redb item references hash, but Iroh blob store returns "not found" for that hash.

### FM-3: Dangling Hash (app crash mid-import)

**Scenario:** During a Facebook/Instagram archive import, the app crashes after writing the item to redb but before all media blobs are stored in Iroh. The item exists with partial `media_blobs[]` — some hashes point to real blobs, some do not.

**Impact:**
- Partially imported items with missing media
- No way to distinguish "blob not yet stored" from "blob permanently lost"
- Import resume/retry logic cannot identify which blobs are missing

**Detection:** Item exists in redb, but one or more hashes in `media_blobs[]` have no corresponding Iroh blob.

## Recommended Remediation

### Background Consistency Check Job

A periodic background job that compares redb blob references against the Iroh blob inventory:

```
┌──────────────┐     scan all items     ┌──────────────────┐
│  redb         │ ──────────────────────▶│  BLOB_REFERENCE  │
│  ITEMS_TABLE  │                        │  VERIFY table    │
│               │                        │  (audit log)     │
└──────────────┘                        └──────────────────┘
       │                                         │
       │  media_blobs[] hashes                   │  status: verified | missing | orphan
       ▼                                         │
┌──────────────┐                                 │
│  Iroh Blob   │ ◀───────────────────────────────┘
│  Inventory   │
└──────────────┘
```

**Schedule:** Run on app startup + every 24 hours (configurable).

**Algorithm:**
1. Scan all items in `ITEMS_TABLE`, collect all unique hashes from `media_blobs[]`
2. For each hash, check Iroh blob store existence → record as `verified` or `missing`
3. Scan Iroh blob inventory, check if each blob hash is referenced by any redb item → record as `referenced` or `orphan`
4. Write results to `BLOB_REFERENCE_VERIFY` audit table

### `BLOB_REFERENCE_VERIFY` Audit Schema

**redb table definition (for Backend agent to implement):**
```
BLOB_REFERENCE_VERIFY_TABLE: TableDefinition<&str, &str>
  key:   blob_hash (Iroh content hash string)
  value: JSON {
    "status": "verified" | "missing" | "orphan",
    "referenced_by": ["item_id_1", "item_id_2", ...],  // empty for orphans
    "last_checked": 1747612800,  // Unix timestamp
    "size_bytes": 1048576,       // from Iroh blob metadata
    "action": null | "reclaim" | "re-fetch"
  }
```

**Status semantics:**
| Status | Meaning | Action |
|--------|---------|--------|
| `verified` | Blob exists AND is referenced by ≥1 item | No action |
| `missing` | Item references hash, but blob not found in Iroh | Flag for re-fetch or user notification |
| `orphan` | Blob exists in Iroh, but no item references it | Candidate for reclamation (deferred — manual review first) |

## API Contract: `verify_blob_integrity` Tauri Command

**Signature (for Backend agent to implement):**

```rust
#[tauri::command]
async fn verify_blob_integrity(
    state: State<'_, AppState>,
    mode: VerificationMode,  // "quick" | "full"
) -> Result<VerificationReport, String>
```

**`VerificationMode`:**
| Mode | Behavior |
|------|----------|
| `quick` | Check only items modified since last verification run (uses `last_checked` timestamp) |
| `full` | Scan entire `ITEMS_TABLE` and full Iroh blob inventory |

**`VerificationReport` (return type):**
```rust
struct VerificationReport {
    total_items_scanned: u64,
    total_blobs_checked: u64,
    verified: u64,
    missing: u64,
    orphan: u64,
    duration_ms: u64,
    missing_details: Vec<MissingBlobDetail>,   // hash, referenced_by item_ids
    orphan_details: Vec<OrphanBlobDetail>,      // hash, size_bytes
}
```

**Expected behavior:**
- Runs asynchronously — does not block the UI
- Writes results to `BLOB_REFERENCE_VERIFY_TABLE` as it progresses
- Returns summary report on completion
- Can be invoked manually from the Audit screen or runs automatically on startup

## Migration Path

This consistency contract is a **temporary safeguard** for the current redb + Iroh dual-storage architecture. It becomes unnecessary once the **Willow migration** is complete:

- Willow unifies items and media under a single content-addressed store
- Items and their media blobs share the same storage layer — no cross-store boundary
- The `BLOB_REFERENCE_VERIFY` table and `verify_blob_integrity` command can be removed after Willow migration

Until then, this contract provides:
1. **Visibility** — users can see which media is missing or orphaned
2. **Recovery path** — missing blobs can be flagged for re-fetch from P2P peers
3. **Disk hygiene** — orphan blobs can be identified for future reclamation

## Handoff

**Implementing agent:** Backend (Track A)

**Backend agent should:**
1. Implement the `BLOB_REFERENCE_VERIFY_TABLE` redb table definition
2. Implement the `verify_blob_integrity` Tauri command with `quick` and `full` modes
3. Register the command in `lib.rs`
4. Add a startup verification task (debounced, non-blocking)
5. Expose `VerificationReport` types for frontend consumption (Audit screen display)

**Frontend agent should (future sprint):**
1. Add a "Media Integrity" section to the Audit screen
2. Display verification results (verified / missing / orphan counts)
3. Provide manual "Run Verification" button

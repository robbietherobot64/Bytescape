## Evaluation Summary

### Option A — Full Immediate Replacement (redb -> willow_store_simple_sled)

Pros:
- Single data model aligned with Willow from end to end.
- Path-native querying semantics.

Cons / Risks:
- Large blast radius: all read/write paths, dedupe keys, pagination, and filtering APIs must be rewritten.
- Potential feature regressions in import/feed/chat while replacing mature redb code.
- Current dependency ecosystem showed compile friction when enabling Willow crates in this codebase (resolved by feature-gating `willow_25`).

Assessment: **High risk right now**.

### Option B — Hybrid Staged Migration (recommended)

Pros:
- Keeps imports/feed/chat stable while continuing Willow conformance work.
- Uses `path` as migration contract now, enabling transparent backend swap later.
- Lets us migrate by domain (items first, then messages/contacts) with measurable checkpoints.

Cons:
- Temporary dual-store complexity.

Assessment: **Best balance of velocity + safety**.

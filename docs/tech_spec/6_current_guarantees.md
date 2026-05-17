## 6) Current Guarantees

- Cross-account leakage prevention for chats via `owner_did` scoping + full wipe on logout.
- Feed semantics match requested model (Following / Feeds with selector / All merged).
- Vault ingestion from imports writes media into vault catalog for discoverability.
- Deletion pathways remove both index records and synced vault media catalog entries.

This document defines the storage boundaries between **redb** (local database) and **Iroh** (P2P sync) to prevent data inconsistency and clarify ownership.

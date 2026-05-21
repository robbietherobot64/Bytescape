## Current State

- Structured/social items (`BytescapeItem`, `VaultMessage`) are stored in `redb` via `DbManager`.
- Vault file metadata and blob references already live in Iroh Docs/Blobs (`SyncManager`), i.e. partially Willow-aligned behavior already exists for media.
- `BytescapeItem.path` has been added and backfilled using hierarchical format:
  - `/{source}/{type}/{year}/{month}/{id}`
- New imports now assign Willow-style paths at write time.

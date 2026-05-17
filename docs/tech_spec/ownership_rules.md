## Ownership Rules

### Rule 1: redb is Local Cache
- redb data is **NOT** synced to peers
- redb can be rebuilt from Iroh + re-import if lost
- redb stores denormalized data for fast queries

### Rule 2: Iroh Docs is Source of Truth for Vault
- Vault file metadata lives in Iroh Docs
- Multiple peers can edit (CRDT resolution)
- redb may cache Iroh Docs data for performance

### Rule 3: Iroh Blobs is Content-Addressed Storage
- Content addressed by BLAKE3 hash
- Deduplicated automatically
- Thumbnails stored as separate blobs

### Rule 4: Security-Sensitive Data Stays Local
- JWT tokens → keychain file only
- Iroh secret keys → keychain file only
- Never sync credentials via P2P

---

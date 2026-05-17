## Migration Strategy

### Current State (Technical Debt)
- ❌ `BytescapeItem` stored in redb only (not P2P synced)
- ❌ `VaultFile` stored in Iroh Docs (separate from items)
- ❌ No clear migration path between systems

### Target State
1. **Unified Item Model**: All content items use Iroh Docs for P2P sync
2. **redb as Index**: redb stores materialized views for fast queries
3. **Sync on Import**: Imported items automatically synced to Iroh

### Migration Steps
1. Add `sync_id: Option<NamespaceId>` to `BytescapeItem`
2. On import, create Iroh Doc entry + store sync_id
3. Background job syncs existing redb items to Iroh
4. Queries check Iroh first, fallback to redb

---

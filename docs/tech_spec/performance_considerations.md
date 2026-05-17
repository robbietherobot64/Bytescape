## Performance Considerations

### Query Patterns

| Query | Storage | Notes |
|-------|---------|-------|
| List items by date | redb | Indexed, fast |
| List items by source | redb | Filter on source field |
| Get vault stats | redb | Pre-computed counts |
| Get file content | Iroh Blobs | Stream from blob store |
| Search content | redb | Future: full-text index |
| Sync status | Iroh Docs | Check CRDT state |

### Caching Strategy

```
┌─────────────────────────────────────┐
│  Frontend Request                   │
└──────────────┬──────────────────────┘
               ▼
┌─────────────────────────────────────┐
│  redb (fast path)                   │
│  - Items, Messages, Contacts        │
│  - Materialized views               │
└──────────────┬──────────────────────┘
               │ (cache miss)
               ▼
┌─────────────────────────────────────┐
│  Iroh Docs/Blobs (slow path)        │
│  - P2P fetch                        │
│  - Update redb cache                │
└─────────────────────────────────────┘
```

---

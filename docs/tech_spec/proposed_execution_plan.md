## Proposed Execution Plan

1. **Stabilize path-indexed APIs on current store**
   - Add/expand path-prefix query interfaces on `DbManager` as migration-compatible API surface.
2. **Add shadow-write adapter (optional feature)**
   - On `save_item`, write to redb + Willow store in parallel under feature flag.
3. **Consistency verification tooling**
   - Compare counts/checksums/path coverage between stores.
4. **Read switch by endpoint**
   - Move archive/feed endpoints to Willow-backed reads once parity is proven.
5. **Remove redb item path for migrated entities**
   - Keep fallback read for one release cycle.

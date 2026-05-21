# Redb Secondary Index Schema Design

## Problem Statement

All 17 redb tables in Bytescape use `TableDefinition<&str, &str>` — a simple string key mapping to a JSON-serialized string value. This means **every non-key query requires a full table scan**:

1. Iterate every row in the table
2. Deserialize the JSON value
3. Filter in memory (e.g., `item.source == "facebook"`)
4. Sort in memory (e.g., `item.timestamp` descending)

At small scale (< 1,000 items) this is imperceptible. At 50,000+ items — a realistic target for users importing years of Facebook/Instagram archives — this becomes **multi-second** and blocks the async runtime.

**Current hot-path queries that suffer:**
- "List all Facebook items sorted by date" → full scan + JSON deserialize + filter + sort
- "List items in date range [start, end]" → full scan + JSON deserialize + range filter
- "List items by source with pagination" → full scan + JSON deserialize + filter + in-memory offset

## Proposed Secondary Indexes

Two new redb tables will provide indexed access patterns for the most common non-key queries:

### Index 1: `ITEMS_BY_SOURCE_TABLE`

**Schema:**
```
ITEMS_BY_SOURCE_TABLE: TableDefinition<(&str, &str), &str>
  key:   (source, original_id)  — composite key
  value: item_id (UUID string)
```

**Purpose:** Enable "all items from a specific source" queries without full table scan.

**Example queries enabled:**
- `list_items_by_source("facebook", limit=50, offset=0)` → range scan on `("facebook", "") .. ("facebook", ~)`
- `list_items_by_source("mastodon", limit=50, offset=0)` → range scan on `("mastodon", "") .. ("mastodon", ~)`
- `list_items_by_source("instagram", ...)` → same pattern

**How it works:**
redb supports composite tuple keys with lexicographic ordering. A range scan from `("facebook", "")` to `("facebook", "\xff\xff\xff...")` returns all Facebook items in key order, without touching Mastodon/Bluesky/other rows.

### Index 2: `ITEMS_BY_DATE_TABLE`

**Schema:**
```
ITEMS_BY_DATE_TABLE: TableDefinition<(u64, &str), &str>
  key:   (timestamp, item_id)  — composite key with timestamp first
  value: item_id (UUID string, redundant but simplifies value access)
```

**Purpose:** Enable "items sorted by date" queries without in-memory sort.

**Example queries enabled:**
- `list_items_by_date_range(start_ts, end_ts, limit=50)` → range scan on `(start_ts, "") .. (end_ts, ~)`
- `list_newest_items(limit=50)` → reverse iteration from highest timestamp
- `list_items_in_month(year, month)` → range scan on `(month_start_ts, "") .. (month_end_ts, ~)`

**Why `(timestamp, item_id)` as composite key:**
- `timestamp` as the first element enables range queries by time
- `item_id` as the second element ensures uniqueness (two items can have the same timestamp)
- Reverse iteration gives newest-first ordering natively

## Write Pattern

On every `save_item()` call (in `db/vault.rs` or equivalent), the write must be **transactional** across all three tables:

```
db.begin_write()
  ├── ITEMS_TABLE.insert(item_id, serialized_item)
  ├── ITEMS_BY_SOURCE_TABLE.insert((source, original_id), item_id)
  └── ITEMS_BY_DATE_TABLE.insert((timestamp, item_id), item_id)
db.commit()
```

**Key guarantee:** All three writes succeed or fail together. redb's transactional semantics ensure this — if commit fails, none of the writes are visible.

**On `delete_item()`:**
```
db.begin_write()
  ├── ITEMS_TABLE.remove(item_id)
  ├── ITEMS_BY_SOURCE_TABLE.remove((source, original_id))  // requires source+original_id lookup
  └── ITEMS_BY_DATE_TABLE.remove((timestamp, item_id))     // requires timestamp lookup
db.commit()
```

**Note:** Delete requires knowing the `source`, `original_id`, and `timestamp` of the item being deleted. These can be read from the `ITEMS_TABLE` row before deletion, or cached in the delete function's input parameters.

## Query Pattern

### `list_items_by_source(source, limit, offset)`

```
1. Open read transaction
2. Range scan ITEMS_BY_SOURCE_TABLE from (source, "") to (source, "\xff...")
3. Skip `offset` rows
4. Take `limit` rows, collecting item_id values
5. For each item_id, fetch full item from ITEMS_TABLE
6. Return Vec<BytescapeItem>
```

**Performance:** O(offset + limit) index lookups + O(limit) main table lookups. No full scan.

### `list_items_by_date_range(start, end, limit)`

```
1. Open read transaction
2. Range scan ITEMS_BY_DATE_TABLE from (start, "") to (end, "\xff...")
3. Take `limit` rows (reverse order for newest-first)
4. For each item_id, fetch full item from ITEMS_TABLE
5. Return Vec<BytescapeItem>
```

**Performance:** O(limit) index lookups + O(limit) main table lookups. No full scan, no in-memory sort.

## Migration: Backfill on First Startup

When the secondary index tables are first introduced, existing items in `ITEMS_TABLE` must be backfilled:

```
1. On app startup, check if ITEMS_BY_SOURCE_TABLE is empty
2. If empty → this is the first run after migration
3. Open read transaction on ITEMS_TABLE
4. For each row:
   a. Deserialize JSON value to BytescapeItem
   b. Insert into ITEMS_BY_SOURCE_TABLE with (item.source, item.original_id) → item_id
   c. Insert into ITEMS_BY_DATE_TABLE with (item.timestamp, item_id) → item_id
5. Commit backfill transaction
6. Log: "Backfilled N items into secondary indexes"
```

**Backfill considerations:**
- Should run asynchronously — does not block app startup UI
- Progress can be reported via a Tauri event for a loading indicator
- If backfill is interrupted (app crash), it should be resumable — check if each item already has index entries before inserting
- For large vaults (50K+ items), backfill may take 10-30 seconds

## Affected Call Sites (for Backend agent reference)

Based on the current codebase, these are the query paths that will benefit from secondary indexes:

| Call Site | Current Behavior | After Index |
|-----------|-----------------|-------------|
| `feed_aggregation.rs` — timeline fetch | Full scan of ITEMS_TABLE, filter by source, sort by date | Range scan on ITEMS_BY_SOURCE_TABLE, then ITEMS_TABLE lookup |
| `feed_aggregation.rs` — date-range filter | Full scan + in-memory sort | Range scan on ITEMS_BY_DATE_TABLE |
| `commands/import.rs` — dedup check | Full scan to find matching `original_id` + `source` | Direct lookup on ITEMS_BY_SOURCE_TABLE |
| Vault screen — source-filtered view | Full scan + filter | Range scan on ITEMS_BY_SOURCE_TABLE |

## Future Considerations

These secondary indexes are a **stopgap optimization** for the current redb architecture. They become **redundant** after the full **Willow migration**:

- Willow's path-based storage model supports native range queries on path prefixes
- Items stored as `/items/{source}/{original_id}` → source queries become path prefix scans
- Items stored with timestamp in path → date queries become path range scans
- No separate index tables needed

**After Willow migration:**
- `ITEMS_BY_SOURCE_TABLE` → replaced by Willow path prefix queries
- `ITEMS_BY_DATE_TABLE` → replaced by Willow path range queries
- Both index tables can be dropped during migration

## Handoff

**Implementing agent:** Backend (Track A)

**Backend agent should:**
1. Add `ITEMS_BY_SOURCE_TABLE` and `ITEMS_BY_DATE_TABLE` table definitions in `db/mod.rs`
2. Modify `save_item()` to write to all three tables within a single transaction
3. Modify `delete_item()` to remove from all three tables within a single transaction
4. Implement `list_items_by_source()` and `list_items_by_date_range()` query functions
5. Implement async backfill on first startup after migration
6. Update `feed_aggregation.rs` to use the new indexed query paths instead of full scans
7. Add unit tests for index write/delete consistency and query correctness

# Import.rs Decomposition Plan

## Problem Statement

`commands/import.rs` is **3,530 lines** — a single file handling Facebook ZIP parsing, Instagram ZIP parsing, Bluesky live import, Mastodon import, chat message import, `get_timeline` unified fetch, `get_unified_feed`, `commit_memories`, `parse_result` management, Bluesky DM operations, follow/unfollow operations, publishing, and dozens of helper functions.

This is the largest command module in Bytescape and acts as a God file. It makes code review, testing, and parallel development extremely difficult. Multiple agents touching this file simultaneously creates merge conflicts.

## Current File Structure (Section-by-Section Map)

| Line Range | Section | Functions | Approx Lines |
|------------|---------|-----------|-------------|
| 1–70 | Module docs, imports, constants | — | 70 |
| 70–180 | Shared types & helpers | `ParseResult`, `PublishResult`, `ImportProgress`, `willow_path_for_item` | 110 |
| 181–242 | Willow path migration | `migrate_willow_paths` | 62 |
| 243–292 | Facebook ZIP import | `import_facebook_zip` | 50 |
| 293–561 | Instagram ZIP import | `import_instagram_zip` | 269 |
| 562–614 | Auto-detect archive import | `import_archive_auto` | 53 |
| 615–695 | Debug ZIP contents | `debug_zip_contents` | 81 |
| 696–990 | Commit memories (persist parsed import) | `commit_memories` | 295 |
| 991–1079 | Bluesky post import | `import_bluesky_posts` | 89 |
| 1080–1493 | Mastodon post import | `import_mastodon_posts` | 414 |
| 1494–1661 | Timeline fetch | `get_timeline` | 168 |
| 1662–1797 | Author feed fetch | `get_author_feed` | 136 |
| 1798–2194 | Vault message import | `import_vault_messages` | 397 |
| 2195–2399 | Archive message import (FB/IG chat) | `import_archive_messages` | 205 |
| 2400–2505 | Bluesky DM send | `send_bsky_dm` | 106 |
| 2506–2603 | Bluesky conversation lookup | `get_or_create_bsky_convo` | 98 |
| 2604–2744 | List saved feeds | `list_saved_feeds` | 141 |
| 2745–2820 | List follows | `list_follows` | 76 |
| 2821–2878 | List followers | `list_followers` | 58 |
| 2879–2918 | Bluesky follow | `bluesky_follow` | 40 |
| 2919–2965 | Bluesky unfollow | `bluesky_unfollow` | 47 |
| 2966–3343 | Unified feed | `get_unified_feed` | 378 |
| 3344–3530 | Publish post | `publish_post` | 187 |

**Total: 21 Tauri commands + 1 public helper = ~3,530 lines**

## Proposed Module Structure

```
commands/import/
├── mod.rs              — Barrel re-exports, shared types (ImportProgress, ParseResult, PublishResult), willow_path_for_item
├── archive_import.rs   — Facebook ZIP, Instagram ZIP, auto-detect, debug ZIP, commit_memories
├── bluesky.rs          — Bluesky post import, timeline, author feed, saved feeds, follows/followers
├── mastodon.rs         — Mastodon post import
├── messages.rs         — Vault message import, archive chat import, Bluesky DM send, convo lookup
└── publishing.rs       — publish_post command
```

### Module Responsibilities

#### `mod.rs` (shared types + barrel)
- Re-export all Tauri commands for `lib.rs` registration
- Shared types: `ParseResult`, `PublishResult`, `ImportProgress`, `WillowMigrationResult`
- Shared helper: `willow_path_for_item`
- Constants: `MCL25`, `MCC25`, `MPL25`
- Re-exports from submodules so `lib.rs` registration is unchanged

#### `archive_import.rs` (~800 lines)
| Current Function | Line | Notes |
|-----------------|------|-------|
| `import_facebook_zip` | 243 | Delegates to `connectors::facebook` |
| `import_instagram_zip` | 293 | Delegates to `connectors::instagram` |
| `import_archive_auto` | 562 | Auto-detects ZIP type, dispatches to above |
| `debug_zip_contents` | 615 | Diagnostic utility |
| `commit_memories` | 696 | Persists `state.pending_import` to redb vault |
| `migrate_willow_paths` | 181 | Path migration utility |

**Dependencies:** `connectors::facebook`, `connectors::instagram`, `db::BytescapeItem`, `sync::SyncManager`, `AppState`

#### `bluesky.rs` (~700 lines)
| Current Function | Line | Notes |
|-----------------|------|-------|
| `import_bluesky_posts` | 991 | OAuth/app-password auth, paginated feed import |
| `get_timeline` | 1494 | Bluesky timeline fetch |
| `get_author_feed` | 1662 | Bluesky author feed fetch |
| `list_saved_feeds` | 2604 | List saved feed generators |
| `list_follows` | 2745 | List Bluesky follows |
| `list_followers` | 2821 | List Bluesky followers |
| `bluesky_follow` | 2879 | Follow a Bluesky actor |
| `bluesky_unfollow` | 2919 | Unfollow a Bluesky actor |

**Dependencies:** `connectors::bluesky`, `db::BytescapeItem`, `sync::SyncManager`, `AppState`

#### `mastodon.rs` (~420 lines)
| Current Function | Line | Notes |
|-----------------|------|-------|
| `import_mastodon_posts` | 1080 | Mastodon timeline fetch, media download, vault persistence |

**Dependencies:** `connectors::mastodon`, `db::BytescapeItem`, `sync::SyncManager`, `AppState`

#### `messages.rs` (~710 lines)
| Current Function | Line | Notes |
|-----------------|------|-------|
| `import_vault_messages` | 1798 | Import messages from vault storage |
| `import_archive_messages` | 2195 | Import chat from FB/IG archives |
| `send_bsky_dm` | 2400 | Send Bluesky direct message |
| `get_or_create_bsky_convo` | 2506 | Get or create Bluesky conversation |

**Dependencies:** `connectors::bluesky`, `db::VaultMessage`, `sync::SyncManager`, `AppState`

#### `publishing.rs` (~190 lines)
| Current Function | Line | Notes |
|-----------------|------|-------|
| `publish_post` | 3344 | Multi-destination publish (local + Bluesky + Mastodon + AP) |

**Dependencies:** `connectors::bluesky`, `connectors::mastodon`, `db::BytescapeItem`, `AppState`

**Note:** `publish_post` duplicates `posting.rs::publish_post_v2`. During decomposition, consider whether `publish_post` should delegate to `publish_post_v2` or be deprecated entirely.

## Import Graph

```
mod.rs
├── archive_import.rs    ──▶ connectors::facebook, connectors::instagram, db, sync
├── bluesky.rs           ──▶ connectors::bluesky, db, sync
├── mastodon.rs          ──▶ connectors::mastodon, db, sync
├── messages.rs          ──▶ connectors::bluesky, db, sync
└── publishing.rs        ──▶ connectors::bluesky, connectors::mastodon, db

archive_import, bluesky, mastodon, messages, publishing — all independent of each other.
All depend on: mod.rs (shared types), db, sync, AppState.
```

## `lib.rs` Registration Impact

**Current (single file):**
```rust
pub mod commands {
    pub mod import;
    // ...
}
```

**After decomposition (directory module):**
```rust
pub mod commands {
    pub mod import;  // import/mod.rs re-exports all commands
}
```

**No change needed in `lib.rs`** — `mod.rs` barrel re-exports make `commands::import::function_name` resolve identically. The Tauri command registration in `lib.rs` (e.g., `.invoke_handler(tauri::generate_handler![import_facebook_zip, ...])`) remains unchanged.

## `mod.rs` Barrel Pattern

```rust
// commands/import/mod.rs

mod archive_import;
mod bluesky;
mod mastodon;
mod messages;
mod publishing;

// Re-export all Tauri commands so lib.rs registration is unchanged
pub use archive_import::{
    import_facebook_zip,
    import_instagram_zip,
    import_archive_auto,
    debug_zip_contents,
    commit_memories,
    migrate_willow_paths,
};
pub use bluesky::{
    import_bluesky_posts,
    get_timeline,
    get_author_feed,
    list_saved_feeds,
    list_follows,
    list_followers,
    bluesky_follow,
    bluesky_unfollow,
};
pub use mastodon::import_mastodon_posts;
pub use messages::{
    import_vault_messages,
    import_archive_messages,
    send_bsky_dm,
    get_or_create_bsky_convo,
};
pub use publishing::publish_post;

// Shared types (remain in mod.rs)
pub use self::types::*;

mod types {
    // ParseResult, PublishResult, ImportProgress, etc.
}

// Shared helpers
pub fn willow_path_for_item(...) -> String { ... }
```

## Migration Sequence

1. **Create directory structure** — `commands/import/` with `mod.rs` and empty submodule files
2. **Move shared types** — `ParseResult`, `PublishResult`, `ImportProgress`, constants → `mod.rs`
3. **Move `archive_import.rs`** — cut/paste functions 243–695 + 181–242
4. **Move `bluesky.rs`** — cut/paste functions 991–1079, 1494–1661, 2604–2965
5. **Move `mastodon.rs`** — cut/paste functions 1080–1493
6. **Move `messages.rs`** — cut/paste functions 1798–2505
7. **Move `publishing.rs`** — cut/paste functions 3344–3530
8. **Add barrel re-exports** in `mod.rs`
9. **Verify** — `cargo check` passes, all Tauri commands resolve identically
10. **Delete** old `commands/import.rs` (now replaced by `commands/import/` directory)

## Known Tech Debt Items (to address during or after decomposition)

| Issue | Location | Notes |
|-------|----------|-------|
| `publish_post` duplicates `publish_post_v2` | `publishing.rs` / `commands/posting.rs` | Consider delegation or deprecation |
| `get_unified_feed` duplicates `feed_aggregation.rs` | `bluesky.rs` / `commands/feed_aggregation.rs` | Two competing unified feed implementations |
| OAuth vs app-password branching repeated 6+ times | `bluesky.rs` | Extract shared XRPC dispatch helper |
| `send_bsky_dm` returns `Ok(...)` on failure | `messages.rs` | Error handling bug |

## Handoff

**Implementing agent:** Backend (Track A)

**Backend agent should:**
1. Follow the migration sequence above
2. Ensure `cargo check` passes after each module move (can commit incrementally)
3. Preserve all existing Tauri command signatures — no frontend changes required
4. Address the known tech debt items as separate follow-up tasks (not in this decomposition)

# Sprint v28: Post-Audit Code Stabilization — Backend Track

## Objective

Execute the CRITICAL and HIGH backend stabilization tasks identified in the 2026-05-17 comprehensive code audit. This sprint closes open security vulnerabilities, adds redb secondary indexes, and begins decomposing the import monolith. All four agents work in parallel — you own the Rust backend exclusively.

## Pre-Conditions
- ✅ Rust compiles cleanly (`cargo check` — zero errors)
- ✅ All existing Rust tests pass
- ✅ Security addendum (`agent/agents/security-addendum.md`) lists four open items for your track
- ✅ Systems agent is producing architecture docs in `docs/tech_spec/` for cross-store consistency, secondary indexes, and import decomposition — wait for those before starting S28-3 and S28-4

## Context: Current State

| Stat | Value |
|------|-------|
| Rust source files | ~46 |
| Lines of Rust | ~22,900 |
| Tauri commands | 110+ registered in `lib.rs` |
| redb tables | 17 (all `&str → &str` with no secondary indexes) |
| Iroh ALPNs | 4 (docs, gossip, blobs, `bytescape/1.0`) |
| Backend test files | 7 (`tests/*.rs`) |

## Key Files Map

| File | Purpose | Lines |
|------|---------|-------|
| `src-tauri/src/lib.rs` | Tauri app builder, AppState, command registration | 1,202 |
| `src-tauri/src/db/mod.rs` | redb table definitions, DbManager | 541 |
| `src-tauri/src/commands/import.rs` | **Monolith** — all import logic | **3,530** |
| `src-tauri/src/commands/posting.rs` | Post compose/publish | 653 |
| `src-tauri/src/commands/mastodon.rs` | Mastodon API adapter | 1,524 |
| `src-tauri/src/connectors/bluesky.rs` | Bluesky AT Protocol integration | 2,228 |
| `src-tauri/src/connectors/facebook.rs` | Facebook ZIP parser | 1,775 |
| `src-tauri/src/security.rs` | SSRF guards, rate limiting | — |
| `src-tauri/src/activitypub/` | AP federation (11 files) | ~1,271 |
| `src-tauri/src/protocol.rs` | P2P protocol handler | 750 |
| `src-tauri/src/collab.rs` | Yjs CRDT + redb persistence | — |
| `src-tauri/src/sync.rs` | Iroh Docs/Blobs/Gossip | 848 |
| `src-tauri/src/models/mod.rs` | Shared data types | 699 |

## Tasks — CRITICAL Priority

### B28-1: Fix SEC-8 — SSRF in AP Inbox 🔥
**File:** `src-tauri/src/activitypub/inbox.rs` + `src-tauri/src/security.rs`

**Problem:** `fetch_actor_public_key` fetches arbitrary URLs from the untrusted `keyId` field in AP activity signatures. There is no private-IP check and no request timeout. An attacker can make the Bytescape AP inbox fetch `http://127.0.0.1:8080/admin` or `http://169.254.169.254/latest/meta-data/`.

**Required Fix:**
1. Before making any HTTP request in `fetch_actor_public_key`, validate the URL:
   - Check that the host is NOT a private/loopback IP:
     - `127.0.0.0/8` (loopback)
     - `10.0.0.0/8` (private)
     - `172.16.0.0/12` (private)
     - `192.168.0.0/16` (private)
     - `169.254.0.0/16` (link-local)
     - `::1` (IPv6 loopback)
     - `fc00::/7` (IPv6 unique local)
   - Reject with `Err("SSRF blocked: private network address")`.
2. Use the existing utilities in `src-tauri/src/security.rs` if they exist. If not, add a `pub fn is_private_addr(host: &str) -> bool` function.
3. Add a 10-second request timeout using `tokio::time::timeout()` wrapping the HTTP fetch.
4. Add a unit test that verifies private IPs are rejected.

**Reference:** The same fix was already applied for JWT `aud` claims in Sprint v13 (commit `7ba4c4a`, `SEC-4`). Follow the same pattern.

### B28-2: Fix SEC-9 — No AP Digest Verification 🔥
**File:** `src-tauri/src/activitypub/inbox.rs`

**Problem:** The inbox handler receives a `Digest` header but never verifies it against the request body hash. This allows a body substitution attack: an attacker can send a validly-signed `Create(Note)` to establish trust, then replay the signature with a different body (e.g., a spam payload).

**Required Fix:**
1. Parse the `Digest` header from incoming requests. Format: `Digest: SHA-256=<base64-hash>`.
2. Compute SHA-256 of the raw request body bytes.
3. Compare. If mismatch → return HTTP 400 with "Digest mismatch".
4. Use the `sha2` crate (already in `Cargo.toml` as a dependency).
5. Add a test: send a valid activity with correct digest → accepted. Send same activity with wrong digest → rejected.

### B28-3: Fix SEC-10 — Hand-Rolled SHA-256 in AP Signatures 🔥
**File:** `src-tauri/src/activitypub/signatures.rs`

**Problem:** ~120+ lines of custom SHA-256 implementation exist in the AP signature code instead of using the `sha2` crate. Hand-rolled crypto is fragile and a maintenance hazard.

**Required Fix:**
1. Locate the hand-rolled SHA-256 code in `signatures.rs`.
2. Replace with `sha2::Sha256` from the `sha2` crate (already in `Cargo.toml`).
3. Verify identical output by comparing test vectors before/after.
4. If there are existing signature tests, they must still pass.
5. If there are NO existing tests for this code, add at least 2 test vectors (known message → known SHA-256 hash).

### B28-4: Fix SEC-12 — SSRF in Link Unfurl 🔥
**File:** `src-tauri/src/commands/unfurl.rs`

**Problem:** `unfurl_link` fetches user-provided URLs (any URL in a compose box) with no private-IP or localhost check. A user could type `http://localhost:8080/secret` and the backend will fetch it, leaking local service data into the link preview.

**Required Fix:**
1. Apply the same private-IP blocklist from B28-1 (SEC-8) to the URL passed to `unfurl_link`.
2. Use the shared `is_private_addr()` function from `security.rs` (create it there if not already done for B28-1).
3. Add a 10-second request timeout.
4. Reject with a clean error message — frontend should show "Cannot preview this URL" rather than a raw error.

### B28-5: Add redb Secondary Indexes 🔴
**Files:** `src-tauri/src/db/mod.rs`, `src-tauri/src/db/vault.rs`, new file `docs/tech_spec/redb-secondary-indexes.md` (read this first — Systems agent creates it)

**Problem:** All 17 tables use `TableDefinition<&str, &str>`. Every query except direct key lookup does a full table scan + JSON deserialize + in-memory filter/sort. At 10,000+ `BytescapeItem` rows this is fast. At 50,000+ it becomes multi-second.

**Wait for:** The Systems agent's `docs/tech_spec/redb-secondary-indexes.md` which defines the exact schema. Then implement:

1. **`ITEMS_BY_SOURCE_TABLE`**: `TableDefinition<(&str, &str), &str>` — composite key `(source, original_id)` → item_id.
   - Write helper: `index_item_by_source(txn, item: &BytescapeItem)` called on every `save_item`.
   - Query helper: `list_items_by_source(source: &str, limit: usize, offset: usize) -> Vec<BytescapeItem>` — uses the index → fetches from ITEMS_TABLE.
2. **`ITEMS_BY_DATE_TABLE`**: `TableDefinition<(u64, &str), &str>` — composite key `(timestamp_micros, item_id)` → item_id.
   - Write helper: `index_item_by_date(txn, item: &BytescapeItem)` called on every `save_item`.
   - Query helper: `list_items_by_date_range(start_micros: u64, end_micros: u64, limit: usize) -> Vec<BytescapeItem>`.
3. **Migration**: On first startup after migration, scan `ITEMS_TABLE` and populate both secondary index tables. Add a `LAST_INDEX_MIGRATION` redb key to track completion (only run once).
4. **Invalidation**: On `delete_item` or `clear_items`, also remove from secondary indexes.
5. Update `DbManager::new()` to open the new tables (add them to the init block).

**Validation:** Query `list_items_by_source("Facebook", 50, 0)` and verify it returns results without a full table scan. Compare timing before/after with 1,000+ test items.

### B28-6: Fix `collab.rs` Blocking DB Calls in Async Context 🔴
**File:** `src-tauri/src/collab.rs`

**Problem:** `collab.rs` uses `blocking_read()`/`blocking_write()` on `redb::Database` from async Tauri command handlers. Under load, this blocks the Tokio runtime thread, potentially causing deadlocks or response timeouts.

**Required Fix:**
1. Change all `blocking_read()` calls to `db.read().await` (which uses `tokio::sync::RwLock`).
2. Change all `blocking_write()` calls to `db.write().await`.
3. The `DbManager` already wraps the database in `Arc<RwLock<Database>>` — use that lock instead of redb's internal locking.
4. If any code path holds the lock across an await point, restructure to drop the lock before awaiting.
5. Verify: `cargo check` passes.

### B28-7: Run `cargo clippy --fix` for 27 Warnings 🟡
**File:** Multiple files across `src-tauri/src/`

**Problem:** 27 cargo warnings (unused imports, dead code, unused variables) obscure real issues during development.

**Required:**
1. Run `cargo clippy --fix --allow-dirty` from `bytescape/src-tauri/` to auto-fix safe warnings.
2. For any warnings that `clippy --fix` can't auto-resolve, fix manually:
   - Remove unused `use` imports
   - Prefix intentionally unused variables with `_`
   - Remove dead code or gate behind `#[cfg(test)]` / `#[allow(dead_code)]` with comment explaining why
3. Verify: `cargo check` produces zero warnings and zero errors.

## Tasks — MEDIUM Priority (only if B28-1 through B28-7 are complete)

### B28-8: Begin `import.rs` Decomposition 🔴
**Files:** `src-tauri/src/commands/import.rs`, new submodules

**Wait for:** The Systems agent's `docs/tech_spec/import-decomposition-plan.md` which maps functions to files. Then:

1. Create the directory structure:
   ```
   src-tauri/src/commands/import/
   ```
2. Move functions according to the plan. At minimum, extract:
   - Facebook parse logic → `import/facebook.rs`
   - Instagram parse logic → `import/instagram.rs`
   - Bluesky feed import → `import/bluesky.rs`
3. Create `import/mod.rs` with shared types and barrel re-exports.
4. Update `commands/mod.rs`: change `pub mod import;` — the barrel in `commands/import/mod.rs` re-exports everything.
5. Update `lib.rs` command registration paths if needed.
6. Run `cargo check` after each file extraction — never move more than one module at a time without verifying compile.
7. Do NOT attempt to finish the entire decomposition in this sprint. Move the three highest-impact sections (Facebook parse, Instagram parse, Bluesky feed import) and leave the rest in `import.rs` with a comment: `// TODO(v29): remaining functions to be extracted to import/{chat,helpers}.rs`.

## Guardrails
- All new commands use `State<'_, AppState>` (NOT `Arc<AppState>`).
- Network requests (SEC-8, SEC-12, SEC-9) use 10-second timeouts via `tokio::time::timeout`.
- Never log JWT tokens, passwords, or private keys.
- Do NOT modify `src/` (React/TypeScript files). That is Frontend/Content scope.
- Verify `cargo check` after every change. Commit only when it passes.
- If the Systems agent's architecture docs are not yet available when you reach B28-5 or B28-8, skip them and proceed to B28-6, then come back.
- Commit with semantic messages: `fix(security): close SEC-8 SSRF in AP inbox`, `feat(db): add ITEMS_BY_SOURCE and ITEMS_BY_DATE secondary indexes`, etc.

## Verification
1. `cargo check` — zero errors, zero warnings
2. `cargo test` — all existing tests pass
3. Each fixed SEC item has at least one test proving the vulnerability is closed
4. Secondary index queries return correct results with timing improvement
5. `collab.rs` no longer uses `blocking_read`/`blocking_write`

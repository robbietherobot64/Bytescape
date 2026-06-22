# Sprint 23: Account Lifecycle (P0)

## Target Scope

Backend + Frontend changes to make account deletion spec-compliant per WDS-4 Scenario 11.1.

## Background

Account deletion exists but is broken and doesn't match the WDS-4 spec:

**Current bugs:**
- Migrations 025 & 026 are NOT applied in the Rust migration runner — `media.user_id` FK lacks ON DELETE CASCADE, meaning `DELETE FROM users` **fails** if the user has media rows
- `posts.reply_parent_id` defaults to RESTRICT — deleting a user whose posts have replies from other users **fails**
- `chat_messages` and `matrix_*` tables have no FK to users — orphaned data after deletion

**Spec gaps:**
- No red/danger warning header
- No "What will NOT be deleted" federation transparency
- No username confirmation input (security issue)
- No data export before deletion
- Delete button always enabled (no confirmation gate)

## Required Changes

### 1. Migration Fixes (Blocker)

**Migration 027:** `bytescape-server/migrations/027_fix_delete_cascades.sql`

```sql
-- Apply pending migrations 025 and 026
-- (custom_profile_fields, media.user_id CASCADE, events.received_by CASCADE)

-- Fix reply_parent_id: SET NULL instead of RESTRICT
ALTER TABLE posts DROP CONSTRAINT IF EXISTS posts_reply_parent_id_fkey;
ALTER TABLE posts ADD CONSTRAINT posts_reply_parent_id_fkey 
  FOREIGN KEY (reply_parent_id) REFERENCES posts(id) ON DELETE SET NULL;

-- Fix import_session_id: SET NULL instead of RESTRICT  
ALTER TABLE posts DROP CONSTRAINT IF EXISTS posts_import_session_id_fkey;
ALTER TABLE posts ADD CONSTRAINT posts_import_session_id_fkey
  FOREIGN KEY (import_session_id) REFERENCES import_sessions(id) ON DELETE SET NULL;
```

**File:** `bytescape-server/src/db/mod.rs` — Add migrations 025, 026, 027 to `run_migrations()`

### 2. Account Deletion Handler Fix

**File:** `bytescape-server/src/api/accounts.rs`

- Before `DELETE FROM users`, nullify `reply_parent_id` on OTHER users' posts that reference the deleting user's posts (defensive, even with SET NULL FK)
- Clean up `chat_messages` rows where user is sender/recipient (no FK to users)
- Clean up `matrix_room_members` where user is a member (no FK to users)
- Return a `DeleteAccountDetail` response listing what was deleted

### 3. Data Export Endpoint

**File:** `bytescape-server/src/api/export.rs` (new)

- `GET /api/account/export` — authenticated endpoint
- Queries all user data tables (see audit below)
- Returns a ZIP file: `bytescape-export-{username}-{date}.zip`
- ZIP contains JSON files per table: `profile.json`, `posts.json`, `media.json`, `follows.json`, `followers.json`, `linked_accounts.json`, `subscriptions.json`, `wall_posts.json`, `forum_topics.json`, `forum_replies.json`, `reactions.json`, `events.json`, `event_rsvps.json`, `exchange_listings.json`, `import_sessions.json`, `cached_posts.json`

**File:** `bytescape-server/src/api/mod.rs` — Register export routes

### 4. Frontend Delete UI Refactor

**File:** `bytescape-frontend/src/screens/AccountsScreen.tsx`

Replace current delete confirmation with spec-compliant layout:

- Red/danger warning header: "Delete your account"
- Subtext: "This action cannot be undone. All your data will be permanently deleted."
- Structured "What will be deleted" list (profile, posts, media, messages, imported data, connections, linked accounts)
- "What will NOT be deleted" section (federated posts on other instances, other people's comments anonymized)
- Username confirmation input — must match `@handle` exactly
- Delete button disabled until username matches, red/danger styled when enabled
- Cancel link prominent and easy
- "Export my data" button that calls `GET /api/account/export`

### 5. Frontend API Update

**File:** `bytescape-frontend/src/utils/api.ts`

- Add `exportAccount()` method that calls `GET /api/account/export` and triggers browser download

## Files to Modify

| File | Changes |
|------|---------|
| `bytescape-server/migrations/027_fix_delete_cascades.sql` | New migration file |
| `bytescape-server/src/db/mod.rs` | Add migrations 025, 026, 027 to runner |
| `bytescape-server/src/api/accounts.rs` | Fix delete handler, add cleanup for non-FK tables |
| `bytescape-server/src/api/export.rs` | New: export endpoint |
| `bytescape-server/src/api/mod.rs` | Register export route |
| `bytescape-frontend/src/screens/AccountsScreen.tsx` | Spec-compliant delete UI |
| `bytescape-frontend/src/utils/api.ts` | Add exportAccount() method |

## Data Export: Tables to Query

| Table | Export As | Notes |
|-------|-----------|-------|
| `users` | `profile.json` | All profile fields except password_hash, encrypted_privkey |
| `posts` | `posts.json` | All user's posts |
| `media` | `media.json` | All user's media (URL references, not blobs) |
| `follows` | `follows.json` | All follows |
| `followers` | `followers.json` | All followers |
| `linked_accounts` | `linked_accounts.json` | All linked accounts (tokens excluded) |
| `subscriptions` | `subscriptions.json` | All subscriptions |
| `wall_posts` | `wall_posts.json` | Wall posts on user's profile |
| `forum_topics` | `forum_topics.json` | User's forum topics |
| `forum_replies` | `forum_replies.json` | User's forum replies |
| `reactions` | `reactions.json` | User's reactions |
| `events` | `events.json` | Events received by user |
| `event_rsvps` | `event_rsvps.json` | User's RSVPs |
| `exchange_listings` | `exchange_listings.json` | User's marketplace listings |
| `import_sessions` | `import_sessions.json` | Import history |
| `cached_posts` | `cached_posts.json` | Cached feed data |
| `chat_messages` | `chat_messages.json` | User's chat messages |

## Verification

1. `cargo build` — clean compile
2. `cargo test` — all tests pass
3. Apply migrations 025, 026, 027 to running database
4. `DELETE FROM users WHERE id = ?` — cascades through all 23 FK tables without error
5. `GET /api/account/export` — returns downloadable ZIP with user data
6. Frontend delete UI matches spec (red header, what will/won't be deleted, username confirm, export button)

## Boundaries

- Do NOT change the existing `POST /api/account/delete` API contract (immediate/grace period params)
- Do NOT add E2EE export (chat messages are exported as plaintext — E2EE keys are not exportable)
- Do NOT modify the grace period/restore flow (it works correctly)
- Do NOT touch the `LoginFlow.tsx` restore flow (it works correctly)

## Post-Sprint Handoff

Update ROADMAP.md:
- Account Lifecycle (P0) — complete
- Note migration fixes applied
- Note data export endpoint available for future import round-trip testing
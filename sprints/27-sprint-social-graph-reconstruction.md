# Sprint 27: Social Graph Reconstruction

**Scenario:** 01 — Explorer's First Import (pages 01.5 + 01.6 backend prerequisite)
**Branch:** `feature/social-graph-reconstruction`

## Background

The core differentiator of Bytescape: import is meaningful because connections are mapped, not just posts displayed. Currently we parse posts and media but do NOT parse contacts/friends from archives or match them against existing Bytescape users.

**Architecture decision:** "Deterministic matching via platform username linking, not fuzzy name search." But user clarified: two-way name matching IS desired when handles aren't available.

**Two-way matching design (per user):**
- When User A imports and has "Kevin Hay" in their friends list, store that contact
- When User B imports and has "Rob Meyer" in their friends list, store that contact
- If User A (Rob Meyer) has Kevin Hay in contacts AND User B (Kevin Hay) has Rob Meyer in contacts → two-way match → notify both
- At first, no matches exist. Once two people with complementary archives upload, they get matched.
- Handle-based matching (Instagram/Threads) is one-way sufficient — if User A follows @dodder14 on Instagram and User B linked @dodder14 as their Instagram account, that's a direct match.

## Contact Data Available

| Platform | Format | File | Fields |
|----------|--------|------|--------|
| Facebook | JSON | `connections/friends/your_friends.json` | `friends_v2[].name`, `timestamp` |
| Facebook | JSON | `connections/followers/who_you've_followed.json` | `following_v3[].name`, `timestamp` |
| Facebook | HTML | `connections/friends/your_friends.html` | 300 `_a6-g` entries: name + date |
| Instagram | JSON | `connections/followers_and_following/followers_1.json` | Array: `string_list_data[].value` (handle), `.href` |
| Instagram | JSON | `connections/followers_and_following/following.json` | `relationships_following[].title`, `string_list_data[].value` |
| Threads | JSON | `threads/followers.json` | `text_post_app_text_post_app_followers[].title`, `.string_list_data[].value` |
| Threads | JSON | `threads/following.json` | `text_post_app_text_post_app_following[].title`, `.string_list_data[].value` |

## Required Changes

### 1. Migration 028: `imported_contacts` table

```sql
CREATE TABLE imported_contacts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    contact_name TEXT NOT NULL,
    contact_handle TEXT,
    contact_platform_url TEXT,
    source TEXT NOT NULL,
    import_session_id UUID REFERENCES import_sessions(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_imported_contacts_user_id ON imported_contacts(user_id);
CREATE INDEX idx_imported_contacts_name ON imported_contacts(contact_name);
CREATE INDEX idx_imported_contacts_handle ON imported_contacts(contact_handle);
```

### 2. Migration 029: `social_graph_matches` table

```sql
CREATE TABLE social_graph_matches (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_a_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    user_b_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    match_type TEXT NOT NULL,
    source TEXT NOT NULL,
    confidence TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    notified BOOLEAN NOT NULL DEFAULT FALSE,
    UNIQUE(user_a_id, user_b_id)
);
CREATE INDEX idx_social_graph_matches_a ON social_graph_matches(user_a_id);
CREATE INDEX idx_social_graph_matches_b ON social_graph_matches(user_b_id);
```

### 3. Contact parser (in `import_facebook.rs` and `import_instagram.rs`)

Parse contacts from the archive during import:

**Facebook JSON:**
- `connections/friends/your_friends.json` → `friends_v2[].name`
- `connections/followers/who_you've_followed.json` → `following_v3[].name`

**Facebook HTML:**
- `connections/friends/your_friends.html` → `_a6-g` entries, extract name from text

**Instagram JSON:**
- `connections/followers_and_following/following.json` → `relationships_following[].title` (name) + `string_list_data[0].value` (handle)
- `connections/followers_and_following/followers_1.json` → array items, `string_list_data[0].value` (handle)

**Threads JSON:**
- `threads/following.json` → `text_post_app_text_post_app_following[].title` + `string_list_data[0].value`
- `threads/followers.json` → `text_post_app_text_post_app_followers[].title` + `string_list_data[0].value`

### 4. Contact storage

After parsing contacts, store them in `imported_contacts` table via the `block_on` async section of the streaming import.

### 5. Matching algorithm

After storing contacts, run matching:

**Handle-based (one-way, certain):**
```sql
-- For each contact with a handle, check if any Bytescape user has that handle in linked_accounts
SELECT u.id, u.display_name, u.username, la.platform
FROM imported_contacts ic
JOIN linked_accounts la ON LOWER(la.platform_handle) = LOWER(ic.contact_handle)
JOIN users u ON u.id = la.user_id
WHERE ic.user_id = $importing_user_id AND ic.contact_handle IS NOT NULL
```

**Name-based (two-way, likely):**
```sql
-- Step 1: Find Bytescape users whose name matches a contact
SELECT u.id, u.display_name, u.username, ic.contact_name
FROM imported_contacts ic
JOIN users u ON (
    LOWER(u.display_name) = LOWER(ic.contact_name)
    OR LOWER(split_part(u.display_name, ' ', 1) || ' ' || split_part(u.display_name, ' ', 2)) = LOWER(ic.contact_name)
)
WHERE ic.user_id = $importing_user_id

-- Step 2: For each matched user, check if THEY have the importing user in THEIR contacts
SELECT 1 FROM imported_contacts 
WHERE user_id = $matched_user_id 
AND LOWER(contact_name) = LOWER($importing_user_display_name)
```

If both directions match → create `social_graph_matches` entry.

### 6. API endpoint: `GET /api/import/:session_id/social-graph`

Returns:
```json
{
  "stats": {
    "total_contacts": 200,
    "matched_count": 47,
    "handle_matched": 12,
    "name_matched": 35
  },
  "matches": [
    {
      "user_id": "uuid",
      "display_name": "Kevin Hay",
      "handle": "@kevinhay@bytescape.social",
      "avatar": null,
      "match_type": "name_match",
      "confidence": "likely",
      "source": "facebook"
    }
  ],
  "unmatched_with_handles": [
    {
      "contact_name": "Samantha Friday",
      "contact_handle": "seahistory",
      "source": "threads"
    }
  ]
}
```

### 7. SSE events during import

After posts are parsed and contacts are stored, send discovery events:
```json
{"type":"social","phase":"mapping_connections","total_contacts":200}
{"type":"social","phase":"connections_mapped","matched":47,"handle_matched":12,"name_matched":35}
{"type":"social","phase":"fediverse_check","friends_on_fediverse":47}
```

## Files to Modify

| File | Changes |
|------|---------|
| `bytescape-server/migrations/028_imported_contacts.sql` | New table |
| `bytescape-server/migrations/029_social_graph_matches.sql` | New table |
| `bytescape-server/src/db/mod.rs` | Add imported_contacts and social_graph_matches modules |
| `bytescape-server/src/api/import_facebook.rs` | Add contact parsing for Facebook JSON + HTML |
| `bytescape-server/src/api/import_instagram.rs` | Add contact parsing for Instagram/Threads JSON |
| `bytescape-server/src/api/import.rs` | Call contact parser after post parsing, run matching, send SSE events |
| `bytescape-server/src/api/mod.rs` | Register new social-graph route |

## Verification

```bash
cd bytescape-server && cargo build && cargo clippy && cargo test
```

Manual test:
1. Import Facebook JSON archive → verify contacts stored in imported_contacts table
2. Import Instagram JSON archive → verify contacts with handles stored
3. Check `GET /api/import/:session_id/social-graph` returns stats and matches
4. Since only one user has imported, matched_count should be 0 (no two-way matches yet)

## Boundaries

- Do NOT build the Import Results UI (01.6) — that's Sprint 28
- Do NOT build the discovery feed UI replacement (01.5) — that's Sprint 29
- Do NOT implement RSS feed detection for unmatched contacts — future sprint
- Do NOT implement push notifications — future sprint
- Focus on backend: parse, store, match, API endpoint

## Post-sprint handoff

Update ROADMAP.md and design log with social graph reconstruction status.
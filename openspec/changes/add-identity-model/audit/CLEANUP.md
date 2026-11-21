# Cascade cleanup — shadow account `lovingisliving` (test only)

Authorized 2026-11-19 by the owner as part of the identity-model amendment workstream
("torn down manually ... as the reference end-state"). TEST DB only — never production.

**Reversibility:** `audit/cleanup-snapshot-*.sql` captures every row about to be deleted
(COPY blocks) plus the full preserved set, taken immediately before the transaction.

## Target

- user id `6b5fc31c-c823-4945-8ede-cdf390e255e8` (`username = lovingisliving`)
- minted actor `https://test.bytescape.social/@lovingisliving`

## Keep — the real, Bluesky-linked account (verify untouched after)

- `users` row itself: only the four minted-AP fields are cleared
  (`ap_actor_id`, `ap_private_key_pem`, `ap_public_key_pem` → NULL, `ap_enabled` → false)
- `linked_accounts` row (`did:plc:qqjfb22jzrhijwsuiqjqntdl` / `lovingisliving.bsky.social`)
- `posting_identities` row (already `identity_type='linked'`)
- `appview_did_handle`, `pds_did_reidentify`, `pds_accounts`, `archive_identities`,
  `chat_profiles` — real-identity linkage
- `retired_ap_actors` registry row — **kept as tombstone** (`ap/retire.rs::drain_once`
  stamps `drained_at` and keeps the row forever so the actor id serves a Tombstone)
- account-level side data owned by the human, not the minted actor:
  `reactions` (24), `refresh_tokens` (547), `follow_requests` (14),
  `subscriptions` (239), `ap_inbox_rejections`, blue-sky import rows

## Delete — residue of the minted AP actor / QA signup

```sql
BEGIN;
UPDATE users SET ap_actor_id = NULL, ap_private_key_pem = NULL,
                 ap_public_key_pem = NULL, ap_enabled = false
WHERE id = '6b5fc31c-c823-4945-8ede-cdf390e255e8';

DELETE FROM ap_delivery_queue
WHERE activity_id IN (SELECT id FROM ap_activities
                      WHERE actor_id = 'https://test.bytescape.social/@lovingisliving'
                         OR object_id ILIKE '%lovingisliving%');

DELETE FROM ap_activities
WHERE actor_id = 'https://test.bytescape.social/@lovingisliving'
   OR object_id ILIKE '%lovingisliving%';

DELETE FROM follows
WHERE follower_id = '6b5fc31c-c823-4945-8ede-cdf390e255e8'
   OR followed_actor ILIKE '%lovingisliving%';

COMMIT;
```

Pre-cleanup counts (2026-11-20, sweep): `ap_activities` 7 authored + 19 object-id matches,
`ap_delivery_queue` 4, `follows` 240 follower + 3 followed-actor.

## Verify after

```sql
SELECT ap_actor_id, ap_enabled FROM users WHERE id = '6b5fc31c-...';   -- NULL, false
SELECT count(*) FROM ap_activities
 WHERE actor_id = 'https://test.bytescape.social/@lovingisliving';     -- 0
SELECT count(*) FROM linked_accounts
 WHERE user_id = '6b5fc31c-...';                                       -- 1 (unchanged)
SELECT count(*) FROM retired_ap_actors
 WHERE user_id = '6b5fc31c-...';                                       -- 1 (tombstone kept)
```

App-level: `GET /@lovingisliving` still serves the profile and
`GET /.well-known/atproto-did` still resolves the real `did:plc`.

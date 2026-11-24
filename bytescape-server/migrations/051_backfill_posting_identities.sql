BEGIN;
-- Serialize against concurrent user-table writes: the SELECT below must not
-- see a user row that a parallel DELETE (e.g. a test fixture cleanup) removes
-- between our snapshot and the FK check, or the INSERT fails with 23503.
-- SHARE blocks DELETE/INSERT/UPDATE on users until COMMIT while leaving
-- readers (and the rest of the boot batch) unaffected; lock ordering follows
-- the FK cascade direction (users first), so it cannot deadlock.
LOCK TABLE users IN SHARE MODE;
-- Identity-matrix gate (owner ruling; companion to migration 117): a Bluesky
-- signup's ONE AT identity is its linked did:plc, so a user who is
-- Bluesky-linked AND has NO pds_accounts row backing a native identity must
-- NOT receive a native bytescape row. The ungated SELECT planted ghost
-- {atproto, bytescape, NULL} rows on the boot after every Bluesky signup —
-- no pds row backs them, so the composer defaulted to a dead native target.
-- Match pds_accounts by handle: this runs before migration 052 adds
-- pds_accounts.user_id (handle stores the bare username, see
-- pds::account::PdsAccount::mint).
INSERT INTO posting_identities (user_id, protocol, identity_type)
SELECT u.id, 'atproto', 'bytescape'
FROM users u
WHERE u.deleted_at IS NULL
  AND NOT (
        EXISTS (
            SELECT 1 FROM linked_accounts la
            WHERE la.user_id = u.id AND la.provider = 'bluesky'
        )
    AND NOT EXISTS (
            SELECT 1 FROM pds_accounts p
            WHERE p.handle = u.username
        )
  )
ON CONFLICT DO NOTHING;
COMMIT;

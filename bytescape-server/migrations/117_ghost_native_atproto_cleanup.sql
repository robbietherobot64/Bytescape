-- =============================================================================
-- Migration 117: remove ghost native AT identities from Bluesky signups.
--
-- Owner's ruled identity matrix:
--   bluesky signup  -> linked AT + native AP actor, NO native AT identity.
--   email signup    -> native AT + native AP.
--   mastodon signup -> home AT (no mint) — unchanged here.
--   native AT switch -> manual only (POST /api/settings/posting-identity).
--
-- Ghost row = {protocol='atproto', identity_type='bytescape',
-- linked_account_id IS NULL} on a user with NO pds_accounts row (nothing
-- backs the native identity) who IS Bluesky-linked (their one AT identity is
-- the linked did:plc). Migration 051's ungated backfill planted these on the
-- boot after every Bluesky signup; 051 is now gated, this deletes rows
-- already planted (e.g. prod owner account 47f65e2f — rides the next prod
-- boot, no manual DB write). Every predicate clause is required: a backed
-- email row (pds row present), an email-then-Bluesky row (pds row present)
-- and any non-Bluesky user's manual native row all survive. Idempotent:
-- run_migrations re-runs the whole set on every boot.
-- =============================================================================

BEGIN;
DELETE FROM posting_identities pi
WHERE pi.protocol = 'atproto'
  AND pi.identity_type = 'bytescape'
  AND pi.linked_account_id IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM pds_accounts p WHERE p.user_id = pi.user_id
  )
  AND EXISTS (
      SELECT 1 FROM linked_accounts la
      WHERE la.user_id = pi.user_id AND la.provider = 'bluesky'
  );
COMMIT;

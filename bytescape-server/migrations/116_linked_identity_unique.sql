-- =============================================================================
-- Migration 116: one Bytescape account per external identity (global half).
--
-- Owner's ruled model:
--   Rule 1 (per account): at most ONE linked Bluesky + ONE linked Mastodon.
--       Enforced in api::accounts::ensure_one_per_network + UNIQUE(user_id,
--       provider, external_id) from migration 002.
--   Rule 2 (per identity, global): a (provider, external_id) identity links
--       to AT MOST ONE Bytescape account at any time. Enforced HERE.
--
-- Provenance: prod audited read-only before this ships — zero (provider,
-- external_id) duplicates — and both cleanup statements are no-ops there.
-- Duplicate rows exist only in long-lived local/test databases (stale test
-- fixtures, e.g. did:plc:testsky), so the cleanup keeps the FIRST link per
-- identity (created_at, id) and drops later duplicates before the index can
-- be built. Idempotent: run_migrations re-runs the whole set on every boot.
-- =============================================================================

-- 1) Detach posting identities referencing a duplicate loser link so the
--    ON DELETE RESTRICT FK (migration 050) does not block the cleanup.
UPDATE posting_identities
SET linked_account_id = NULL
WHERE linked_account_id IN (
    SELECT id
    FROM (
        SELECT id,
               ROW_NUMBER() OVER (
                   PARTITION BY provider, external_id
                   ORDER BY created_at, id
               ) AS rn
        FROM linked_accounts
    ) ranked
    WHERE rn > 1
);

-- 2) Drop the duplicate links (first link per identity keeps ownership).
DELETE FROM linked_accounts
WHERE id IN (
    SELECT id
    FROM (
        SELECT id,
               ROW_NUMBER() OVER (
                   PARTITION BY provider, external_id
                   ORDER BY created_at, id
               ) AS rn
        FROM linked_accounts
    ) ranked
    WHERE rn > 1
);

-- 3) The uniqueness guarantee itself.
CREATE UNIQUE INDEX IF NOT EXISTS uq_linked_accounts_provider_external_id
    ON linked_accounts (provider, external_id);

-- Migration 091: did:web -> did:plc re-identity claim registry.
--
-- Backs the one-shot gated runner `pds::reidentify::supersede_did_web`
-- (REIDENTIFY_DID_WEB, same posture as RETIRE_MASTODON_MINTED_ACTORS): every
-- pre-realignment minted `did:web` AT identity is re-identified onto a per-user
-- `did:plc`, because a `did:web` identity is invisible to the real Atmosphere
-- (the AppView drops its events — bluesky-social/atproto#4379) and both
-- production bridges ship per-user `did:plc`.
--
-- One row per superseded identity. `new_did` + `signing_key_private` are
-- written the moment the public PLC mint succeeds and are REUSED on a retry:
-- the mint is an irreversible write to the public directory, so a deploy
-- restart mid-migration must resume with the same identity rather than burn a
-- second one. The key copy lives only until the migration finalizes (same
-- shape as retired_ap_actors' drain-window key material); afterwards the key
-- lives only on the re-identified `pds_accounts` row. `user_id` is audit-only,
-- deliberately without a foreign key (same as retired_ap_actors).
CREATE TABLE IF NOT EXISTS pds_did_reidentify (
    old_did             text PRIMARY KEY,
    new_did             text,
    signing_key_private bytea,
    user_id             uuid,
    username            text NOT NULL DEFAULT '',
    state               text NOT NULL DEFAULT 'pending',  -- pending | applying | done
    started_at          timestamp with time zone,
    finished_at         timestamp with time zone,
    created_at          timestamp with time zone NOT NULL DEFAULT now()
);

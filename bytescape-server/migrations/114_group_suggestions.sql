-- migration name: group_suggestions (interest-based community suggestions cache)
-- purpose: GET /api/groups/suggested searches the known Lemmy/PieFed hosts of
--   the `ap_sources` registry for the viewer's interest terms. That fan-out
--   is remote and slow, so each term's normalized hit list is cached here.
--   Rows are per-TERM (one row per search term): a slow or failing host can
--   never poison another term's cache entry. The cache stores remote hits
--   only — per-user filtering (already-followed exclusion, response cap)
--   happens at request time over these rows.
--
-- Rebuildable: IF NOT EXISTS; re-running is a no-op.

CREATE TABLE IF NOT EXISTS group_suggestion_cache (
    term        TEXT PRIMARY KEY,
    payload     JSONB NOT NULL,
    computed_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
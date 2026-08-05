-- Migration 002: PDS Infrastructure
-- Creates: pds_accounts, pds_ipld_blocks, pds_repo_roots, pds_firehose_seq,
--          pds_indexed_records, pds_consumer_offset
-- These tables implement the AT Protocol Personal Data Server.

-- ============================================================================
-- pds_accounts: Links Bytescape users to their AT Protocol identity.
-- Only Bytescape-hosted users have a row here. Bluesky-hosted users
-- have their identity in appview_did_handle only.
-- ============================================================================
CREATE TABLE IF NOT EXISTS pds_accounts (
    did                   TEXT PRIMARY KEY,          -- 'did:web:alice.bytescape.social'
    handle                TEXT UNIQUE NOT NULL,      -- 'alice'
    user_id               UUID UNIQUE NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    signing_key_private   BYTEA NOT NULL,             -- secp256k1 private key (raw bytes)
    signing_key_public    TEXT NOT NULL,              -- multikey-encoded (z-prefixed base58btc)
    status                TEXT NOT NULL DEFAULT 'active',  -- 'active'|'takendown'|'suspended'|'deleted'|'deactivated'
    created_at            TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at            TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- ============================================================================
-- pds_ipld_blocks: Content-addressed block store for MST nodes, commit
-- objects, and records. Blocks are immutable (CID = hash of data).
-- ============================================================================
CREATE TABLE IF NOT EXISTS pds_ipld_blocks (
    cid          TEXT PRIMARY KEY,              -- CIDv1, dag-cbor codec (0x71), SHA-256
    did          TEXT NOT NULL,
    data         BYTEA NOT NULL,                  -- raw block bytes (CBOR-encoded)
    rev          TEXT NOT NULL,                   -- TID revision when written
    created_at   TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_pds_ipld_blocks_did ON pds_ipld_blocks(did);

-- ============================================================================
-- pds_repo_roots: One row per DID — tracks the current repo state.
-- root_cid = CID of the signed commit object.
-- data_cid = CID of the MST root (commit.data field) — needed for
--   firehose verification (operation inversion).
-- ============================================================================
CREATE TABLE IF NOT EXISTS pds_repo_roots (
    did          TEXT PRIMARY KEY,
    root_cid     TEXT NOT NULL,                   -- CID of current signed commit
    data_cid     TEXT NOT NULL,                   -- CID of MST root (commit.data)
    rev          TEXT NOT NULL,                   -- current revision (TID)
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- ============================================================================
-- pds_firehose_seq: Firehose event log. Every PDS commit writes a row.
-- External ATProto relays subscribe to this via WebSocket (subscribeRepos).
-- `since` and `prev_data_cid` are needed for chain verification
--   (operation inversion per AT Protocol sync spec).
-- ============================================================================
CREATE TABLE IF NOT EXISTS pds_firehose_seq (
    seq             BIGSERIAL PRIMARY KEY,
    did             TEXT NOT NULL,
    commit_cid      TEXT NOT NULL,
    rev             TEXT NOT NULL,
    since           TEXT,                          -- previous rev (null for first commit)
    prev_data_cid   TEXT,                          -- previous MST root CID (for inversion)
    ops             JSONB NOT NULL,                -- [{path, action, cid}]
    blocks          BYTEA NOT NULL,                -- CAR slice (diff blocks)
    time            TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_pds_firehose_seq_did ON pds_firehose_seq(did);

-- ============================================================================
-- pds_indexed_records: Generic index of all PDS records.
-- Populated by the firehose consumer. Also used for read-after-write
-- fast-path (handler inserts directly after PDS write).
-- ============================================================================
CREATE TABLE IF NOT EXISTS pds_indexed_records (
    id            BIGSERIAL PRIMARY KEY,
    did           TEXT NOT NULL,
    collection    TEXT NOT NULL,                   -- NSID (e.g., 'app.bsky.feed.post')
    rkey          TEXT NOT NULL,                   -- record key (TID or other)
    cid           TEXT NOT NULL,
    value_json    JSONB NOT NULL,                  -- record content (CBOR → JSON)
    rev           TEXT NOT NULL,
    indexed_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(did, collection, rkey)
);

CREATE INDEX IF NOT EXISTS idx_pds_indexed_records_did_collection
    ON pds_indexed_records(did, collection);
CREATE INDEX IF NOT EXISTS idx_pds_indexed_records_collection
    ON pds_indexed_records(collection);

-- ============================================================================
-- pds_consumer_offset: Single-row table tracking firehose consumer progress.
-- ============================================================================
CREATE TABLE IF NOT EXISTS pds_consumer_offset (
    id           INT PRIMARY KEY DEFAULT 1,
    last_seq     BIGINT NOT NULL,
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT single_row CHECK (id = 1)
);
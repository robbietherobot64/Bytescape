-- Migration 008: Group Chat
-- Creates: spaces, space_members, rooms, room_messages
-- Indexes space.bytescape.* records (replicating Roomy's space.roomy.* structure).
-- Data model: Space → Room → Thread → Message

-- ============================================================================
-- spaces: Top-level chat spaces.
-- From space.bytescape.space records.
-- ============================================================================
CREATE TABLE IF NOT EXISTS spaces (
    uri           TEXT PRIMARY KEY,               -- AT URI
    cid           TEXT NOT NULL,
    author_did    TEXT NOT NULL,                  -- creator
    name          TEXT NOT NULL,
    description   TEXT,
    handle        TEXT,                           -- human-readable handle
    member_count  INT NOT NULL DEFAULT 0,
    created_at    TIMESTAMPTZ NOT NULL,
    indexed_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- ============================================================================
-- space_members: Space membership.
-- From space.bytescape.member records.
-- ============================================================================
CREATE TABLE IF NOT EXISTS space_members (
    uri           TEXT PRIMARY KEY,               -- AT URI
    space_uri     TEXT NOT NULL,                  -- FK conceptually to spaces.uri
    member_did    TEXT NOT NULL,
    role          TEXT NOT NULL DEFAULT 'member', -- 'owner' | 'admin' | 'member'
    joined_at     TIMESTAMPTZ NOT NULL,
    UNIQUE(space_uri, member_did)
);

CREATE INDEX IF NOT EXISTS idx_space_members_space_uri ON space_members(space_uri);
CREATE INDEX IF NOT EXISTS idx_space_members_member_did ON space_members(member_did);

-- ============================================================================
-- rooms: Channels within spaces.
-- From space.bytescape.room records.
-- ============================================================================
CREATE TABLE IF NOT EXISTS rooms (
    uri           TEXT PRIMARY KEY,               -- AT URI
    cid           TEXT NOT NULL,
    space_uri     TEXT NOT NULL,                  -- FK conceptually to spaces.uri
    author_did    TEXT NOT NULL,                  -- creator
    name          TEXT NOT NULL,
    description   TEXT,
    created_at    TIMESTAMPTZ NOT NULL,
    indexed_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_rooms_space_uri ON rooms(space_uri);

-- ============================================================================
-- room_messages: Messages within rooms.
-- From space.bytescape.message records.
-- reply_to enables threaded conversations.
-- ============================================================================
CREATE TABLE IF NOT EXISTS room_messages (
    uri           TEXT PRIMARY KEY,               -- AT URI
    cid           TEXT NOT NULL,
    room_uri      TEXT NOT NULL,                  -- FK conceptually to rooms.uri
    author_did    TEXT NOT NULL,
    content       TEXT NOT NULL,
    reply_to      TEXT,                           -- URI of parent message (thread)
    created_at    TIMESTAMPTZ NOT NULL,
    indexed_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_room_messages_room_uri_created
    ON room_messages(room_uri, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_room_messages_reply_to ON room_messages(reply_to);
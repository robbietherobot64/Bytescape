-- Migration 006: Events
-- Creates: events, event_rsvps
-- Events use community.lexicon.calendar.event (interoperable with atmo.rsvp).
-- RSVPs use community.lexicon.calendar.rsvp.

-- ============================================================================
-- events: Calendar events.
-- From community.lexicon.calendar.event records.
-- ============================================================================
CREATE TABLE IF NOT EXISTS events (
    uri           TEXT PRIMARY KEY,               -- AT URI
    cid           TEXT NOT NULL,
    author_did    TEXT NOT NULL,
    title         TEXT NOT NULL,
    description   TEXT,
    start_time    TIMESTAMPTZ NOT NULL,
    end_time      TIMESTAMPTZ,
    location      JSONB,                          -- {name, address, lat, lng}
    image_url     TEXT,
    created_at    TIMESTAMPTZ NOT NULL,
    indexed_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_events_start_time ON events(start_time);
CREATE INDEX IF NOT EXISTS idx_events_author_did ON events(author_did);

-- ============================================================================
-- event_rsvps: Event RSVPs.
-- From community.lexicon.calendar.rsvp records.
-- ============================================================================
CREATE TABLE IF NOT EXISTS event_rsvps (
    uri           TEXT PRIMARY KEY,               -- AT URI
    cid           TEXT NOT NULL,
    actor_did     TEXT NOT NULL,
    event_uri     TEXT NOT NULL,                  -- FK conceptually to events.uri
    status        TEXT NOT NULL,                  -- 'going' | 'interested' | 'not_going'
    created_at    TIMESTAMPTZ NOT NULL,
    indexed_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(actor_did, event_uri)
);

CREATE INDEX IF NOT EXISTS idx_event_rsvps_event_uri ON event_rsvps(event_uri);
CREATE INDEX IF NOT EXISTS idx_event_rsvps_actor_did ON event_rsvps(actor_did);
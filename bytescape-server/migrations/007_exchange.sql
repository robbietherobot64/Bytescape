-- Migration 007: Marketplace
-- Creates: exchange_listings
-- From com.bytescape.exchange.listing records.

CREATE TABLE IF NOT EXISTS exchange_listings (
    uri           TEXT PRIMARY KEY,               -- AT URI
    cid           TEXT NOT NULL,
    author_did    TEXT NOT NULL,
    title         TEXT NOT NULL,
    description   TEXT,
    price         TEXT,                           -- free-form (e.g., "$50", "trade", "free")
    category      TEXT,
    image_urls    TEXT[],
    status        TEXT NOT NULL DEFAULT 'active', -- 'active' | 'sold' | 'expired'
    view_count    INT NOT NULL DEFAULT 0,
    created_at    TIMESTAMPTZ NOT NULL,
    indexed_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_exchange_listings_author_did
    ON exchange_listings(author_did, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_exchange_listings_status
    ON exchange_listings(status);
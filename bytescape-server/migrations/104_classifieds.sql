-- Classifieds foundation: category/fee config, derived listing index, private
-- favorites, unpaid drafts, and the posting-fee ledger.
--
-- Records live in the author's AT repo (`com.bytescape.exchange.listing`);
-- every table here is derived/local state and must be reconstructible except
-- favorites, drafts and payments (which are Bytescape-owned).

CREATE TABLE IF NOT EXISTS classified_categories (
    rkey            TEXT PRIMARY KEY,
    label           TEXT NOT NULL,
    sort_order      INT NOT NULL DEFAULT 0,
    is_active       BOOLEAN NOT NULL DEFAULT TRUE,
    requires_fee    BOOLEAN NOT NULL DEFAULT FALSE,
    fee_cents       INT NOT NULL DEFAULT 0,
    currency        TEXT NOT NULL DEFAULT 'USD',
    price_allowed   BOOLEAN NOT NULL DEFAULT FALSE,
    allows_offer    BOOLEAN NOT NULL DEFAULT TRUE,
    allows_request  BOOLEAN NOT NULL DEFAULT TRUE,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

INSERT INTO classified_categories
    (rkey, label, sort_order, requires_fee, fee_cents, price_allowed, allows_offer, allows_request)
VALUES
    ('for-sale',  'For Sale',  10, TRUE,  500, TRUE,  TRUE,  TRUE),
    ('free',      'Free',      20, FALSE,   0, FALSE, TRUE,  TRUE),
    ('housing',   'Housing',   30, TRUE,  500, TRUE,  TRUE,  TRUE),
    ('jobs',      'Jobs',      40, TRUE,  500, FALSE, TRUE,  TRUE),
    ('gigs',      'Gigs',      50, TRUE,  500, FALSE, TRUE,  TRUE),
    ('services',  'Services',  60, TRUE,  500, TRUE,  TRUE,  TRUE),
    ('community', 'Community', 70, FALSE,   0, FALSE, TRUE,  TRUE),
    ('musicians', 'Musicians', 80, FALSE,   0, FALSE, TRUE,  TRUE),
    ('iso',       'ISO (In Search Of)', 90, FALSE, 0, FALSE, FALSE, TRUE)
ON CONFLICT (rkey) DO NOTHING;

CREATE TABLE IF NOT EXISTS classified_listings (
    uri               TEXT PRIMARY KEY,          -- at://did/collection/rkey or AP object id
    cid               TEXT NOT NULL DEFAULT '',
    author_did        TEXT NOT NULL,
    author_handle     TEXT,
    category          TEXT NOT NULL,
    intent            TEXT NOT NULL,             -- offer | request
    title             TEXT NOT NULL,
    description       TEXT,
    price_text        TEXT,
    currency          TEXT,
    status            TEXT NOT NULL DEFAULT 'active', -- active|sold|withdrawn|expired
    source            TEXT NOT NULL DEFAULT 'bytescape',
    source_record     TEXT,
    lat               DOUBLE PRECISION,
    lng               DOUBLE PRECISION,
    geohash           TEXT,
    location_text     TEXT,
    tags              TEXT[] NOT NULL DEFAULT '{}',
    has_images        BOOLEAN NOT NULL DEFAULT FALSE,
    view_count        INT NOT NULL DEFAULT 0,
    record_created_at TIMESTAMPTZ,
    expires_at        TIMESTAMPTZ,
    indexed_at        TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_classified_listings_browse
    ON classified_listings (status, category, record_created_at DESC);
CREATE INDEX IF NOT EXISTS idx_classified_listings_author
    ON classified_listings (author_did);
CREATE INDEX IF NOT EXISTS idx_classified_listings_expiry
    ON classified_listings (expires_at);
CREATE INDEX IF NOT EXISTS idx_classified_listings_tags
    ON classified_listings USING GIN (tags);
CREATE INDEX IF NOT EXISTS idx_classified_listings_geo
    ON classified_listings (lat, lng);

CREATE TABLE IF NOT EXISTS classified_favorites (
    user_id      UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    listing_uri  TEXT NOT NULL,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, listing_uri)
);

CREATE TABLE IF NOT EXISTS classified_drafts (
    id          UUID PRIMARY KEY,
    user_id     UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    payload     JSONB NOT NULL,
    category    TEXT NOT NULL,
    status      TEXT NOT NULL DEFAULT 'draft', -- draft|pending_payment|publish_failed|published|cancelled
    expires_at  TIMESTAMPTZ NOT NULL DEFAULT (now() + INTERVAL '7 days'),
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_classified_drafts_user ON classified_drafts (user_id);
CREATE INDEX IF NOT EXISTS idx_classified_drafts_expiry ON classified_drafts (expires_at);

CREATE TABLE IF NOT EXISTS classified_payments (
    id                 UUID PRIMARY KEY,
    draft_id           UUID REFERENCES classified_drafts(id) ON DELETE SET NULL,
    user_id            UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    provider           TEXT NOT NULL DEFAULT 'stripe',
    provider_event_id  TEXT UNIQUE,
    session_id         TEXT,
    payment_intent     TEXT,
    amount_cents       INT NOT NULL,
    currency           TEXT NOT NULL,
    tax_cents          INT NOT NULL DEFAULT 0,
    status             TEXT NOT NULL DEFAULT 'pending', -- pending|paid|refunded|failed|abandoned|disputed
    receipt_url        TEXT,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at         TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_classified_payments_user ON classified_payments (user_id);
CREATE INDEX IF NOT EXISTS idx_classified_payments_draft ON classified_payments (draft_id);

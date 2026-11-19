-- Derived interest topics for interest-weighted classifieds ordering.
-- Populated from title/description/category/tags at index time; not authored.
ALTER TABLE classified_listings
    ADD COLUMN IF NOT EXISTS topics TEXT[] NOT NULL DEFAULT '{}';

CREATE INDEX IF NOT EXISTS idx_classified_listings_topics
    ON classified_listings USING GIN (topics);

CREATE INDEX IF NOT EXISTS idx_classified_listings_needs_handle
    ON classified_listings (author_did)
    WHERE author_handle IS NULL;

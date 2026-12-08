-- Author self-labels on listings. The record carries the AT self-label union;
-- the index keeps the flattened vocabulary plus a boolean so browse can honor
-- the viewer's NSFW preference without parsing JSON per row.
ALTER TABLE classified_listings
    ADD COLUMN IF NOT EXISTS labels TEXT[] NOT NULL DEFAULT '{}';
ALTER TABLE classified_listings
    ADD COLUMN IF NOT EXISTS nsfw BOOLEAN NOT NULL DEFAULT FALSE;

CREATE INDEX IF NOT EXISTS idx_classified_listings_nsfw
    ON classified_listings (nsfw);

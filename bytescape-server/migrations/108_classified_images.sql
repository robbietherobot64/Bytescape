-- Listing images on the derived index.
--   image_urls: direct URLs (Bytescape media uploads, ActivityPub attachments)
--   image_cids: AT blob CIDs (served through /api/classifieds/image)
ALTER TABLE classified_listings
    ADD COLUMN IF NOT EXISTS image_urls TEXT[] NOT NULL DEFAULT '{}';
ALTER TABLE classified_listings
    ADD COLUMN IF NOT EXISTS image_cids TEXT[] NOT NULL DEFAULT '{}';

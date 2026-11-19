-- Listing comment threads (owner scope: "comment on postings for further
-- details"). App-DB state like event_comments — NOT an AT Protocol record and
-- not federated for now; federation of comments may follow when outbound
-- federation (tasks 4.x) lands. The thread dies with its listing (FK) and a
-- comment dies with its author's account (FK) — mirrors the classifieds purge
-- semantics. Soft-delete keeps moderation removals auditable.
CREATE TABLE IF NOT EXISTS classified_comments (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    listing_uri   TEXT NOT NULL REFERENCES classified_listings(uri) ON DELETE CASCADE,
    user_id       UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    author_did    TEXT NOT NULL,
    author_handle TEXT,
    body          TEXT NOT NULL,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at    TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_classified_comments_listing
    ON classified_comments (listing_uri, created_at);
CREATE INDEX IF NOT EXISTS idx_classified_comments_author
    ON classified_comments (author_did);
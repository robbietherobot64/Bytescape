-- Record-label store for non-post subjects (issues #8/#101).
--
-- appview_posts.labels can only hold labels of app.bsky.feed.post rows, so
-- the label firehose consumer had to drop every other subject and a story
-- or status record (app.bsky.actor.status/self, appview_stories URIs) could
-- never carry a stored label. This table keeps those subjects' labels by
-- URI with the same union/negate semantics as appview_posts.labels; the
-- stories NSFW gate reads it. Only non-post subjects land here.
CREATE TABLE IF NOT EXISTS appview_record_labels (
    uri TEXT PRIMARY KEY,
    labels JSONB NOT NULL DEFAULT '[]'::jsonb,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

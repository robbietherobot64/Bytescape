-- Remote Dislike tallies (inbox dispatch Count::Dislike) update both keyed
-- copies of a post like every other interaction count, so appview_stories
-- needs the 👎 column appview_posts already has (migration 097).
ALTER TABLE appview_stories
    ADD COLUMN IF NOT EXISTS downvote_count BIGINT NOT NULL DEFAULT 0;

-- Feed/stories request-path lookup on appview_post_tags.uri (issue #14 round 2):
-- the stories video rail and interest-tag EXISTS checks filter on uri with no
-- index, scanning the full tag table on every rail/explorer load. Additive,
-- follows the 103_feed_cold_path_idx.sql CREATE INDEX IF NOT EXISTS pattern.
CREATE INDEX IF NOT EXISTS appview_post_tags_uri_idx ON appview_post_tags (uri);

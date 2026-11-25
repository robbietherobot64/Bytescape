-- Interest-feed precision fix (owner request 2026-11-24): a single bare
-- mention of an ambiguous keyword ("I am not really in that camp, though")
-- was enough for a post to join a topic feed. The keyword rule now requires
-- occurrences:
--   * bare (non-hashtag) single-word keyword: >= 2 whole-word occurrences
--     (the post clearly talks about the term, not a one-off idiom);
--   * bare multi-word keyword (phrase): >= 1 (phrases are specific);
--   * a `#keyword` hashtag occurrence never counts toward the threshold —
--     explicit hashtags always qualify through the literal `#tag` rows the
--     hashtag extractor writes unconditionally below (and join via the plain
--     keyword keys in `topic_terms`), so a lone `#camp` post still joins.
-- Replaces migration 068's definition (same function, idempotent). Every
-- write surface applies the same rule: this trigger for new posts, and
-- `repair_kw_rows` (marker `kw_rows_repaired`, checked at startup) for the 7-day
-- window readers query — the repair marker is the rule-versioned value
-- `KW_RULE_VERSION + "|" + regex` (`v118|…`), so BOTH a vocabulary edit and
-- a threshold-rule change alone (this migration: the regex text is
-- unchanged) mismatch the stored marker and self-score the visible window on
-- the next boot.
CREATE OR REPLACE FUNCTION appview_posts_extract_tags() RETURNS trigger AS $$
DECLARE kw_re text;
BEGIN
    IF NEW.text IS NOT NULL AND NEW.text LIKE '%#%' THEN
        INSERT INTO appview_post_tags (tag, uri, created_at)
        SELECT DISTINCT lower(m[1]), NEW.uri, NEW.created_at
        FROM regexp_matches(NEW.text, '#([A-Za-z0-9_]+)', 'g') AS m
        ON CONFLICT DO NOTHING;
    END IF;
    -- Topic-keyword matches (tag = 'kw:<term>') for the generated feeds,
    -- thresholded: group by term over ALL whole-word matches (group 2 — the
    -- regex's group 1 is the leading boundary; a '#' boundary marks a
    -- hashtag occurrence, which is hashtag extraction's job and never
    -- counts toward the threshold), and write the row only when the term's
    -- bare count meets its threshold — 2 for single words, 1 for multi-word
    -- phrases. NEW.uri/NEW.created_at sit in the FROM subquery so the outer
    -- GROUP BY stays on grouped columns (plpgsql record fields cannot land
    -- in a GROUP BY clause).
    IF NEW.text IS NOT NULL THEN
        SELECT value INTO kw_re FROM appview_feed_settings WHERE key = 'kw_regex';
        IF kw_re IS NOT NULL THEN
            INSERT INTO appview_post_tags (tag, uri, created_at)
            SELECT 'kw:' || lower(m[2]), v.uri, v.created_at
            FROM (SELECT NEW.uri AS uri, NEW.created_at AS created_at, NEW.text AS text) v,
                 LATERAL regexp_matches(v.text, kw_re, 'gi') AS m
            WHERE m[1] NOT LIKE '#%'
            GROUP BY lower(m[2]), v.uri, v.created_at
            HAVING count(*) >= CASE WHEN lower(m[2]) LIKE '% %' THEN 1 ELSE 2 END
            ON CONFLICT DO NOTHING;
        END IF;
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS appview_posts_tags ON appview_posts;
CREATE TRIGGER appview_posts_tags
    AFTER INSERT OR UPDATE OF text ON appview_posts
    FOR EACH ROW EXECUTE FUNCTION appview_posts_extract_tags();

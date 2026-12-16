-- Topic-hashtag confidence admission rule (owner work order 2026-12-15).
--
-- Single source of truth for which posts carrying a topic hashtag are
-- admitted to that topic's feed. Feed read sites must gate on
-- appview_topic_admitted(uri, tag); they never re-derive the rule themselves.
--
-- The vocabulary tables (topic_key_terms, appview_nsfw_tags,
-- appview_adult_domains) are seeded at boot by sync_topic_terms in
-- src/api/feedgen.rs; the Rust constants there are authoritative and this
-- schema only stores what Rust published. appview_backfill_topic_admits()
-- is the documented recompute after R(T) edits or topic additions.
--
-- Rule, per post P and topic T (T = any tag of a TopicDef):
--   (0) P carries at least one stored tag row equal to a topic tag of T
--       (a non-kw: tag matching a kind 'key' kterm of T). A keyword claim
--       (kw: row) alone never admits;
--   (a) P carries T's topic tag alone -> admit (unless NSFW);
--   (b) P carries T's topic tag plus only tags from R(T) and T's
--       key/keyword terms -> admit;
--   (c) P carries T's topic tag plus a hashtag that is a kind 'key' term
--       of a DIFFERENT topic -> reject (issue #103 cross-topic-key-only
--       loosening), unless the hashtag is also a key/keyword/related term
--       of T itself: an own term must never self-reject — shared keys
--       (e.g. `coldwave`, key of both post-punk and darkwave) and own
--       related tags that are another topic's key (e.g. `hiking`, in
--       R(camping) and key of topic hiking) both honor rule (b). Other
--       non-kw: hashtags (unrelated co-tags, tags outside R(T)) never
--       reject: non-key spam co-tags are gated by the NSFW vocabulary
--       and burst gates instead.
-- Exclusion set for (c) = topic_key_terms kind 'key' rows of topics other
-- than T, minus tags that are also any-kind (key/keyword/related) rows of
-- T itself (kterm is the claim form: bare keyword for 'keyword' rows, raw
-- lowercase tag otherwise).
-- Claim matching (rule 1) = literal tag match accepts kind = 'key' only;
-- a bare keyword claim ('keyword') alone never admits (DECISIONS.md:476).
-- kw:-prefixed tags are claim
-- rows but never "other" hashtags for rule (c).
-- NSFW-failing posts get NO post_topic_admits rows at all (no flag column);
-- recompute maintains the rows, so table rows and FKs are intentionally
-- absent.
--
-- Trigger ordering note: appview_posts_admits_row fires before 064's tag
-- extractor (row triggers fire alphabetically), so its recompute sees the
-- pre-extraction tag set. That is sound: every appview_post_tags write —
-- including the extractor's — fires the statement-level
-- appview_post_tags_admits_{ins,upd,del} recompute for that uri, so the posts row trigger
-- only covers labels/embeds/text edits where tag rows are already current.
-- Do not reorder row triggers to "fix" this.
--
-- STRICT convention: functions taking caller-supplied text use STRICT — a
-- NULL argument yields NULL (row excluded / no-op) rather than a crash, the
-- conservative direction for admission gates.

CREATE TABLE IF NOT EXISTS topic_key_terms (
    topic text NOT NULL,
    kterm text NOT NULL,
    kind  text NOT NULL CHECK (kind IN ('key','keyword','related')),
    PRIMARY KEY (topic, kterm, kind)
);

-- Distinct from migration 068's appview_topic_terms: that table maps
-- TopicDef topics to their own tags/keywords; this one adds the related-set
-- R(T) as `related` rows and is the vocabulary the admission rule reads.
CREATE INDEX IF NOT EXISTS idx_topic_key_terms_kterm
    ON topic_key_terms (kterm);

CREATE TABLE IF NOT EXISTS post_topic_admits (
    topic      text NOT NULL,
    uri        text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (topic, uri)
);

CREATE INDEX IF NOT EXISTS idx_post_topic_admits_topic_created
    ON post_topic_admits (topic, created_at DESC);

-- Per-uri DELETE in appview_eval_topic_admits runs at ingest frequency.
CREATE INDEX IF NOT EXISTS idx_post_topic_admits_uri
    ON post_topic_admits (uri);

-- Seeded at boot from Rust; queried, never listed here.
CREATE TABLE IF NOT EXISTS appview_nsfw_tags (
    tag text PRIMARY KEY
);

-- Seeded at boot from Rust; queried, never listed here.
CREATE TABLE IF NOT EXISTS appview_adult_domains (
    domain text PRIMARY KEY
);

-- eval() joins/NOT-EXISTS on appview_post_tags by uri, per ingest statement.
CREATE INDEX IF NOT EXISTS idx_appview_post_tags_uri
    ON appview_post_tags (uri);

-- Claim form of a stored tag: 'kw:<keyword>' rows reduce to <keyword>; every
-- other tag is used as stored (already lowercase, no '#').
CREATE OR REPLACE FUNCTION appview_topic_claim_term(tag text) RETURNS text
    IMMUTABLE PARALLEL SAFE STRICT AS $$
    -- STRICT: NULL in -> NULL out, same as the CASE on a NULL tag.
    SELECT CASE WHEN tag LIKE 'kw:%' THEN substr(tag, 4) ELSE tag END;
$$ LANGUAGE sql;

-- NSFW evidence for one post: any NSFW self-label on the row, any stored
-- hashtag that is NSFW evidence, or any adult domain mentioned in the text
-- or embeds.
CREATE OR REPLACE FUNCTION appview_post_is_nsfw(p_uri text) RETURNS boolean
    STABLE PARALLEL SAFE STRICT AS $$
    -- STRICT: NULL in -> NULL out; internal callers pass NOT NULL uris.
    -- Fail-closed on an empty policy vocabulary: while either NSFW
    -- vocabulary table is empty (fresh DB before the boot seed, a botched
    -- TRUNCATE), every post reads as NSFW so no admits rows are written
    -- and admission resumes only once the vocab is back.
    SELECT
        NOT EXISTS (SELECT 1 FROM appview_nsfw_tags)
        OR NOT EXISTS (SELECT 1 FROM appview_adult_domains)
        OR EXISTS (
            SELECT 1 FROM appview_posts p
            WHERE p.uri = p_uri
              AND coalesce(p.labels::text, '') ILIKE ANY (ARRAY[
                  '%nsfw%','%porn%','%sexual%','%nudity%','%graphic-media%',
                  '%adult%','%!warn%','%!hide%','%!no-unspecified%'
              ])
        )
        OR EXISTS (
            SELECT 1 FROM appview_post_tags pt
            JOIN appview_nsfw_tags t ON t.tag = pt.tag
            WHERE pt.uri = p_uri
        )
        OR EXISTS (
            SELECT 1 FROM appview_posts p
            JOIN appview_adult_domains d
              ON lower(coalesce(p.text, '') || ' ' || coalesce(p.embeds::text, ''))
                 LIKE '%' || d.domain || '%'
            WHERE p.uri = p_uri
        );
$$ LANGUAGE sql;
-- mirrors filter.rs NSFW_LABELS; drift pinned by test nsfw_label_list_matches_migration

-- The adult-domain text scan above is a deliberate conservative superset of
-- the Rust host-check in src/api/feed/filter.rs: it matches the domain
-- substring anywhere in text/embeds instead of parsing URLs, so it errs
-- toward suppressing admission rather than passing a bad host through.

-- Read-site gate: a tag row passes unless it is a claim row of some topic
-- AND none of those topics admits this post.
CREATE OR REPLACE FUNCTION appview_topic_admitted(p_uri text, p_tag text)
RETURNS boolean STABLE PARALLEL SAFE STRICT AS $$
    -- STRICT: NULL uri or tag -> NULL, i.e. the row drops out of both the
    -- admit and reject views. Conservative.
    SELECT NOT EXISTS (
             SELECT 1 FROM topic_key_terms k
             WHERE k.kterm = appview_topic_claim_term(p_tag)
               AND k.kind IN ('key','keyword')
           )
        OR EXISTS (
             SELECT 1 FROM post_topic_admits a
             JOIN topic_key_terms k
               ON k.topic = a.topic AND k.kind IN ('key','keyword')
             WHERE a.uri = p_uri
               AND k.kterm = appview_topic_claim_term(p_tag)
           );
$$ LANGUAGE sql;

-- Full recompute for one uri. Fired by the triggers below; also safe to call
-- by hand (or under appview.skip_admits during bulk loads).
CREATE OR REPLACE FUNCTION appview_eval_topic_admits(p_uri text) RETURNS void
    STRICT AS $$
BEGIN
    -- STRICT: NULL uri is a no-op; all internal callers pass NOT NULL uris.
    IF current_setting('appview.skip_admits', true) = 'on' THEN
        RETURN;
    END IF;

    -- Serialize against manual recomputes (appview_backfill_topic_admits
    -- takes the same xact lock).
    PERFORM pg_advisory_xact_lock(1230640);

    -- Fail-stale contract: the pre-edit state is cleared FIRST, outside the
    -- error boundary below. A failed recompute rolls back only its own
    -- subtransaction, so the post's admission rows are deleted and STAY
    -- deleted — an edit whose eval errors can never leave the pre-edit
    -- admission standing (the old single-block shape restored it on error).
    -- The clear has its own fail-soft wrap: even a pathological caller
    -- (unresolvable search_path, dropped table) must see a WARNING, never
    -- an exception — a clear failure warns and continues into the recompute
    -- below, whose wrap swallows the same failure and leaves the row set
    -- empty.
    BEGIN
        DELETE FROM post_topic_admits WHERE uri = p_uri;
    EXCEPTION WHEN OTHERS THEN
        RAISE WARNING 'appview_eval_topic_admits clear failed for %: %', p_uri, SQLERRM;
    END;

    BEGIN
    IF appview_post_is_nsfw(p_uri) THEN
        RETURN;
    END IF;

    INSERT INTO post_topic_admits (topic, uri, created_at)
    SELECT x.topic, p_uri, COALESCE((SELECT created_at FROM appview_posts WHERE uri = p_uri), now())
    FROM (
      SELECT DISTINCT k.topic
      FROM appview_post_tags pt
      JOIN topic_key_terms k
        ON k.kterm = appview_topic_claim_term(pt.tag)
       AND k.kind IN ('key','keyword')
      WHERE pt.uri = p_uri
    ) x
    WHERE EXISTS (
      -- rule 1: the topic's literal (non-kw) tag is required — a keyword
      -- claim alone (bare mention) must not admit
      SELECT 1 FROM appview_post_tags t
      WHERE t.uri = p_uri AND t.tag NOT LIKE 'kw:%'
        AND appview_topic_claim_term(t.tag) IN (
            SELECT k3.kterm FROM topic_key_terms k3
            WHERE k3.topic = x.topic AND k3.kind = 'key')
    )
    AND NOT EXISTS (
      -- rule (c): a foreign topic's key hashtag rejects (issue #103
      -- loosening: bare unrelated co-tags no longer do) — except when the
      -- tag is also T's own key/keyword/related term: shared keys are
      -- real (`coldwave` keys both post-punk and darkwave) and own
      -- related tags may be another topic's key (`hiking`), so an own
      -- term must never self-reject under rule (b).
      SELECT 1 FROM appview_post_tags o
      WHERE o.uri = p_uri AND o.tag NOT LIKE 'kw:%'
        AND EXISTS (SELECT 1 FROM topic_key_terms k2
                    WHERE k2.kterm = o.tag AND k2.kind = 'key'
                      AND k2.topic <> x.topic)
        AND NOT EXISTS (SELECT 1 FROM topic_key_terms k3
                        WHERE k3.kterm = o.tag AND k3.topic = x.topic
                          AND k3.kind IN ('key', 'keyword', 'related'))
    )
    ON CONFLICT (topic, uri) DO NOTHING;
    EXCEPTION WHEN OTHERS THEN
        -- Fail-soft contract: the admits machinery must never break ingest.
        -- Fail-stale: this handler's delete runs in the OUTER block, after
        -- the failed inner subtransaction rolled back its own work — the
        -- row set stays empty even when the recompute half-applied before
        -- erroring (an outer-block delete would be rolled back WITH the
        -- failing subtransaction and restore the pre-edit admissions).
        -- Nested wrap: even this handler must fail soft — a delete that
        -- errors is swallowed so the WARNING, not an exception, is all the
        -- caller ever sees.
        BEGIN
            DELETE FROM post_topic_admits WHERE uri = p_uri;
        EXCEPTION WHEN OTHERS THEN
            NULL;
        END;
        RAISE WARNING 'appview_eval_topic_admits skipped for %: %', p_uri, SQLERRM;
    END;
END
$$ LANGUAGE plpgsql;

-- Statement-level driver for tag changes: recompute every uri that gained,
-- moved, or lost a stored tag in the statement.
CREATE OR REPLACE FUNCTION appview_eval_topic_admits_stmt() RETURNS trigger AS $$
DECLARE
    rec record;
BEGIN
    IF current_setting('appview.skip_admits', true) = 'on' THEN
        RETURN NULL;
    END IF;

    -- One statement trigger per event (see tail of this file): PostgreSQL
    -- forbids transition tables on multi-event triggers, and each event
    -- exposes different transition relations (INSERT: new_rows only,
    -- DELETE: old_rows only, UPDATE: both), so branch on TG_OP and read
    -- only what the firing trigger defines.
    IF TG_OP = 'INSERT' THEN
        FOR rec IN SELECT DISTINCT uri FROM new_rows LOOP
            PERFORM appview_eval_topic_admits(rec.uri);
        END LOOP;
    ELSIF TG_OP = 'DELETE' THEN
        FOR rec IN SELECT DISTINCT uri FROM old_rows LOOP
            PERFORM appview_eval_topic_admits(rec.uri);
        END LOOP;
    ELSE
        FOR rec IN
            SELECT DISTINCT uri FROM (
                SELECT uri FROM new_rows
                UNION
                SELECT uri FROM old_rows
            ) s
        LOOP
            PERFORM appview_eval_topic_admits(rec.uri);
        END LOOP;
    END IF;

    RETURN NULL; -- statement-level trigger result is ignored
EXCEPTION WHEN OTHERS THEN
    -- Fail-soft contract: the admits machinery must never break ingest.
    RAISE WARNING 'appview_eval_topic_admits_stmt skipped for %: %', TG_OP, SQLERRM;
    RETURN NULL;
END
$$ LANGUAGE plpgsql;

-- Row-level driver for post edits made without touching stored tags
-- (labels/embeds flips, text rewrites that re-extract no tags). On a text
-- edit it also sweeps stale non-kw tag rows: 064's extractor is
-- INSERT-only (never deletes tag rows on UPDATE), so a hashtag that
-- vanished from the text would otherwise linger as a stale row and keep
-- failing rule c. kw: rows (keyword claims) are never swept. Escape hatch
-- for the documented 064 limitation: SET LOCAL appview.skip_stale_tag_sweep
-- = 'on' (read back via current_setting('appview.skip_stale_tag_sweep',
-- true) - NULL when unset; anything but 'on' sweeps). The sweep is tag
-- hygiene rather than admission, so it runs even under
-- appview.skip_admits='on' (pre-gate inserts) - but only for UPDATEs whose
-- text actually changed.
CREATE OR REPLACE FUNCTION appview_posts_admits_row_fn() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND OLD.text IS DISTINCT FROM NEW.text
       AND current_setting('appview.skip_stale_tag_sweep', true) IS DISTINCT FROM 'on' THEN
        -- Lock order (deadlock contract): advisory FIRST, before the sweep
        -- deletes tag rows (same order as the other tag writers; the sweep's
        -- nested eval re-enters this advisory in-transaction). Scoped inside
        -- the guard so plain INSERTs (bulk loads) never touch the lock.
        PERFORM pg_advisory_xact_lock(1230640);
        DELETE FROM appview_post_tags t
        WHERE t.uri = NEW.uri
          AND t.tag NOT LIKE 'kw:%'
          AND NOT EXISTS (
              SELECT 1 FROM regexp_matches(
                  coalesce(NEW.text, ''), '#([A-Za-z0-9_]+)', 'g') AS m
              WHERE lower(m[1]) = t.tag
          );
    END IF;

    IF current_setting('appview.skip_admits', true) = 'on' THEN
        RETURN NEW;
    END IF;

    PERFORM appview_eval_topic_admits(NEW.uri);
    RETURN NEW;
EXCEPTION WHEN OTHERS THEN
    -- Fail-soft contract: the admits machinery must never break ingest.
    RAISE WARNING 'appview_posts_admits_row_fn skipped for %: %', NEW.uri, SQLERRM;
    RETURN NEW;
END
$$ LANGUAGE plpgsql;

-- Set-based one-shot recompute. p_topic NULL recomputes every topic;
-- non-NULL restricts the recompute (and the delete) to that topic. Returns
-- the number of inserted admit rows. The chunked driver path lives in the
-- uri-set variant below (appview_backfill_topic_admits_uris, wrapped by
-- backfill_topic_admits_chunked in feedgen.rs) for when a single statement
-- over the whole uri space gets too heavy.
CREATE OR REPLACE FUNCTION appview_backfill_topic_admits(p_topic text DEFAULT NULL)
RETURNS bigint AS $$
DECLARE
    inserted bigint;
BEGIN
    -- Serialize recompute against ingest-trigger evals (same lock as
    -- appview_eval_topic_admits).
    PERFORM pg_advisory_xact_lock(1230640);
    DELETE FROM post_topic_admits WHERE (p_topic IS NULL OR topic = p_topic);

    WITH claims AS (
        SELECT DISTINCT pt.uri, k.topic
        FROM appview_post_tags pt
        JOIN topic_key_terms k
          ON k.kterm = appview_topic_claim_term(pt.tag)
         AND k.kind IN ('key','keyword')
        WHERE p_topic IS NULL OR k.topic = p_topic
    ),
    admitted AS (
        SELECT c.uri, c.topic
        FROM claims c
        WHERE NOT appview_post_is_nsfw(c.uri)
          AND EXISTS (
              SELECT 1 FROM appview_post_tags t
              WHERE t.uri = c.uri AND t.tag NOT LIKE 'kw:%'
                AND appview_topic_claim_term(t.tag) IN (
                    SELECT k3.kterm FROM topic_key_terms k3
                    WHERE k3.topic = c.topic AND k3.kind = 'key')
          )
          AND NOT EXISTS (
            -- rule (c): a foreign topic's key hashtag rejects (issue #103
            -- loosening: bare unrelated co-tags no longer do) — except
            -- when the tag is also T's own key/keyword/related term:
            -- shared keys (`coldwave`) and own related tags that are
            -- another topic's key (`hiking`) must never self-reject
            -- under rule (b).
            SELECT 1 FROM appview_post_tags o
            WHERE o.uri = c.uri AND o.tag NOT LIKE 'kw:%'
              AND EXISTS (SELECT 1 FROM topic_key_terms k2
                          WHERE k2.kterm = o.tag AND k2.kind = 'key'
                            AND k2.topic <> c.topic)
            AND NOT EXISTS (SELECT 1 FROM topic_key_terms k3
                            WHERE k3.kterm = o.tag AND k3.topic = c.topic
                              AND k3.kind IN ('key', 'keyword', 'related'))
          )
    )
    INSERT INTO post_topic_admits (topic, uri, created_at)
    SELECT a.topic, a.uri, COALESCE((SELECT created_at FROM appview_posts WHERE uri = a.uri), now())
    FROM admitted a
    ON CONFLICT (topic, uri) DO NOTHING;

    GET DIAGNOSTICS inserted = ROW_COUNT;
    RETURN inserted;
END
$$ LANGUAGE plpgsql;

-- Chunk-compute variant of the recompute for a fixed uri set: deletes and
-- re-inserts the admits rows of exactly those uris (all topics), so a
-- driver can walk the whole space in bounded statements. Same claim rule
-- as the full backfill; same advisory lock as appview_eval_topic_admits
-- (each call is its own statement, so the lock lasts one chunk and
-- serializes the recompute against ingest-trigger evals). Returns the
-- number of admit rows inserted for the chunk.
CREATE OR REPLACE FUNCTION appview_backfill_topic_admits_uris(p_uris text[])
RETURNS bigint AS $$
DECLARE
    inserted bigint;
BEGIN
    PERFORM pg_advisory_xact_lock(1230640);
    DELETE FROM post_topic_admits WHERE uri = ANY(p_uris);
    WITH claims AS (
        SELECT DISTINCT pt.uri, k.topic
        FROM appview_post_tags pt
        JOIN topic_key_terms k
          ON k.kterm = appview_topic_claim_term(pt.tag)
         AND k.kind IN ('key','keyword')
        WHERE pt.uri = ANY(p_uris)
    ),
    admitted AS (
        SELECT c.uri, c.topic
        FROM claims c
        WHERE NOT appview_post_is_nsfw(c.uri)
          AND EXISTS (
            -- rule 1: the topic's literal (non-kw) tag is required
            SELECT 1 FROM appview_post_tags t
            WHERE t.uri = c.uri AND t.tag NOT LIKE 'kw:%'
              AND appview_topic_claim_term(t.tag) IN (
                  SELECT k3.kterm FROM topic_key_terms k3
                  WHERE k3.topic = c.topic AND k3.kind = 'key')
          )
          AND NOT EXISTS (
            -- rule (c): a foreign topic's key hashtag rejects (issue #103
            -- loosening: bare unrelated co-tags no longer do) — except
            -- when the tag is also T's own key/keyword/related term:
            -- shared keys (`coldwave`) and own related tags that are
            -- another topic's key (`hiking`) must never self-reject
            -- under rule (b).
            SELECT 1 FROM appview_post_tags o
            WHERE o.uri = c.uri AND o.tag NOT LIKE 'kw:%'
              AND EXISTS (SELECT 1 FROM topic_key_terms k2
                          WHERE k2.kterm = o.tag AND k2.kind = 'key'
                            AND k2.topic <> c.topic)
            AND NOT EXISTS (SELECT 1 FROM topic_key_terms k3
                            WHERE k3.kterm = o.tag AND k3.topic = c.topic
                              AND k3.kind IN ('key', 'keyword', 'related'))
          )
    )
    INSERT INTO post_topic_admits (topic, uri, created_at)
    SELECT a.topic, a.uri,
           COALESCE((SELECT created_at FROM appview_posts WHERE uri = a.uri), now())
    FROM admitted a
    ON CONFLICT (topic, uri) DO NOTHING;
    GET DIAGNOSTICS inserted = ROW_COUNT;
    RETURN inserted;
END
$$ LANGUAGE plpgsql;

-- ── Related-set seed (one-time, guarded) ─────────────────────────────────
-- R(T) rows ('related'): the curated sets from topic-hashtag-sets.md §4
-- (core bullets + hyphen-variant table) UNION each TopicDef's own tag
-- siblings (comma-separated entries in a tags literal are split — e.g.
-- death-metal's "deathmetal, brutaldeath" yields both). Curated deltas:
-- `ink` is NOT related to tattoos (owner 2026-12-15); `tinyhome` IS a
-- tiny-houses spelling sibling (§4 note). Comma-separated tag entries are
-- split here; feedgen key rows keep the literal entry — harmless, since
-- allowed-set membership is what matters. Generated from §4 + TOPICS on
-- 2026-12-15; do not re-run: the 'topic_related_seed' marker in
-- appview_feed_settings makes this insert exactly-once across boots
-- (run_migrations re-applies this file each start), so owner edits and
-- deletions of these rows persist. sync_topic_terms (feedgen.rs) writes
-- only the 'key'/'keyword' rows and never touches 'related'. After
-- editing related rows in the DB, recompute the affected topic with
--   SELECT appview_backfill_topic_admits('<topic>');
INSERT INTO topic_key_terms (topic, kterm, kind)
SELECT v.topic, v.kterm, 'related'
FROM (VALUES
    ('3d-printing', '3dprinter'),
    ('3d-printing', '3dprinting'),
    ('3d-printing', '3dprints'),
    ('3d-printing', 'bambulalabs'),
    ('3d-printing', 'cad'),
    ('3d-printing', 'fdm'),
    ('3d-printing', 'makers'),
    ('3d-printing', 'prusa'),
    ('3d-printing', 'resin'),
    ('3d-printing', 'resinprinting'),
    ('3d-printing', 'slicer'),
    ('activism', 'activism'),
    ('activism', 'mutualaid'),
    ('activism', 'organizing'),
    ('activism', 'protest'),
    ('afrobeats', 'afrobeats'),
    ('afrobeats', 'afropop'),
    ('afrobeats', 'highlife'),
    ('ai', 'ai'),
    ('ai', 'genai'),
    ('ai', 'llm'),
    ('ai', 'machinelearning'),
    ('ambient', 'ambient'),
    ('ambient', 'ambientmusic'),
    ('ambient', 'drone'),
    ('ambient', 'minimalism'),
    ('american-football', 'americanfootball'),
    ('american-football', 'cfb'),
    ('american-football', 'collegefootball'),
    ('american-football', 'nfl'),
    ('animalsfunny', 'animalmemes'),
    ('animalsfunny', 'funnyanimals'),
    ('anime', 'anime'),
    ('anime', 'anitwitter'),
    ('anime', 'manga'),
    ('anime', 'otaku'),
    ('aquariums', 'aquarium'),
    ('aquariums', 'aquariums'),
    ('aquariums', 'aquascaping'),
    ('aquariums', 'reeftank'),
    ('architecture', 'architect'),
    ('architecture', 'architecture'),
    ('architecture', 'architecturedesign'),
    ('architecture', 'urbanism'),
    ('aromantic', 'aro'),
    ('aromantic', 'aromantic'),
    ('aromantic', 'arospec'),
    ('art', 'art'),
    ('art', 'digitalart'),
    ('art', 'illustration'),
    ('art', 'mastoart'),
    ('asexual', 'ace'),
    ('asexual', 'acespec'),
    ('asexual', 'asexual'),
    ('asexual', 'asexuality'),
    ('astrology', 'astrology'),
    ('astrology', 'astrologytwitter'),
    ('astrology', 'horoscope'),
    ('astrology', 'zodiac'),
    ('astronomy', 'astronomy'),
    ('astronomy', 'astrophotography'),
    ('astronomy', 'astrophysics'),
    ('astronomy', 'nasa'),
    ('astronomy', 'nightsky'),
    ('astronomy', 'science'),
    ('astronomy', 'space'),
    ('astronomy', 'stargazing'),
    ('astronomy', 'telescope'),
    ('atheism', 'atheism'),
    ('atheism', 'atheist'),
    ('atheism', 'faith'),
    ('atheism', 'god'),
    ('atheism', 'humanism'),
    ('atheism', 'religion'),
    ('atheism', 'science'),
    ('atheism', 'secular'),
    ('aviation', 'avgeek'),
    ('aviation', 'aviation'),
    ('aviation', 'pilot'),
    ('aviation', 'planes'),
    ('baking', 'baking'),
    ('baking', 'bread'),
    ('baking', 'pastry'),
    ('baking', 'sourdough'),
    ('baseball', 'baseball'),
    ('baseball', 'kbo'),
    ('baseball', 'mlb'),
    ('baseball', 'npb'),
    ('basketball', 'basketball'),
    ('basketball', 'euroleague'),
    ('basketball', 'nba'),
    ('basketball', 'wnba'),
    ('beauty', 'beauty'),
    ('beauty', 'beautytips'),
    ('beauty', 'makeup'),
    ('beauty', 'mua'),
    ('beer', 'ale'),
    ('beer', 'beer'),
    ('beer', 'brewing'),
    ('beer', 'bskybeer'),
    ('beer', 'craftbeer'),
    ('beer', 'drinklocal'),
    ('beer', 'homebrew'),
    ('birds', 'birding'),
    ('birds', 'birdphotography'),
    ('birds', 'birds'),
    ('bisexual', 'bi'),
    ('bisexual', 'bipride'),
    ('bisexual', 'bisexual'),
    ('bisexual', 'bisexuality'),
    ('black-metal', 'atmosphericblack'),
    ('black-metal', 'blackmetal'),
    ('black-metal', 'rawblack'),
    ('blues', 'blues'),
    ('blues', 'bluesmusic'),
    ('blues', 'bluesrock'),
    ('blues', 'deltablues'),
    ('bmx', 'bmx'),
    ('bmx', 'bmxfreestyle'),
    ('bmx', 'bmxlife'),
    ('bodybuilding', 'bodybuilding'),
    ('bodybuilding', 'gym'),
    ('bodybuilding', 'hypertrophy'),
    ('bodybuilding', 'physique'),
    ('books', 'books'),
    ('books', 'bookstodon'),
    ('books', 'literature'),
    ('books', 'reading'),
    ('bowling', 'bowling'),
    ('bowling', 'bowlingcommunity'),
    ('bowling', 'pba'),
    ('boxing', 'boxing'),
    ('boxing', 'boxingtwitter'),
    ('boxing', 'pugilism'),
    ('buddhism', 'buddha'),
    ('buddhism', 'buddhism'),
    ('buddhism', 'buddhist'),
    ('buddhism', 'buddhistquotes'),
    ('buddhism', 'dhamma'),
    ('buddhism', 'dharma'),
    ('buddhism', 'meditation'),
    ('buddhism', 'mindfulness'),
    ('buddhism', 'sangha'),
    ('buddhism', 'theravada'),
    ('buddhism', 'vipassana'),
    ('buddhism', 'zen'),
    ('camping', 'backpacking'),
    ('camping', 'camp'),
    ('camping', 'camping'),
    ('camping', 'hiking'),
    ('camping', 'outdoor'),
    ('camping', 'outdoors'),
    ('camping', 'rv'),
    ('camping', 'tent'),
    ('camping', 'travel'),
    ('camping', 'vanlife'),
    ('cars', 'carenthusiast'),
    ('cars', 'cars'),
    ('cars', 'carsofinstagram'),
    ('cars', 'jdm'),
    ('cartoons', 'animated'),
    ('cartoons', 'animation'),
    ('cartoons', 'cartoon'),
    ('cartoons', 'cartoons'),
    ('cats', 'cat'),
    ('cats', 'cats'),
    ('cats', 'catsky'),
    ('cats', 'catsofbluesky'),
    ('cats', 'catsofmastodon'),
    ('cats', 'caturday'),
    ('cats', 'kittens'),
    ('cats', 'mastocats'),
    ('cats', 'pets'),
    ('chess', 'chess'),
    ('chess', 'chesspunks'),
    ('chess', 'chesstwitter'),
    ('chiptune', '8bit'),
    ('chiptune', 'c64'),
    ('chiptune', 'chipmusic'),
    ('chiptune', 'chiptune'),
    ('chiptune', 'demoscene'),
    ('chiptune', 'vgm'),
    ('chiptune', 'zxspectrum'),
    ('christianity', 'christian'),
    ('christianity', 'christianity'),
    ('christianity', 'church'),
    ('christianity', 'faith'),
    ('classical', 'classical'),
    ('classical', 'classicalmusic'),
    ('classical', 'composer'),
    ('classical', 'orchestra'),
    ('climate', 'climateaction'),
    ('climate', 'climatechange'),
    ('climate', 'climatecrisis'),
    ('climate', 'environment'),
    ('climate', 'globalwarming'),
    ('climate', 'sustainability'),
    ('climbing', 'alpinism'),
    ('climbing', 'bouldering'),
    ('climbing', 'climbing'),
    ('climbing', 'rockclimbing'),
    ('cocktails', 'bartending'),
    ('cocktails', 'cocktailhour'),
    ('cocktails', 'cocktails'),
    ('cocktails', 'mixology'),
    ('coffee', 'coffee'),
    ('coffee', 'espresso'),
    ('coffee', 'latte'),
    ('coffee', 'specialtycoffee'),
    ('comics', 'comicbooks'),
    ('comics', 'comics'),
    ('comics', 'comicstrips'),
    ('comics', 'indiecomics'),
    ('comics', 'manga'),
    ('comics', 'marvel'),
    ('comics', 'webcomics'),
    ('cosplay', 'cosplay'),
    ('cosplay', 'cosplayer'),
    ('cosplay', 'cosplayers'),
    ('cosplay', 'cosplaylife'),
    ('country', 'country'),
    ('country', 'countrymusic'),
    ('country', 'outlawcountry'),
    ('cricket', 'cricket'),
    ('cricket', 'ipl'),
    ('cricket', 't20'),
    ('cricket', 'testcricket'),
    ('crochet', 'amigurumi'),
    ('crochet', 'crochet'),
    ('crochet', 'crochetersofinstagram'),
    ('crochet', 'yarn'),
    ('crossfit', 'crossfit'),
    ('crossfit', 'functionalfitness'),
    ('crossfit', 'wod'),
    ('curling', 'brooms'),
    ('curling', 'curling'),
    ('curling', 'curlingcommunity'),
    ('cybersecurity', 'cybersecurity'),
    ('cybersecurity', 'hacking'),
    ('cybersecurity', 'infosec'),
    ('cycling', 'bikelife'),
    ('cycling', 'bikes'),
    ('cycling', 'cycling'),
    ('cycling', 'roadcycling'),
    ('dance', 'ballet'),
    ('dance', 'choreography'),
    ('dance', 'dance'),
    ('dance', 'dancers'),
    ('darkwave', 'coldwave'),
    ('darkwave', 'darkwave'),
    ('darkwave', 'darkwaves'),
    ('data-science', 'dataanalysis'),
    ('data-science', 'datascience'),
    ('data-science', 'dataviz'),
    ('data-science', 'machinelearning'),
    ('death-metal', 'brutaldeath'),
    ('death-metal', 'deathmetal'),
    ('death-metal', 'osdm'),
    ('devops', 'devops'),
    ('devops', 'kubernetes'),
    ('devops', 'linux'),
    ('devops', 'sysadmin'),
    ('disability', 'accessibility'),
    ('disability', 'disability'),
    ('disc-golf', 'dgc'),
    ('disc-golf', 'discgolf'),
    ('disc-golf', 'discgolfislife'),
    ('disc-golf', 'frisbeegolf'),
    ('disco', 'disco'),
    ('disco', 'discomusic'),
    ('disco', 'nudisco'),
    ('diy', '3dprinting'),
    ('diy', 'crafts'),
    ('diy', 'diy'),
    ('diy', 'electronics'),
    ('diy', 'homeimprovement'),
    ('diy', 'maker'),
    ('diy', 'powertools'),
    ('diy', 'tools'),
    ('diy', 'woodworking'),
    ('dnb', 'breakbeat'),
    ('dnb', 'dnb'),
    ('dnb', 'drumandbass'),
    ('dnb', 'jungle'),
    ('dogs', 'dog'),
    ('dogs', 'dogs'),
    ('dogs', 'dogsky'),
    ('dogs', 'dogsofbluesky'),
    ('dogs', 'dogsofmastodon'),
    ('dogs', 'pets'),
    ('dogs', 'puppy'),
    ('dolphins', 'dolphin'),
    ('dolphins', 'dolphins'),
    ('doom', 'doom'),
    ('doom', 'doommetal'),
    ('doom', 'sludge'),
    ('doom', 'stonerdoom'),
    ('dubstep', '140'),
    ('dubstep', 'bassmusic'),
    ('dubstep', 'dubstep'),
    ('edm', 'dance'),
    ('edm', 'edm'),
    ('edm', 'edmfamily'),
    ('edm', 'festival'),
    ('electronic', 'ambient'),
    ('electronic', 'electronicmusic'),
    ('electronic', 'synth'),
    ('emo', 'alt'),
    ('emo', 'emo'),
    ('emo', 'emocore'),
    ('emo', 'emoscreamo'),
    ('emo', 'goth'),
    ('emo', 'midwestemo'),
    ('emo', 'music'),
    ('emo', 'newwave'),
    ('emo', 'postpunk'),
    ('emo', 'punk'),
    ('esports', 'competitivegaming'),
    ('esports', 'esports'),
    ('esports', 'esportstwitter'),
    ('experimental', 'ambient'),
    ('experimental', 'avantgarde'),
    ('experimental', 'electronic'),
    ('experimental', 'experimental'),
    ('experimental', 'experimentalmusic'),
    ('experimental', 'music'),
    ('experimental', 'noise'),
    ('experimental', 'noisemusic'),
    ('fantasy', 'art'),
    ('fantasy', 'books'),
    ('fantasy', 'booksky'),
    ('fantasy', 'dnd'),
    ('fantasy', 'epicfantasy'),
    ('fantasy', 'fantasy'),
    ('fantasy', 'fantasyart'),
    ('fantasy', 'fantasybooks'),
    ('fantasy', 'rpg'),
    ('fantasy', 'scifi'),
    ('fantasy', 'ttrpg'),
    ('fantasy', 'worldbuilding'),
    ('farm-animals', 'farm life'),
    ('farm-animals', 'farm sactuary'),
    ('farm-animals', 'farmanimals'),
    ('farm-animals', 'sanctuary'),
    ('fashion', 'fashion'),
    ('fashion', 'ootd'),
    ('fashion', 'style'),
    ('fediverse', 'activitypub'),
    ('fediverse', 'atproto'),
    ('fediverse', 'decentralized'),
    ('fediverse', 'fedihelp'),
    ('fediverse', 'fediverse'),
    ('fediverse', 'mastodon'),
    ('fediverse', 'misskey'),
    ('fediverse', 'opensource'),
    ('fediverse', 'peertube'),
    ('fediverse', 'pixelfed'),
    ('fediverse', 'socialmedia'),
    ('fediverse', 'statistics'),
    ('field-hockey', 'fieldhockey'),
    ('field-hockey', 'hockeysport'),
    ('figure-skating', 'figureskating'),
    ('figure-skating', 'icedance'),
    ('figure-skating', 'iceskating'),
    ('fish', 'fish'),
    ('fish', 'fishing'),
    ('fish', 'fishkeeping'),
    ('fish', 'flyfishing'),
    ('fitness', 'fitfam'),
    ('fitness', 'fitness'),
    ('fitness', 'training'),
    ('fitness', 'workout'),
    ('folk', 'americana'),
    ('folk', 'bluegrass'),
    ('folk', 'folk'),
    ('folk', 'folkmusic'),
    ('folk-punk', 'acoustic'),
    ('folk-punk', 'acpunk'),
    ('folk-punk', 'anarchopunk'),
    ('folk-punk', 'diypunk'),
    ('folk-punk', 'folk'),
    ('folk-punk', 'folkpunk'),
    ('folk-punk', 'folkpunkshows'),
    ('folk-punk', 'music'),
    ('folk-punk', 'punk'),
    ('folk-punk', 'punkrock'),
    ('food', 'cooking'),
    ('food', 'food'),
    ('food', 'foodie'),
    ('food', 'recipes'),
    ('football', 'football'),
    ('football', 'premierleague'),
    ('football', 'soccer'),
    ('formula-1', 'f1'),
    ('formula-1', 'f1twitter'),
    ('formula-1', 'formula1'),
    ('formula-1', 'indycar'),
    ('funk', 'disco'),
    ('funk', 'funk'),
    ('funk', 'funkmusic'),
    ('funk', 'groove'),
    ('funk', 'hiphop'),
    ('funk', 'jazz'),
    ('funk', 'raregroove'),
    ('funk', 'soul'),
    ('funk', 'soulmusic'),
    ('funk', 'vinyl'),
    ('game-dev', 'gameart'),
    ('game-dev', 'gamedesign'),
    ('game-dev', 'gamedev'),
    ('game-dev', 'gamedevelopment'),
    ('game-dev', 'godot'),
    ('game-dev', 'indiedev'),
    ('game-dev', 'itchdev'),
    ('game-dev', 'pixelart'),
    ('game-dev', 'screenshotsaturday'),
    ('game-dev', 'steam'),
    ('game-dev', 'unity'),
    ('game-dev', 'unrealengine'),
    ('game-music', 'chiptune'),
    ('game-music', 'compose'),
    ('game-music', 'gameaudio'),
    ('game-music', 'gamemusic'),
    ('game-music', 'ost'),
    ('game-music', 'retro'),
    ('game-music', 'sfx'),
    ('game-music', 'soundtrack'),
    ('game-music', 'vgm'),
    ('game-music', 'vgmusic'),
    ('game-music', 'videogamemusic'),
    ('gaming', 'gamedev'),
    ('gaming', 'games'),
    ('gaming', 'gaming'),
    ('gaming', 'videogames'),
    ('garage', 'garage'),
    ('garage', 'garagerock'),
    ('garage', 'garagerockrevival'),
    ('gardening', 'bloomscrolling'),
    ('gardening', 'flowers'),
    ('gardening', 'garden'),
    ('gardening', 'gardening'),
    ('gardening', 'growyourown'),
    ('gardening', 'horticulture'),
    ('gardening', 'houseplants'),
    ('gardening', 'lawncare'),
    ('gardening', 'plants'),
    ('gardening', 'vegetablegarden'),
    ('gay', 'gay'),
    ('gay', 'gaymen'),
    ('gay', 'gaypride'),
    ('gay', 'mlm'),
    ('golf', 'golf'),
    ('golf', 'golfing'),
    ('golf', 'pgatour'),
    ('gospel', 'choir'),
    ('gospel', 'gospe music'),
    ('gospel', 'gospel'),
    ('gospel', 'worship'),
    ('goth', 'deathrock'),
    ('goth', 'goth'),
    ('goth', 'gothic'),
    ('goth', 'gothmusic'),
    ('grunge', '90srock'),
    ('grunge', 'alternativerock'),
    ('grunge', 'grunge'),
    ('guinea-pigs', 'guineapig'),
    ('guinea-pigs', 'guineapigs'),
    ('guinea-pigs', 'guineapigsofinstagram'),
    ('hamsters', 'hamster'),
    ('hamsters', 'hamstercare'),
    ('hamsters', 'hamsters'),
    ('hardcore', 'beatdown'),
    ('hardcore', 'hardcore'),
    ('hardcore', 'hardcorepunk'),
    ('hardcore', 'hxc'),
    ('hardware', 'cpus'),
    ('hardware', 'diy'),
    ('hardware', 'gazewire'),
    ('hardware', 'gpus'),
    ('hardware', 'hardware'),
    ('hardware', 'linux'),
    ('hardware', 'nvidia'),
    ('hardware', 'opensource'),
    ('hardware', 'pcbuild'),
    ('hardware', 'quantumcomputing'),
    ('hardware', 'repair'),
    ('hardware', 'semiconductors'),
    ('hardware', 'tech'),
    ('hardware', 'technology'),
    ('hardware', 'tools'),
    ('hiking', 'backpacking'),
    ('hiking', 'camping'),
    ('hiking', 'forest'),
    ('hiking', 'hike'),
    ('hiking', 'hikerchat'),
    ('hiking', 'hiking'),
    ('hiking', 'landscapephotography'),
    ('hiking', 'mountains'),
    ('hiking', 'nature'),
    ('hiking', 'outdoors'),
    ('hiking', 'photography'),
    ('hiking', 'trails'),
    ('hiking', 'travel'),
    ('hinduism', 'hindu'),
    ('hinduism', 'hinduism'),
    ('hinduism', 'sanatandharma'),
    ('hip-hop', 'boombap'),
    ('hip-hop', 'hiphop'),
    ('hip-hop', 'hiphopculture'),
    ('hip-hop', 'rap'),
    ('history', 'histodons'),
    ('history', 'history'),
    ('history', 'todayinhistory'),
    ('hockey', 'hockey'),
    ('hockey', 'hockeytwitter'),
    ('hockey', 'icehockey'),
    ('hockey', 'nhl'),
    ('homeschooling', 'homeeducation'),
    ('homeschooling', 'homeschool'),
    ('homeschooling', 'homeschooling'),
    ('homesteading', 'backyardchickens'),
    ('homesteading', 'chickens'),
    ('homesteading', 'countrylife'),
    ('homesteading', 'farming'),
    ('homesteading', 'farmlife'),
    ('homesteading', 'gardening'),
    ('homesteading', 'growyourown'),
    ('homesteading', 'homestead'),
    ('homesteading', 'homesteading'),
    ('homesteading', 'offgrid'),
    ('homesteading', 'prepping'),
    ('homesteading', 'selfsufficiency'),
    ('horror', 'horror'),
    ('horror', 'horrorbooks'),
    ('horror', 'horrorcommunity'),
    ('horror', 'spooky'),
    ('horses', 'equestrian'),
    ('horses', 'horse'),
    ('horses', 'horseriding'),
    ('horses', 'horses'),
    ('house', 'deephouse'),
    ('house', 'house'),
    ('house', 'housemusic'),
    ('house', 'techhouse'),
    ('hyperpop', 'glitchcore'),
    ('hyperpop', 'hyperpop'),
    ('hyperpop', 'pcmusic'),
    ('indie', 'diy'),
    ('indie', 'indie'),
    ('indie', 'indiepop'),
    ('indie', 'indierock'),
    ('industrial', 'ebm'),
    ('industrial', 'industrial'),
    ('industrial', 'industrialmusic'),
    ('industrial', 'noise'),
    ('intersex', 'endogonadal'),
    ('intersex', 'intersex'),
    ('intersex', 'intersexrights'),
    ('islam', 'islam'),
    ('islam', 'muslim'),
    ('islam', 'ramadan'),
    ('islam', 'ummah'),
    ('j-pop', 'citypop'),
    ('j-pop', 'jpop'),
    ('j-pop', 'jrock'),
    ('javascript', 'javascript'),
    ('javascript', 'js'),
    ('javascript', 'nodejs'),
    ('javascript', 'typescript'),
    ('jazz', 'bebop'),
    ('jazz', 'freejazz'),
    ('jazz', 'jazz'),
    ('jazz', 'jazzmusic'),
    ('judaism', 'jewish'),
    ('judaism', 'judaism'),
    ('judaism', 'shabbat'),
    ('judaism', 'torah'),
    ('k-pop', 'kpop'),
    ('k-pop', 'kpopfan'),
    ('k-pop', 'kpoptwitter'),
    ('knitting', 'crafts'),
    ('knitting', 'crochet'),
    ('knitting', 'fiberarts'),
    ('knitting', 'handmade'),
    ('knitting', 'knit'),
    ('knitting', 'knittersofinstagram'),
    ('knitting', 'knitting'),
    ('knitting', 'knitwear'),
    ('knitting', 'sewing'),
    ('knitting', 'textiles'),
    ('knitting', 'yarn'),
    ('lacrosse', 'lacrosse'),
    ('lacrosse', 'lacrosselife'),
    ('lacrosse', 'lax'),
    ('latin', 'cumbia'),
    ('latin', 'latin'),
    ('latin', 'latinmusic'),
    ('latin', 'salsa'),
    ('lesbian', 'lesbian'),
    ('lesbian', 'lesbians'),
    ('lesbian', 'sapphic'),
    ('lesbian', 'wlw'),
    ('lgbtq', 'lgbt'),
    ('lgbtq', 'lgbtq'),
    ('lgbtq', 'queer'),
    ('lgbtq', 'trans'),
    ('manga', 'manga'),
    ('manga', 'mangarecommendations'),
    ('manga', 'seinen'),
    ('manga', 'shonen'),
    ('marine-life', 'marinebiology'),
    ('marine-life', 'marinelife'),
    ('marine-life', 'oceancleanup'),
    ('marine-life', 'oceanlife'),
    ('martial-arts', 'bjj'),
    ('martial-arts', 'judo'),
    ('martial-arts', 'karate'),
    ('martial-arts', 'martialarts'),
    ('martial-arts', 'muaythai'),
    ('meditation', 'awakening'),
    ('meditation', 'calm'),
    ('meditation', 'consciousness'),
    ('meditation', 'meditate'),
    ('meditation', 'meditation'),
    ('meditation', 'mentalhealth'),
    ('meditation', 'mindfulness'),
    ('meditation', 'spiritualawakening'),
    ('meditation', 'spirituality'),
    ('meditation', 'vipassana'),
    ('meditation', 'yoga'),
    ('meditation', 'zen'),
    ('memes', 'comedy'),
    ('memes', 'dankmemes'),
    ('memes', 'funny'),
    ('memes', 'humor'),
    ('memes', 'jokes'),
    ('memes', 'meme'),
    ('memes', 'memes'),
    ('memes', 'memesdaily'),
    ('memes', 'relatable'),
    ('memes', 'shitpost'),
    ('mental-health', 'mentalhealth'),
    ('mental-health', 'selfcare'),
    ('mental-health', 'therapy'),
    ('mental-health', 'wellness'),
    ('metal', 'heavymetal'),
    ('metal', 'metal'),
    ('metal', 'metalmusic'),
    ('metalcore', 'djent'),
    ('metalcore', 'metalcore'),
    ('metalcore', 'modernmetal'),
    ('minimalism', 'art'),
    ('minimalism', 'blackandwhite'),
    ('minimalism', 'cleanhome'),
    ('minimalism', 'declutter'),
    ('minimalism', 'homedecor'),
    ('minimalism', 'homeorganization'),
    ('minimalism', 'intentionalliving'),
    ('minimalism', 'minimalism'),
    ('minimalism', 'minimalist'),
    ('minimalism', 'monochrome'),
    ('minimalism', 'photography'),
    ('mma', 'bellator'),
    ('mma', 'grappling'),
    ('mma', 'mma'),
    ('mma', 'ufc'),
    ('mobile-gaming', 'androidgames'),
    ('mobile-gaming', 'iosgaming'),
    ('mobile-gaming', 'mobilegames'),
    ('mobile-gaming', 'mobilegaming'),
    ('model-building', 'diorama'),
    ('model-building', 'miniatures'),
    ('model-building', 'modelbuilding'),
    ('model-building', 'scalemodels'),
    ('motorcycles', 'bikelife'),
    ('motorcycles', 'motorcycle'),
    ('motorcycles', 'motorcycles'),
    ('motorcycles', 'riders'),
    ('motorsport', 'motorsport'),
    ('motorsport', 'motorsports'),
    ('motorsport', 'racing'),
    ('movies', 'cinema'),
    ('movies', 'film'),
    ('movies', 'letterboxd'),
    ('movies', 'movies'),
    ('music', 'music'),
    ('music', 'musicians'),
    ('music', 'nowplaying'),
    ('neurodiversity', 'actuallyautistic'),
    ('neurodiversity', 'adhd'),
    ('neurodiversity', 'autism'),
    ('neurodiversity', 'neurodiversity'),
    ('new-wave', '80spop'),
    ('new-wave', 'newwave'),
    ('new-wave', 'synthpop'),
    ('news', 'currentevents'),
    ('news', 'headlines'),
    ('news', 'news'),
    ('nintendo-switch', 'animalcrossing'),
    ('nintendo-switch', 'eshop'),
    ('nintendo-switch', 'gamecollection'),
    ('nintendo-switch', 'indiedev'),
    ('nintendo-switch', 'metroid'),
    ('nintendo-switch', 'nintendo'),
    ('nintendo-switch', 'nintendogaming'),
    ('nintendo-switch', 'nintendoswitch'),
    ('nintendo-switch', 'octopath'),
    ('nintendo-switch', 'retro'),
    ('nintendo-switch', 'switch'),
    ('nintendo-switch', 'zelda'),
    ('nonbinary', 'enby'),
    ('nonbinary', 'genderfluid'),
    ('nonbinary', 'genderqueer'),
    ('nonbinary', 'nonbinary'),
    ('nutrition', 'cooking'),
    ('nutrition', 'diet'),
    ('nutrition', 'dietitian'),
    ('nutrition', 'fitness'),
    ('nutrition', 'food'),
    ('nutrition', 'foodscience'),
    ('nutrition', 'guthealth'),
    ('nutrition', 'health'),
    ('nutrition', 'healthyeating'),
    ('nutrition', 'macros'),
    ('nutrition', 'nutrition'),
    ('nutrition', 'protein'),
    ('nutrition', 'vitamins'),
    ('nutrition', 'wellness'),
    ('open-source', 'foss'),
    ('open-source', 'github'),
    ('open-source', 'open'),
    ('open-source', 'opensource'),
    ('opera', 'libretto'),
    ('opera', 'opera'),
    ('opera', 'operahouse'),
    ('opera', 'soprano'),
    ('paganism', 'animism'),
    ('paganism', 'divination'),
    ('paganism', 'heathen'),
    ('paganism', 'hermeticism'),
    ('paganism', 'magick'),
    ('paganism', 'occultism'),
    ('paganism', 'occultsky'),
    ('paganism', 'pagan'),
    ('paganism', 'paganism'),
    ('paganism', 'pagansky'),
    ('paganism', 'tarot'),
    ('paganism', 'wicca'),
    ('paganism', 'witch'),
    ('paganism', 'witchcraft'),
    ('paganism', 'witchsky'),
    ('pansexual', 'pan'),
    ('pansexual', 'panpride'),
    ('pansexual', 'pansexual'),
    ('parenting', 'dadlife'),
    ('parenting', 'momlife'),
    ('parenting', 'parenting'),
    ('pc-gaming', 'gamedev'),
    ('pc-gaming', 'gamer'),
    ('pc-gaming', 'gaming'),
    ('pc-gaming', 'hardware'),
    ('pc-gaming', 'linuxgaming'),
    ('pc-gaming', 'master race'),
    ('pc-gaming', 'pc'),
    ('pc-gaming', 'pcbuild'),
    ('pc-gaming', 'pcgames'),
    ('pc-gaming', 'pcgaming'),
    ('pc-gaming', 'pcgamingmastodon'),
    ('pc-gaming', 'rog'),
    ('pc-gaming', 'steam'),
    ('photography', 'believeinfilm'),
    ('photography', 'photo'),
    ('photography', 'photographer'),
    ('photography', 'photography'),
    ('playstation', 'playstation'),
    ('playstation', 'playstation5'),
    ('playstation', 'ps4'),
    ('playstation', 'ps5'),
    ('poker', 'poker'),
    ('poker', 'pokerlife'),
    ('poker', 'wsop'),
    ('politics', 'government'),
    ('politics', 'policy'),
    ('politics', 'politics'),
    ('polyamory', 'consensualnonmonogamy'),
    ('polyamory', 'enm'),
    ('polyamory', 'ethicalnonmonogamy'),
    ('polyamory', 'nonmonogamy'),
    ('polyamory', 'openrelationships'),
    ('polyamory', 'poly'),
    ('polyamory', 'polyamorous'),
    ('polyamory', 'polyamory'),
    ('polyamory', 'polycule'),
    ('polyamory', 'queer'),
    ('polyamory', 'romance'),
    ('polyamory', 'romanticlandia'),
    ('polyamory', 'swinging'),
    ('pop', 'pop'),
    ('pop', 'popmusic'),
    ('pop', 'poptimism'),
    ('pop-culture', 'entertainment'),
    ('pop-culture', 'fandom'),
    ('pop-culture', 'popculture'),
    ('pop-punk', 'easycore'),
    ('pop-punk', 'poppunk'),
    ('pop-punk', 'poppunkers'),
    ('post-hardcore', 'phc'),
    ('post-hardcore', 'posthardcore'),
    ('post-hardcore', 'swancore'),
    ('post-punk', 'coldwave'),
    ('post-punk', 'deathrock'),
    ('post-punk', 'postpunk'),
    ('pottery', 'ceramics'),
    ('pottery', 'handmade'),
    ('pottery', 'pottery'),
    ('pottery', 'potterylife'),
    ('pregnancy', 'expecting'),
    ('pregnancy', 'pregnancy'),
    ('pregnancy', 'pregnant'),
    ('pregnancy', 'ttc'),
    ('prog-metal', 'progmetal'),
    ('prog-metal', 'progressivemetal'),
    ('prog-metal', 'techdeath'),
    ('programming', 'coding'),
    ('programming', 'datascience'),
    ('programming', 'dev'),
    ('programming', 'golang'),
    ('programming', 'java'),
    ('programming', 'javascript'),
    ('programming', 'linux'),
    ('programming', 'machinelearning'),
    ('programming', 'programming'),
    ('programming', 'python'),
    ('programming', 'reactjs'),
    ('programming', 'rust'),
    ('programming', 'software'),
    ('programming', 'webdev'),
    ('psych-rock', 'krautrock'),
    ('psych-rock', 'psych'),
    ('psych-rock', 'psychedelic'),
    ('psych-rock', 'psychrock'),
    ('punk', 'crustpunk'),
    ('punk', 'hardcore'),
    ('punk', 'metal'),
    ('punk', 'music'),
    ('punk', 'newwave'),
    ('punk', 'postpunk'),
    ('punk', 'punk'),
    ('punk', 'punkmusic'),
    ('punk', 'punkrock'),
    ('punk', 'punks'),
    ('punk', 'rock'),
    ('punk', 'ska'),
    ('punk', 'skapunk'),
    ('punk', 'streetpunk'),
    ('puzzles', 'crossword'),
    ('puzzles', 'jigsawpuzzles'),
    ('puzzles', 'puzzlehunt'),
    ('puzzles', 'puzzles'),
    ('python', 'django'),
    ('python', 'pydata'),
    ('python', 'python'),
    ('python', 'python3'),
    ('rats', 'petrats'),
    ('rats', 'rats'),
    ('rats', 'ratsofinstagram'),
    ('rats', 'rattit'),
    ('reggae', 'dancehall'),
    ('reggae', 'dub'),
    ('reggae', 'reggae'),
    ('reggae', 'soundsystem'),
    ('reggaeton', 'latinurban'),
    ('reggaeton', 'reggaeton'),
    ('reggaeton', 'urbano'),
    ('reptiles', 'amphibians'),
    ('reptiles', 'herpetology'),
    ('reptiles', 'reptiles'),
    ('reptiles', 'reptilesofinstagram'),
    ('retro-gaming', 'amiga'),
    ('retro-gaming', 'arcade'),
    ('retro-gaming', 'crt'),
    ('retro-gaming', 'crtgaming'),
    ('retro-gaming', 'emulation'),
    ('retro-gaming', 'gamecollection'),
    ('retro-gaming', 'nes'),
    ('retro-gaming', 'pixelart'),
    ('retro-gaming', 'retro'),
    ('retro-gaming', 'retrocomputing'),
    ('retro-gaming', 'retrogames'),
    ('retro-gaming', 'retrogaming'),
    ('retro-gaming', 'sega'),
    ('retro-gaming', 'snes'),
    ('rnb', 'randb'),
    ('rnb', 'rnb'),
    ('rnb', 'rnbmusic'),
    ('robotics', 'automation'),
    ('robotics', 'mechatronics'),
    ('robotics', 'robotics'),
    ('robotics', 'robots'),
    ('rock', 'rock'),
    ('rock', 'rockandroll'),
    ('rock', 'rocknroll'),
    ('rockabilly', 'psychobilly'),
    ('rockabilly', 'rockabilly'),
    ('rockabilly', 'rootsrock'),
    ('rpgs', 'boardgames'),
    ('rpgs', 'cardgames'),
    ('rpgs', 'dnd'),
    ('rpgs', 'dungeonsanddragons'),
    ('rpgs', 'gamer'),
    ('rpgs', 'games'),
    ('rpgs', 'pathfinder'),
    ('rpgs', 'rpg'),
    ('rpgs', 'rpgpdfspotlight'),
    ('rpgs', 'storygames'),
    ('rpgs', 'ttrpg'),
    ('rpgs', 'ttrpgs'),
    ('rugby', 'rugby'),
    ('rugby', 'rugbyleague'),
    ('rugby', 'rugbyunion'),
    ('rugby', 'sixnations'),
    ('running', 'runner'),
    ('running', 'runnersofbluesky'),
    ('running', 'running'),
    ('running', 'trailrunning'),
    ('rust', 'ai'),
    ('rust', 'cargo'),
    ('rust', 'foss'),
    ('rust', 'github'),
    ('rust', 'infosec'),
    ('rust', 'linux'),
    ('rust', 'opensource'),
    ('rust', 'programming'),
    ('rust', 'python'),
    ('rust', 'rust'),
    ('rust', 'rustlang'),
    ('rust', 'software'),
    ('rust', 'webdev'),
    ('sci-fi', 'asimov'),
    ('sci-fi', 'booksky'),
    ('sci-fi', 'fantasy'),
    ('sci-fi', 'reading'),
    ('sci-fi', 'sciencefiction'),
    ('sci-fi', 'scifi'),
    ('sci-fi', 'scifibooks'),
    ('sci-fi', 'sff'),
    ('sci-fi', 'spaceopera'),
    ('sci-fi', 'speculative'),
    ('sci-fi', 'speculativefiction'),
    ('sci-fi', 'starwars'),
    ('sci-fi', 'starwarsbooks'),
    ('science', 'research'),
    ('science', 'scicomm'),
    ('science', 'science'),
    ('science', 'sciencetwitter'),
    ('scuba', 'diving'),
    ('scuba', 'padi'),
    ('scuba', 'scuba'),
    ('scuba', 'scubadiving'),
    ('sewing', 'handmade'),
    ('sewing', 'patternmaking'),
    ('sewing', 'sewing'),
    ('sewing', 'sewist'),
    ('shoegaze', 'dreampop'),
    ('shoegaze', 'gazegaze'),
    ('shoegaze', 'shoegaze'),
    ('ska', '2tone'),
    ('ska', 'hardcore'),
    ('ska', 'metal'),
    ('ska', 'oi'),
    ('ska', 'punk'),
    ('ska', 'punkrock'),
    ('ska', 'punksky'),
    ('ska', 'reggae'),
    ('ska', 'rocksteady'),
    ('ska', 'ska'),
    ('ska', 'ska2tone'),
    ('ska', 'skacore'),
    ('ska', 'skapunk'),
    ('ska', 'twotone'),
    ('skateboarding', 'skate'),
    ('skateboarding', 'skateboard'),
    ('skateboarding', 'skateboarding'),
    ('skateboarding', 'skatelife'),
    ('skiing', 'alpineskiing'),
    ('skiing', 'backcountry'),
    ('skiing', 'ski'),
    ('skiing', 'skiing'),
    ('skincare', 'skincare'),
    ('skincare', 'skincareaddiction'),
    ('skincare', 'skincareroutine'),
    ('snakes', 'snake'),
    ('snakes', 'snakekeeping'),
    ('snakes', 'snakes'),
    ('snakes', 'snek'),
    ('snowboarding', 'powday'),
    ('snowboarding', 'snowboard'),
    ('snowboarding', 'snowboarding'),
    ('soccer', 'epl'),
    ('soccer', 'football'),
    ('soccer', 'laliga'),
    ('soccer', 'mls'),
    ('soccer', 'soccer'),
    ('soul', 'motown'),
    ('soul', 'soul'),
    ('soul', 'soulmusic'),
    ('space', 'astronomy'),
    ('space', 'astrophotography'),
    ('space', 'galaxy'),
    ('space', 'nasa'),
    ('space', 'nightsky'),
    ('space', 'science'),
    ('space', 'space'),
    ('space', 'spaceflight'),
    ('space', 'spacex'),
    ('space', 'stargazing'),
    ('space', 'stars'),
    ('space', 'telescope'),
    ('speedrunning', 'gdq'),
    ('speedrunning', 'speedrun'),
    ('speedrunning', 'speedrunning'),
    ('spiders', 'arachnids'),
    ('spiders', 'spiderbro'),
    ('spiders', 'spiders'),
    ('spiders', 'tarantulas'),
    ('spirituality', 'consciousness'),
    ('spirituality', 'faith'),
    ('spirituality', 'god'),
    ('spirituality', 'innerwork'),
    ('spirituality', 'manifestation'),
    ('spirituality', 'meditation'),
    ('spirituality', 'mindfulness'),
    ('spirituality', 'soul'),
    ('spirituality', 'spiritual'),
    ('spirituality', 'spiritualawakening'),
    ('spirituality', 'spiritualgrowth'),
    ('spirituality', 'spirituality'),
    ('spirituality', 'yoga'),
    ('sports', 'athletics'),
    ('sports', 'sports'),
    ('surfing', 'surf'),
    ('surfing', 'surfing'),
    ('surfing', 'surflife'),
    ('surfing', 'waves'),
    ('sustainability', 'cleanenergy'),
    ('sustainability', 'climate'),
    ('sustainability', 'climateaction'),
    ('sustainability', 'climatechange'),
    ('sustainability', 'eco'),
    ('sustainability', 'environment'),
    ('sustainability', 'greenenergy'),
    ('sustainability', 'greenliving'),
    ('sustainability', 'recycling'),
    ('sustainability', 'renewableenergy'),
    ('sustainability', 'sustainability'),
    ('sustainability', 'sustainableliving'),
    ('swimming', 'openwater'),
    ('swimming', 'swimlife'),
    ('swimming', 'swimming'),
    ('synthwave', 'outrun'),
    ('synthwave', 'retrowave'),
    ('synthwave', 'synthwave'),
    ('tabletop', 'battlemech'),
    ('tabletop', 'boardgames'),
    ('tabletop', 'boardgaming'),
    ('tabletop', 'dnd'),
    ('tabletop', 'dndminiatures'),
    ('tabletop', 'fantasy'),
    ('tabletop', 'miniatures'),
    ('tabletop', 'rpg'),
    ('tabletop', 'tabletop'),
    ('tabletop', 'tabletopgames'),
    ('tabletop', 'ttrpg'),
    ('tabletop', 'wargames'),
    ('tabletop', 'wargaming'),
    ('tattoos', 'alt'),
    ('tattoos', 'alternative'),
    ('tattoos', 'bodymodification'),
    ('tattoos', 'inked'),
    ('tattoos', 'pierced'),
    ('tattoos', 'piercing'),
    ('tattoos', 'piercings'),
    ('tattoos', 'tattoo'),
    ('tattoos', 'tattooart'),
    ('tattoos', 'tattoos'),
    ('tattoos', 'tattoosister'),
    ('tattoos', 'tattoosky'),
    ('tea', 'chinesetea'),
    ('tea', 'coffee'),
    ('tea', 'gongfutea'),
    ('tea', 'infuser'),
    ('tea', 'japanesetea'),
    ('tea', 'matcha'),
    ('tea', 'tea'),
    ('tea', 'teacup'),
    ('tea', 'teapot'),
    ('tea', 'teasky'),
    ('tea', 'teatime'),
    ('tech-news', 'tech'),
    ('tech-news', 'technews'),
    ('tech-news', 'technology'),
    ('tech-news', 'techtwitter'),
    ('techno', 'detroittechno'),
    ('techno', 'techno'),
    ('techno', 'technomusic'),
    ('tennis', 'atp'),
    ('tennis', 'rolandgarros'),
    ('tennis', 'tennis'),
    ('tennis', 'wta'),
    ('theater', 'broadway'),
    ('theater', 'musicals'),
    ('theater', 'theater'),
    ('theater', 'theatre'),
    ('thrash', 'speedmetal'),
    ('thrash', 'thrash'),
    ('thrash', 'thrashmetal'),
    ('thrifting', 'clothing'),
    ('thrifting', 'fashion'),
    ('thrifting', 'goodwill'),
    ('thrifting', 'preloved'),
    ('thrifting', 'secondhand'),
    ('thrifting', 'shopping'),
    ('thrifting', 'shopsmall'),
    ('thrifting', 'thrift'),
    ('thrifting', 'thrifted'),
    ('thrifting', 'thrifthaul'),
    ('thrifting', 'thrifting'),
    ('thrifting', 'thriftstore'),
    ('thrifting', 'upcycle'),
    ('thrifting', 'vintage'),
    ('thrifting', 'vinted'),
    ('tiny-houses', 'architecture'),
    ('tiny-houses', 'caravan'),
    ('tiny-houses', 'containerliving'),
    ('tiny-houses', 'designs'),
    ('tiny-houses', 'logcabin'),
    ('tiny-houses', 'prefab'),
    ('tiny-houses', 'rainwater'),
    ('tiny-houses', 'smallspaces'),
    ('tiny-houses', 'solarpanels'),
    ('tiny-houses', 'tinyhome'),
    ('tiny-houses', 'tinyhomelife'),
    ('tiny-houses', 'tinyhouse'),
    ('tiny-houses', 'tinyhouses'),
    ('trading-cards', 'mtg'),
    ('trading-cards', 'pokemon'),
    ('trading-cards', 'tcg'),
    ('trading-cards', 'tradingcards'),
    ('trains', 'rail'),
    ('trains', 'railfan'),
    ('trains', 'trains'),
    ('trains', 'trainspotting'),
    ('transgender', 'trans'),
    ('transgender', 'transgender'),
    ('transgender', 'transisbeautiful'),
    ('transgender', 'transrights'),
    ('travel', 'travel'),
    ('travel', 'travelphotography'),
    ('travel', 'wanderlust'),
    ('triathlon', 'ironman'),
    ('triathlon', 'swimbikerun'),
    ('triathlon', 'triathlon'),
    ('ultimate', 'ultimate'),
    ('ultimate', 'ultimatefrisbee'),
    ('ultimate', 'ultimatenation'),
    ('unions', 'labor'),
    ('unions', 'unionize'),
    ('unions', 'unions'),
    ('unions', 'workersrights'),
    ('vanlife', 'campervan'),
    ('vanlife', 'camping'),
    ('vanlife', 'campinglife'),
    ('vanlife', 'motorhome'),
    ('vanlife', 'offgrid'),
    ('vanlife', 'outdoors'),
    ('vanlife', 'roadtrip'),
    ('vanlife', 'rv'),
    ('vanlife', 'rvlife'),
    ('vanlife', 'skoolie'),
    ('vanlife', 'travel'),
    ('vanlife', 'vanconversion'),
    ('vanlife', 'vanlife'),
    ('vanlife', 'vanlifedreams'),
    ('vegan', 'animalrights'),
    ('vegan', 'crueltyfree'),
    ('vegan', 'dairyfree'),
    ('vegan', 'foodsky'),
    ('vegan', 'govegan'),
    ('vegan', 'plantbased'),
    ('vegan', 'recipes'),
    ('vegan', 'vegan'),
    ('vegan', 'veganfood'),
    ('vegan', 'veganism'),
    ('vegan', 'veganrecipes'),
    ('vegan', 'vegansky'),
    ('vegan', 'vegetarian'),
    ('vegetarian', 'meatless'),
    ('vegetarian', 'vegetarian'),
    ('vegetarian', 'vegetarianrecipes'),
    ('vegetarian', 'veggie'),
    ('vinyl-records', 'collection'),
    ('vinyl-records', 'hifi'),
    ('vinyl-records', 'hiphop'),
    ('vinyl-records', 'jazz'),
    ('vinyl-records', 'nowplaying'),
    ('vinyl-records', 'nowspinning'),
    ('vinyl-records', 'recordplayer'),
    ('vinyl-records', 'records'),
    ('vinyl-records', 'turntable'),
    ('vinyl-records', 'vinyl'),
    ('vinyl-records', 'vinylcollection'),
    ('vinyl-records', 'vinylcommunity'),
    ('vinyl-records', 'vinylrecords'),
    ('volleyball', 'beachvolleyball'),
    ('volleyball', 'ncaavb'),
    ('volleyball', 'volleyball'),
    ('vr-gaming', 'quest'),
    ('vr-gaming', 'virtualreality'),
    ('vr-gaming', 'vr'),
    ('vr-gaming', 'vrgaming'),
    ('webdev', 'accessibility'),
    ('webdev', 'ai'),
    ('webdev', 'coding'),
    ('webdev', 'css'),
    ('webdev', 'development'),
    ('webdev', 'frontend'),
    ('webdev', 'html'),
    ('webdev', 'javascript'),
    ('webdev', 'opensource'),
    ('webdev', 'programming'),
    ('webdev', 'typescript'),
    ('webdev', 'webdesign'),
    ('webdev', 'webdev'),
    ('webdev', 'webdevelopment'),
    ('weightlifting', 'lifting'),
    ('weightlifting', 'powerlifting'),
    ('weightlifting', 'strengthtraining'),
    ('weightlifting', 'weightlifting'),
    ('whales', 'orca'),
    ('whales', 'whale'),
    ('whales', 'whales'),
    ('whales', 'whalesong'),
    ('wildlife', 'nature'),
    ('wildlife', 'naturephotography'),
    ('wildlife', 'wildlife'),
    ('wildlife', 'wildlifephotography'),
    ('wine', 'naturalwine'),
    ('wine', 'sommelier'),
    ('wine', 'wine'),
    ('wine', 'winelover'),
    ('woodworking', 'carpentry'),
    ('woodworking', 'cnc'),
    ('woodworking', 'construction'),
    ('woodworking', 'diy'),
    ('woodworking', 'handmade'),
    ('woodworking', 'homeimprovement'),
    ('woodworking', 'joinery'),
    ('woodworking', 'powertools'),
    ('woodworking', 'tools'),
    ('woodworking', 'wood'),
    ('woodworking', 'woodcarving'),
    ('woodworking', 'woodwork'),
    ('woodworking', 'woodworker'),
    ('woodworking', 'woodworking'),
    ('worldnews', 'geopolitics'),
    ('worldnews', 'international'),
    ('worldnews', 'worldnews'),
    ('wrestling', 'aew'),
    ('wrestling', 'prowrestling'),
    ('wrestling', 'wrestling'),
    ('wrestling', 'wwe'),
    ('writing', 'amwriting'),
    ('writing', 'poetry'),
    ('writing', 'writing'),
    ('writing', 'writingcommunity'),
    ('xbox', 'gamepass'),
    ('xbox', 'seriesx'),
    ('xbox', 'xbox'),
    ('xbox', 'xboxgamepass'),
    ('yoga', 'asana'),
    ('yoga', 'breathwork'),
    ('yoga', 'fitness'),
    ('yoga', 'flexibility'),
    ('yoga', 'meditation'),
    ('yoga', 'mindfulness'),
    ('yoga', 'namaste'),
    ('yoga', 'pilates'),
    ('yoga', 'wellness'),
    ('yoga', 'workout'),
    ('yoga', 'yoga'),
    ('yoga', 'yogaeveryday'),
    ('yoga', 'yogalife'),
    ('zero-waste', 'byo'),
    ('zero-waste', 'circularreconomy'),
    ('zero-waste', 'climatechange'),
    ('zero-waste', 'ecofriendly'),
    ('zero-waste', 'foodwaste'),
    ('zero-waste', 'lowwaste'),
    ('zero-waste', 'minimalism'),
    ('zero-waste', 'plasticfree'),
    ('zero-waste', 'refill'),
    ('zero-waste', 'refuse'),
    ('zero-waste', 'reuse'),
    ('zero-waste', 'sustainability'),
    ('zero-waste', 'sustainableliving'),
    ('zero-waste', 'zerowaste')
) AS v(topic, kterm)
WHERE NOT EXISTS (
    SELECT 1 FROM appview_feed_settings WHERE key = 'topic_related_seed'
)
ON CONFLICT DO NOTHING;

-- No apply-time backfill here on purpose: at migration-apply time
-- (run_migrations, before the boot seed) there are no claim rows yet, so a
-- recompute would insert nothing. The one-time backfill for posts stored
-- before this migration is flagged by the boot vocabulary seed
-- (feedgen.rs -> seed_confidence_vocab): when it publishes new claim rows
-- (or claims exist with empty post_topic_admits) it sets the
-- 'topic_admits_backfill' flag, and the chunked driver
-- (backfill_topic_admits_chunked, spawned by main.rs after the listener
-- binds) recomputes the uri space and deletes the flag on success (kept on
-- error, retried next boot); kw repair also auto-recomputes.
-- Later recomputes are manual: SELECT appview_backfill_topic_admits(<topic>);
-- (or omit the arg for a full recompute).

INSERT INTO appview_feed_settings (key, value)
VALUES ('topic_related_seed', '2026-12-15')
ON CONFLICT (key) DO NOTHING;

-- One trigger per event: transition tables are not allowed on multi-event
-- triggers, and each event may only reference its own transition relation.
DROP TRIGGER IF EXISTS appview_post_tags_admits ON appview_post_tags;
DROP TRIGGER IF EXISTS appview_post_tags_admits_ins ON appview_post_tags;
DROP TRIGGER IF EXISTS appview_post_tags_admits_upd ON appview_post_tags;
DROP TRIGGER IF EXISTS appview_post_tags_admits_del ON appview_post_tags;
CREATE TRIGGER appview_post_tags_admits_ins
    AFTER INSERT ON appview_post_tags
    REFERENCING NEW TABLE AS new_rows
    FOR EACH STATEMENT
    EXECUTE FUNCTION appview_eval_topic_admits_stmt();
CREATE TRIGGER appview_post_tags_admits_upd
    AFTER UPDATE ON appview_post_tags
    REFERENCING NEW TABLE AS new_rows OLD TABLE AS old_rows
    FOR EACH STATEMENT
    EXECUTE FUNCTION appview_eval_topic_admits_stmt();
CREATE TRIGGER appview_post_tags_admits_del
    AFTER DELETE ON appview_post_tags
    REFERENCING OLD TABLE AS old_rows
    FOR EACH STATEMENT
    EXECUTE FUNCTION appview_eval_topic_admits_stmt();

DROP TRIGGER IF EXISTS appview_posts_admits_row ON appview_posts;
CREATE TRIGGER appview_posts_admits_row
    AFTER INSERT OR UPDATE OF text, labels, embeds ON appview_posts
    FOR EACH ROW
    EXECUTE FUNCTION appview_posts_admits_row_fn();

-- Post→tag sync for edits that carry a changed tags[] (the AP tags field)
-- without touching text/labels/embeds: 064's extractor only fires on
-- text/labels/embeds, so without this the tags[]-only change would leave
-- stale tag rows and never re-evaluate admission. Normalizes in SQL
-- (lower(trim(both '#'))) the same way ingest_note normalizes tags in Rust,
-- and the trailing INSERT uses INSERT ... SELECT unnest($2) ... ON CONFLICT
-- DO NOTHING - i.e. the tag-array rows (belt-and-braces under sync's
-- INSERT; keep both). Row deletes are the tags[]-only analogue of the row
-- fn's text sweep: rows not in p_tags and not in the post text go. kw:
-- rows are keyword claims, never touched. Everything fail-soft: tag
-- hygiene and admits must never break ingest.
CREATE OR REPLACE FUNCTION appview_sync_post_tags(p_uri text, p_tags text[])
RETURNS void AS $$
BEGIN
    -- Lock order (deadlock contract): advisory FIRST, before the tag
    -- rewrite below (same order as appview_posts_admits_del_fn and the
    -- recompute functions; the nested statement-trigger evals re-enter the
    -- same advisory in this transaction).
    PERFORM pg_advisory_xact_lock(1230640);
    DELETE FROM appview_post_tags
    WHERE uri = p_uri
      AND tag NOT LIKE 'kw:%'
      AND NOT EXISTS (SELECT 1 FROM unnest(p_tags) AS g WHERE lower(trim(both '#' FROM g)) = tag)
      AND NOT EXISTS (
          SELECT 1 FROM regexp_matches(coalesce((SELECT text FROM appview_posts WHERE uri = p_uri), ''), '#([A-Za-z0-9_]+)', 'g') AS m
          WHERE lower(m[1]) = tag
      );
    INSERT INTO appview_post_tags (tag, uri, created_at)
    SELECT lower(trim(both '#' FROM unnest(coalesce(p_tags, '{}'::text[])))), p_uri, COALESCE((SELECT created_at FROM appview_posts WHERE uri = p_uri), now())
    ON CONFLICT DO NOTHING;
    PERFORM appview_eval_topic_admits(p_uri);
EXCEPTION WHEN OTHERS THEN
    -- Fail-soft contract: the admits machinery must never break ingest.
    RAISE WARNING 'appview_sync_post_tags skipped for %: %', p_uri, SQLERRM;
END
$$ LANGUAGE plpgsql;

-- Delete-cleanup trigger on appview_posts AFTER DELETE (row level): a gone
-- post must not leave tag rows or admit rows behind. Deleting the tag rows
-- fires appview_post_tags_admits_del -> eval, whose claims CTE finds no
-- row for the gone uri -> eval deletes its admit rows; the explicit admits
-- DELETE below is belt-and-braces. Both fail-soft.
CREATE OR REPLACE FUNCTION appview_posts_admits_del_fn() RETURNS trigger AS $$
BEGIN
    -- Lock order (deadlock contract): advisory FIRST, before the child-row
    -- deletes below. This trigger runs inside the deleting transaction
    -- while it holds row locks on `appview_posts`; taking the advisory
    -- before touching `appview_post_tags` / `post_topic_admits` keeps the
    -- canonical advisory -> table order against the recompute functions
    -- (observed deadlock: a cleanup held child rows while a nested eval
    -- queued on the advisory that a chunked recompute held while walking
    -- those very rows). Re-entrant for nested evals in the same tx.
    PERFORM pg_advisory_xact_lock(1230640);
    DELETE FROM appview_post_tags WHERE uri = OLD.uri;
    DELETE FROM post_topic_admits WHERE uri = OLD.uri;
    RETURN OLD;
EXCEPTION WHEN OTHERS THEN
    -- Fail-soft contract: cleanup must never break a delete.
    RAISE WARNING 'appview_posts_admits_del_fn skipped for %: %', OLD.uri, SQLERRM;
    RETURN OLD;
END
$$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS appview_posts_admits_del ON appview_posts;
CREATE TRIGGER appview_posts_admits_del
    AFTER DELETE ON appview_posts
    FOR EACH ROW
    EXECUTE FUNCTION appview_posts_admits_del_fn();

-- Advisory gate (deadlock contract): every statement that deletes or updates
-- `appview_posts` (admission-relevant columns) or `appview_post_tags` must
-- hold the topic-admit advisory BEFORE the statement takes any row locks.
-- Row triggers cannot guarantee this: ON DELETE CASCADE locks child rows
-- (tags/admits) during the parent statement, before any trigger body runs,
-- so a trigger-body advisory is still late (observed deadlock: cleanup
-- deletes held child rows while their nested eval queued on the advisory
-- that a chunked recompute held while walking those very rows). BEFORE
-- STATEMENT runs before all row locks, making every caller (test cleanups,
-- ingest deletes, ad-hoc psql) advisory-first against the recompute
-- functions. Counter-only updates are exempt (column list) so engagement
-- hot paths never touch the advisory; INSERTs are exempt because they only
-- lock new rows, which cannot invert with the advisory walkers.
CREATE OR REPLACE FUNCTION appview_topic_admit_gate() RETURNS trigger AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(1230640);
    RETURN NULL;
END
$$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS appview_posts_admit_gate ON appview_posts;
CREATE TRIGGER appview_posts_admit_gate
    BEFORE DELETE OR UPDATE OF uri, text, labels, embeds ON appview_posts
    FOR EACH STATEMENT
    EXECUTE FUNCTION appview_topic_admit_gate();

DROP TRIGGER IF EXISTS appview_post_tags_admit_gate ON appview_post_tags;
CREATE TRIGGER appview_post_tags_admit_gate
    BEFORE DELETE OR UPDATE ON appview_post_tags
    FOR EACH STATEMENT
    EXECUTE FUNCTION appview_topic_admit_gate();

-- Same gate on the remaining admission-vocabulary tables (the contract
-- covers nsfs/kterms/admits/tags alike): direct DELETE/UPDATE on admits
-- rows (e.g. test cleanups) or vocabulary rows must queue on the advisory
-- before locking, against recompute functions that walk them while holding
-- it. INSERT stays exempt (new rows cannot block an advisory holder).
DROP TRIGGER IF EXISTS post_topic_admits_admit_gate ON post_topic_admits;
CREATE TRIGGER post_topic_admits_admit_gate
    BEFORE DELETE OR UPDATE ON post_topic_admits
    FOR EACH STATEMENT
    EXECUTE FUNCTION appview_topic_admit_gate();

DROP TRIGGER IF EXISTS topic_key_terms_admit_gate ON topic_key_terms;
CREATE TRIGGER topic_key_terms_admit_gate
    BEFORE DELETE OR UPDATE ON topic_key_terms
    FOR EACH STATEMENT
    EXECUTE FUNCTION appview_topic_admit_gate();

DROP TRIGGER IF EXISTS appview_nsfw_tags_admit_gate ON appview_nsfw_tags;
CREATE TRIGGER appview_nsfw_tags_admit_gate
    BEFORE DELETE OR UPDATE ON appview_nsfw_tags
    FOR EACH STATEMENT
    EXECUTE FUNCTION appview_topic_admit_gate();

DROP TRIGGER IF EXISTS appview_adult_domains_admit_gate ON appview_adult_domains;
CREATE TRIGGER appview_adult_domains_admit_gate
    BEFORE DELETE OR UPDATE ON appview_adult_domains
    FOR EACH STATEMENT
    EXECUTE FUNCTION appview_topic_admit_gate();

-- Rule (c) loosened to cross-topic-key-only rejection (issue #103
-- starvation fix): the CREATE OR REPLACE function bodies above already
-- swap in on every boot, but post_topic_admits rows computed under the old
-- rule are stale until recomputed — publish the chunked driver's work-order
-- flag exactly once so backfill_topic_admits_chunked recomputes the uri
-- space on the next boot (deletes the flag on success, keeps it on error
-- for retry). The guard row makes repeated applies idempotent: without it
-- this INSERT would re-flag a full recompute after every successful boot.
DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM appview_feed_settings
        WHERE key = 'rule_c_cross_topic_key_reseeded'
    ) THEN
        INSERT INTO appview_feed_settings (key, value)
        VALUES ('rule_c_cross_topic_key_reseeded', '2026-12-16'),
               ('topic_admits_backfill', 'pending')
        ON CONFLICT (key) DO NOTHING;
    END IF;
END
$$;

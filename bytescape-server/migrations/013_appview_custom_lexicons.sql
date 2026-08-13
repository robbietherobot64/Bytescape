-- Migration 013: AppView custom-lexicon indexing (BYTES-49)
--
-- The AppView indexes custom-lexicon collections from the firehose into
-- denormalized tables:
--   com.bytescape.archive.post          → archive_posts          (vault)
--   community.lexicon.calendar.event    → events                 (events)
--   community.lexicon.calendar.rsvp     → event_rsvps            (events)
--   com.bytescape.exchange.listing      → exchange_listings      (marketplace)
--   space.bytescape.space               → spaces                 (groups)
--   space.bytescape.member              → space_members          (groups)
--   space.bytescape.room                → rooms                  (groups)
--   space.bytescape.message             → room_messages          (groups)
--
-- Those tables are created by migrations 005-008; this migration adds the
-- indexes that make collection-scoped queries fast and backfills any records
-- that were indexed into pds_indexed_records before this migration ran.
-- The firehose consumer (appview/firehose_consumer.rs +
-- appview/lexicons.rs) keeps the tables current after startup.

-- ============================================================================
-- Vault: com.bytescape.archive.post → archive_posts
-- ============================================================================
CREATE INDEX IF NOT EXISTS idx_archive_posts_uri ON archive_posts(uri);
CREATE INDEX IF NOT EXISTS idx_archive_posts_created_at ON archive_posts(created_at DESC);

-- ============================================================================
-- Events: community.lexicon.calendar.event/rsvp → events/event_rsvps
-- ============================================================================
CREATE INDEX IF NOT EXISTS idx_events_created_at ON events(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_event_rsvps_created_at ON event_rsvps(created_at DESC);

-- ============================================================================
-- Marketplace: com.bytescape.exchange.listing → exchange_listings
-- ============================================================================
CREATE INDEX IF NOT EXISTS idx_exchange_listings_created_at ON exchange_listings(created_at DESC);

-- ============================================================================
-- Groups: space.bytescape.* → spaces/space_members/rooms/room_messages
-- ============================================================================
CREATE INDEX IF NOT EXISTS idx_spaces_uri ON spaces(uri);
CREATE INDEX IF NOT EXISTS idx_spaces_created_at ON spaces(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_rooms_created_at ON rooms(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_room_messages_author_did ON room_messages(author_did);

-- ============================================================================
-- Backfill: index records that predate the denormalized-lexicon consumer.
-- Extracts fields from the stored JSON and upserts into the same tables the
-- consumer writes. `createdAt` falls back to the record's indexed_at when the
-- record carries no timestamp.
-- ============================================================================
INSERT INTO archive_posts (uri, cid, author_did, source_platform, content_text, content_html, media_urls, original_ts, original_url, import_batch_id, created_at, indexed_at)
SELECT 'at://' || did || '/' || collection || '/' || rkey,
       cid,
       did,
       COALESCE(value_json->>'sourcePlatform', value_json->>'platform', 'unknown'),
       value_json->>'text',
       value_json->>'html',
       COALESCE(
           (SELECT array_agg(elem::text) FROM jsonb_array_elements(value_json->'media') AS t(elem)),
           (SELECT array_agg(elem::text) FROM jsonb_array_elements(value_json->'mediaUrls') AS t(elem))
       ),
       (value_json->>'originalTs')::timestamptz,
       value_json->>'originalUrl',
       value_json->>'importBatchId',
       COALESCE((value_json->>'createdAt')::timestamptz, indexed_at),
       indexed_at
FROM pds_indexed_records
WHERE collection = 'com.bytescape.archive.post'
ON CONFLICT (uri) DO UPDATE SET
    cid = EXCLUDED.cid,
    content_text = COALESCE(EXCLUDED.content_text, archive_posts.content_text),
    content_html = COALESCE(EXCLUDED.content_html, archive_posts.content_html),
    media_urls = COALESCE(EXCLUDED.media_urls, archive_posts.media_urls),
    indexed_at = EXCLUDED.indexed_at;

INSERT INTO events (uri, cid, author_did, title, description, start_time, end_time, location, image_url, created_at, indexed_at)
SELECT 'at://' || did || '/' || collection || '/' || rkey,
       cid,
       did,
       COALESCE(value_json->>'name', value_json->>'title'),
       value_json->>'description',
       COALESCE((value_json->>'startsAt')::timestamptz, (value_json->>'startTime')::timestamptz, indexed_at),
       COALESCE((value_json->>'endsAt')::timestamptz, (value_json->>'endTime')::timestamptz),
       COALESCE(value_json->'locations'->0, value_json->'location'),
       value_json->>'image',
       COALESCE((value_json->>'createdAt')::timestamptz, indexed_at),
       indexed_at
FROM pds_indexed_records
WHERE collection = 'community.lexicon.calendar.event'
  AND COALESCE(value_json->>'name', value_json->>'title') IS NOT NULL
ON CONFLICT (uri) DO UPDATE SET
    cid = EXCLUDED.cid,
    title = EXCLUDED.title,
    description = COALESCE(EXCLUDED.description, events.description),
    start_time = EXCLUDED.start_time,
    end_time = EXCLUDED.end_time,
    location = COALESCE(EXCLUDED.location, events.location),
    image_url = COALESCE(EXCLUDED.image_url, events.image_url),
    indexed_at = EXCLUDED.indexed_at;

-- An actor can write many rsvp records for the same event (each RSVP change
-- is a new tid-keyed record). Deduplicate to the latest record per
-- (actor, event) before the upsert, or the single INSERT trips Postgres'
-- "ON CONFLICT DO UPDATE cannot affect row a second time".
INSERT INTO event_rsvps (uri, cid, actor_did, event_uri, status, created_at, indexed_at)
SELECT 'at://' || did || '/' || collection || '/' || rkey,
       cid,
       did,
       event_uri,
       CASE status
           WHEN 'interested' THEN 'interested'
           WHEN 'notgoing' THEN 'notgoing'
           WHEN 'not_going' THEN 'notgoing'
           WHEN 'notGoing' THEN 'notgoing'
           ELSE 'going'
       END,
       COALESCE((value_json->>'createdAt')::timestamptz, indexed_at),
       indexed_at
FROM (
    SELECT DISTINCT ON (did, COALESCE(value_json->'subject'->>'uri', value_json->'event'->>'uri'))
           did,
           collection,
           rkey,
           cid,
           COALESCE(value_json->'subject'->>'uri', value_json->'event'->>'uri') AS event_uri,
           value_json->>'status' AS status,
           value_json,
           indexed_at
    FROM pds_indexed_records
    WHERE collection = 'community.lexicon.calendar.rsvp'
      AND COALESCE(value_json->'subject'->>'uri', value_json->'event'->>'uri') IS NOT NULL
    ORDER BY did,
             COALESCE(value_json->'subject'->>'uri', value_json->'event'->>'uri'),
             indexed_at DESC
) sub
ON CONFLICT (actor_did, event_uri) DO UPDATE SET
    status = EXCLUDED.status,
    cid = EXCLUDED.cid,
    indexed_at = EXCLUDED.indexed_at;

INSERT INTO exchange_listings (uri, cid, author_did, title, description, price, category, image_urls, status, created_at, indexed_at)
SELECT 'at://' || did || '/' || collection || '/' || rkey,
       cid,
       did,
       value_json->>'title',
       value_json->>'description',
       value_json->>'price',
       value_json->>'category',
       COALESCE(
           (SELECT array_agg(elem::text) FROM jsonb_array_elements(value_json->'images') AS t(elem)),
           (SELECT array_agg(elem::text) FROM jsonb_array_elements(value_json->'imageUrls') AS t(elem))
       ),
       COALESCE(value_json->>'status', 'active'),
       COALESCE((value_json->>'createdAt')::timestamptz, indexed_at),
       indexed_at
FROM pds_indexed_records
WHERE collection = 'com.bytescape.exchange.listing'
ON CONFLICT (uri) DO UPDATE SET
    cid = EXCLUDED.cid,
    title = COALESCE(EXCLUDED.title, exchange_listings.title),
    description = COALESCE(EXCLUDED.description, exchange_listings.description),
    price = COALESCE(EXCLUDED.price, exchange_listings.price),
    category = COALESCE(EXCLUDED.category, exchange_listings.category),
    image_urls = COALESCE(EXCLUDED.image_urls, exchange_listings.image_urls),
    status = EXCLUDED.status,
    indexed_at = EXCLUDED.indexed_at;

INSERT INTO spaces (uri, cid, author_did, name, description, handle, member_count, created_at, indexed_at)
SELECT 'at://' || did || '/' || collection || '/' || rkey,
       cid,
       did,
       COALESCE(value_json->>'name', value_json->>'title', rkey),
       value_json->>'description',
       value_json->>'handle',
       COALESCE((value_json->>'memberCount')::int, 0),
       COALESCE((value_json->>'createdAt')::timestamptz, indexed_at),
       indexed_at
FROM pds_indexed_records
WHERE collection = 'space.bytescape.space'
ON CONFLICT (uri) DO UPDATE SET
    cid = EXCLUDED.cid,
    name = COALESCE(EXCLUDED.name, spaces.name),
    description = COALESCE(EXCLUDED.description, spaces.description),
    handle = COALESCE(EXCLUDED.handle, spaces.handle),
    member_count = EXCLUDED.member_count,
    indexed_at = EXCLUDED.indexed_at;

INSERT INTO space_members (uri, space_uri, member_did, role, joined_at)
SELECT 'at://' || did || '/' || collection || '/' || rkey,
       value_json->'space'->>'uri',
       did,
       COALESCE(value_json->>'role', 'member'),
       COALESCE((value_json->>'joinedAt')::timestamptz, indexed_at)
FROM pds_indexed_records
WHERE collection = 'space.bytescape.member'
  AND value_json->'space'->>'uri' IS NOT NULL
ON CONFLICT (space_uri, member_did) DO UPDATE SET
    role = EXCLUDED.role;

INSERT INTO rooms (uri, cid, space_uri, author_did, name, description, created_at, indexed_at)
SELECT 'at://' || did || '/' || collection || '/' || rkey,
       cid,
       value_json->'space'->>'uri',
       did,
       COALESCE(value_json->>'name', rkey),
       value_json->>'description',
       COALESCE((value_json->>'createdAt')::timestamptz, indexed_at),
       indexed_at
FROM pds_indexed_records
WHERE collection = 'space.bytescape.room'
  AND value_json->'space'->>'uri' IS NOT NULL
ON CONFLICT (uri) DO UPDATE SET
    cid = EXCLUDED.cid,
    name = COALESCE(EXCLUDED.name, rooms.name),
    description = COALESCE(EXCLUDED.description, rooms.description),
    indexed_at = EXCLUDED.indexed_at;

INSERT INTO room_messages (uri, cid, room_uri, author_did, content, reply_to, created_at, indexed_at)
SELECT 'at://' || did || '/' || collection || '/' || rkey,
       cid,
       value_json->'room'->>'uri',
       did,
       COALESCE(value_json->>'text', value_json->>'content', ''),
       value_json->'replyTo'->>'uri',
       COALESCE((value_json->>'createdAt')::timestamptz, indexed_at),
       indexed_at
FROM pds_indexed_records
WHERE collection = 'space.bytescape.message'
  AND value_json->'room'->>'uri' IS NOT NULL
ON CONFLICT (uri) DO UPDATE SET
    cid = EXCLUDED.cid,
    content = EXCLUDED.content,
    reply_to = COALESCE(EXCLUDED.reply_to, room_messages.reply_to),
    indexed_at = EXCLUDED.indexed_at;

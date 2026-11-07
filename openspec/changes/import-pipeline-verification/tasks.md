# Tasks — import-pipeline-verification

## 1. Decision gates (before apply)

- [x] 1.1 Confirm D1 (boost/reply `action_text` preserved), D2 (contact matching via
      `@user@instance` → "may be on the network"), D3 (fixture-based tests) with the
      user — CONFIRMED 2026-11-06

## 2. Mastodon archive parser

- [x] 2.1 `import_mastodon.rs`: walk `outbox.json` / `likes.json` / `bookmarks.json`,
      extract `Create` (post/reply) and `Announce` (boost) activities → `ParsedPost`
      records with `action_text` and media attachment URLs
- [x] 2.2 Extract contacts from `following.json` / `followers.json` → `ContactEntry`
      with `remote_handle` (`@user@instance`)
- [x] 2.3 Ingest into posts and contacts tables (same as FB/IG); create/update
      `import_sessions` row with `source = 'mastodon'` and counts
- [x] 2.4 Contact matching: normalize `@user@instance`, match against local users
      (handle or instance), create `social_graph_matches` where matched; unmatched
      entries in the "may be on the network" list
- [x] 2.5 `cargo check` + `cargo test` green

## 3. Facebook parser verification

- [x] 3.1 Build fixture Facebook archive ZIP (posts JSON + HTML, one album, friends
      list) with known counts
- [x] 3.2 Test: `parse_facebook_archive_sync` against fixture — assert post count,
      media count, contact count, timestamp range
- [x] 3.3 Document gaps found; fix only correctness gaps (no behavior change otherwise)
- [x] 3.4 Test: imported posts render on the profile wall endpoint with correct media
      and timestamp

## 4. Instagram/Threads parser verification

- [x] 4.1 Build fixture Instagram archive ZIP (posts, media, following/followers JSON)
      and Threads archive ZIP with known counts
- [x] 4.2 Test: `parse_instagram_archive_sync` / `parse_threads_archive_sync` against
      fixtures — assert counts and timestamp range
- [x] 4.3 Document gaps found; fix only correctness gaps
- [x] 4.4 Test: imported posts render on the profile wall endpoint with correct media
      and timestamp

## 5. Mastodon parser verification

- [x] 5.1 Build fixture Mastodon archive ZIP (actor.json, outbox.json with posts /
      replies / boosts, following.json, followers.json) with known counts
- [x] 5.2 Test: `parse_mastodon_archive` against fixture — assert post/reply/boost
      counts, media reference count, contact count
- [x] 5.3 Test: imported posts render on the profile wall with correct `action_text`
      and timestamps

## 6. Import session reporting

- [x] 6.1 Verify `import_sessions` row is created and updated correctly for all three
      sources (counts, status, errors in metadata)
- [x] 6.2 Test: partial-failure import marks session `completed` with skipped entries
      in metadata (does not leave session in `started`)

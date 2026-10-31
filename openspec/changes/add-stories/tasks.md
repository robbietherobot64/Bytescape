# Tasks — add-stories

## 1. Data layer

- [ ] 1.1 Migration 069: create `appview_stories` (uri PK, cid, author_did,
  created_at, expires_at nullable, text, media JSONB payload-only) with indexes
  `(author_did, created_at DESC)` and a partial active-stories index, plus
  `appview_status` (author_did PK, status, expires_at, updated_at); register it
  in `db/mod.rs` like 068. Verify: `cargo build --release` passes and psql
  `\\d appview_stories` shows the columns and indexes on the dev DB after boot.

## 2. Consumer ingestion

- [ ] 2.1 Consumer arm for `com.bytescape.story/` create/update/delete in
  `appview/consumer.rs`: parse the flat record (createdAt, expiresAt, text,
  items blobs via existing blob-ref extraction), upsert/delete
  `appview_stories`. Verify: a unit/integration test feeds a synthetic commit
  frame and asserts the indexed row; a delete op removes it.
- [ ] 2.2 Consumer arm for `app.bsky.actor.status/` (key `literal:self`):
  upsert `appview_status` with `expires_at = created_at + duration_minutes`
  (default 24h when duration absent). Verify: synthetic frame test asserts
  computed expiry and self-key upsert (new status replaces old).
- [ ] 2.3 Malformed-record rejection: records missing `createdAt`, with bad
  timestamps, or with zero items are skipped with a warn log. Verify: test
  asserts invalid records never reach the tables.

## 3. Read APIs

- [ ] 3.1 Scoped stories endpoint: active stories for the caller's circle
  (followed + matched users) ordered by most recent per author, grouped by
  author, plus active statuses; flat sortable fields in the response
  (author, created_at, expires_at). Verify: curl returns groups for a seeded
  test account and excludes expired and foreign-circle stories.
- [ ] 3.2 Explorer endpoint: sort by recent/author, filter by person query and
  kind (stories/statuses/both), pagination; own-stories view including
  Never-stories and expired-deleted metadata rows. Verify: curl exercises each
  sort/filter combination against seeded data and asserts flat fields.

## 4. Expiry enforcement and deletion

- [ ] 4.1 Read-time expiry filter on every stories/status query path
  (`expires_at IS NULL OR expires_at > now()` semantics per kind). Verify:
  seeded expired rows are absent from all endpoint responses regardless of
  row existence.
- [ ] 4.2 Background deleter job (`spawn_*` pattern in main.rs): marks and
  deletes expired-deadline stories via `com.atproto.repo.deleteRecord` where
  write authorization exists; retries failures with backoff; Never-stories
  untouched; keeps expired-deleted metadata rows for the own-stories view.
  Verify: seeded expired story with valid test-account auth is deleted from a
  test repo and its row becomes metadata-only; a revoked-auth case logs and
  stays hidden.

## 5. Catch-up

- [ ] 5.1 Bounded per-author `listRecords` catch-up for followed/matched
  authors lacking index coverage, short-TTL cached, upserting into
  `appview_stories`. Verify: a story created on a test PDS while the consumer
  is stopped appears in the scoped endpoint after rail load.

## 6. Frontend — rail and viewer

- [ ] 6.1 Stories rail below the tab row: story groups (avatar rings, unseen
  state), presence ring from statuses, sub-chips `All · People · Live`,
  collapse-to-composer empty state. Verify in browser: rail renders with
  seeded stories/statuses, chips narrow content, empty state shows the
  composer affordance and never substitute content.
- [ ] 6.2 Full-screen viewer: progress bar, auto-advance, tap-right/skip,
  tap-left/rewind, exit, author + age attribution, skips expiring stories.
  Verify in browser: a 3-story group plays through and advances to the next
  unseen group.

## 7. Frontend — composer

- [ ] 7.1 Story composer: camera/gallery media pick (1–6 items), optional
  text (≤ 500 chars), lifetime picker (24h / 7d / Never) shown before
  publishing, publishes `com.bytescape.story` to the user's PDS; no feed post
  is created. Verify in browser: publishing with the test account writes the
  record (visible in repo listing) and it appears in the rail after ingest.

## 8. Frontend — explorer

- [ ] 8.1 Stories explorer screen reachable from the rail header: sort
  (recent/author), filters (person search, kind), own-stories management view
  with lifetime states and expired-deleted metadata. Verify in browser: each
  sort/filter combination behaves per spec against seeded data.

## 9. Integration and docs

- [ ] 9.1 End-to-end smoke: compose story → appears in follower rail →
  viewer plays → expiry hides it → deleter removes record. Verify: one
  scripted/browser run covering the full lifecycle on the test deployment.
- [ ] 9.2 Update PRD (stories scope resolved — replaces open question 3),
  STATUS.md, and wiki design screens index with the stories surface. Verify:
  docs committed and consistent with the shipped behavior.

## Workflow follow-up (untracked)

- `/openspec-sync-specs` after apply, then `/openspec-archive-change`.
- Reconcile rail placement with `feed-refocus` at its apply time.

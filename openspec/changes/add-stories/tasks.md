# Tasks — add-stories

## 1. Data layer

- [x] 1.1 Migration 069: create `appview_stories` (uri PK, cid, author_did,
  created_at, active_from nullable, expires_at nullable, pinned bool, text,
  media JSONB payload-only, archived flag/state, interaction counts) with
  indexes `(author_did, created_at DESC)` and a partial active-stories index,
  plus `appview_status` (author_did PK, status, expires_at, updated_at,
  music_url nullable) and `users.status_style` JSONB for status-card
  backgrounds (profile-customization precedent); register it in `db/mod.rs`
  like 068. Verify: `cargo build --release` passes and psql
  `\\d appview_stories` / `\\d appview_status` show the columns and indexes on
  the dev DB after boot.

## 2. Consumer ingestion

- [x] 2.1 Consumer arm for `com.bytescape.story/` create/update/delete in
  `appview/consumer.rs`: parse the flat record (createdAt, activeFrom,
  expiresAt, pinned, text, items blobs via existing blob-ref extraction,
  optional per-item duration and canReact/canReply with defaults), upsert/
  delete `appview_stories`. Verify: a test feeds a synthetic commit frame and
  asserts the indexed row (including optional fields); a delete op removes it.
- [x] 2.2 Consumer arm for `app.bsky.actor.status/` (key `literal:self`):
  upsert `appview_status` with `expires_at = created_at + duration_minutes`
  (default 24h when duration absent) and capture any external embed link into
  `music_url`. Verify: synthetic frame test asserts computed expiry, self-key
  upsert (new status replaces old), and embed link capture.
- [x] 2.3 Interaction indexing: reactions (existing `db/reactions.rs`
  machinery), reposts (reshare), and reply posts (comments) whose subject or
  parent is a story URI are counted onto `appview_stories` like post
  interactions. Verify: synthetic frames for each interaction type update the
  story's counts and lists.
- [x] 2.4 Malformed-record rejection: records missing `createdAt`, with bad
  timestamps, or with zero items are skipped with a warn log. Verify: test
  asserts invalid records never reach the tables.

## 3. Read APIs

- [x] 3.1 Scoped stories endpoint: active stories for the caller's circle
  (followed + matched users) ordered by most recent per author, grouped by
  author, plus active statuses from followed users only; flat sortable fields
  in the response (author, created_at, expires_at, counts). Verify: curl
  returns groups for a seeded test account and excludes expired and
  foreign-circle stories and non-followed statuses.
- [x] 3.2 Explorer endpoint: sort by recent/author, filter by person query and
  kind (stories/statuses/both), pagination; own-stories view including
  Never-stories and archived items with lifetime state. Verify: curl exercises
  each sort/filter combination against seeded data and asserts flat fields.

## 4. Expiry transition, archive, deletion

- [x] 4.1 Read-time expiry filter on every social stories/status query path.
  Verify: seeded expired rows are absent from all social endpoint responses
  regardless of row existence.
- [ ] 4.2 Archive-transition job (`spawn_*` pattern in main.rs): for expired
  deadline stories, copy media to app-controlled private storage (verify copy
  before delete), persist the owner-only archive item (media, text,
  timestamps, counts snapshot), delete the public record via
  `com.atproto.repo.deleteRecord` where write authorization exists, mark the
  index row archived; failures log and retry with backoff, serving nothing
  publicly meanwhile. Never-stories untouched. Verify: seeded expired story
  with valid test-account auth becomes an archive item and its repo record is
  gone; a revoked-auth case logs, retries, and stays hidden.
- [ ] 4.3 Private archive API: owner-only archive listing/content serving
  (auth-gated, no visitor path) and permanent deletion (destroys stored media
  + metadata). Verify: owner curl sees archive content; a second user gets
  denied; after permanent deletion the content returns 404 everywhere.
- [ ] 4.4 Manual story deletion endpoint: destroys the record (via PDS write)
  and any archive copy. Verify: deleting an active story removes it from rail
  and index; deleting an archived story destroys stored content.

## 5. Catch-up

- [ ] 5.1 Bounded per-author `listRecords` catch-up for followed/matched
  authors lacking index coverage, short-TTL cached, upserting into
  `appview_stories`. Verify: a story created on a test PDS while the consumer
  is stopped appears in the scoped endpoint after rail load.

## 6. Frontend — rail, viewer, interactions

- [ ] 6.1 Stories rail below the tab row, bounded to the post column width
  (upper feed chrome, filters, and rail all align; horizontal scroll/arrow
  navigation reaches overflow rings): story groups (avatar rings, unseen
  state) holding media items and at most one text status card per author
  (followed/matched only, same-text mirror dedupe), no kind sub-chips,
  collapse-to-composer empty state. Verify in browser: rail renders with
  seeded stories and statuses as one card format at post width with working
  arrow navigation; a caption-mirrored status does not duplicate its story;
  empty state shows the composer affordance and never substitute content.
- [ ] 6.2 Full-screen viewer over both card kinds with post-parity interaction
  bar: progress bar, auto-advance, tap-right/skip, tap-left/rewind, exit,
  author + age; media cards show media + text; status cards render with their
  chosen background (color/image via `users.status_style`, default when
  absent) and an inline music player for SoundCloud/Bandcamp embeds (link
  card for other embeds); emoji reactions, comment thread (read + compose),
  and reshare work on both kinds. Verify in browser: a mixed media+status
  group plays through; a status shows its background and plays its music
  link; reacting, commenting, and resharing work on a text card and counts
  update.
- [ ] 6.3 Feed story-preview card: a reshared story renders in followers'
  feeds as a story-preview card linking to the viewer. Verify in browser: a
  reshared story appears in the follower's feed and opens the story.

## 7. Frontend — composer

- [ ] 7.1 Story composer, media mode: camera/gallery media pick (1–6 items),
  optional text (≤ 500 chars), flexible lifetime (presets 24h / 7d, "Until
  date…" end date, optional scheduled start, Never) and pin-to-front toggle
  shown before publishing, publishes `com.bytescape.story` to the user's PDS
  and mirrors the caption into `app.bsky.actor.status` (24h, "📸 shared a
  moment" when caption-less); no feed post is created. Verify in browser:
  publishing with the test account writes both records (visible in repo
  listings) and the story appears in the rail after ingest without a duplicate
  text card; a flyer set "Until date" + pinned leads the group; a scheduled
  story stays hidden to others and shows as scheduled to its author.
- [ ] 7.2 Composer text mode (rich status): prompt chips ("Listening to…",
  "Reading…", "Working on…"), free text, duration picker (1h/4h/24h),
  background picker (color presets, image presets, uploaded image), optional
  SoundCloud/Bandcamp music link; publishes `app.bsky.actor.status` with the
  link in its `embed` and stores the background in `users.status_style`
  (self-keyed replace). Verify in browser: publishing shows the rich text
  card in own and follower rails (background + inline player); a second
  status replaces the first (new background/embed); the music link is visible
  from the Bluesky side as a link card within propagation delay; the uploaded
  background is not present in the public record.

## 8. Frontend — explorer and Vault archive

- [ ] 8.1 Stories explorer screen reachable from the rail header: sort
  (recent/author), filters (person search, kind), own-stories management view.
  Verify in browser: each sort/filter combination behaves per spec.
- [ ] 8.2 Vault stories archive section (owner-only): browsable expired
  stories with lifetime metadata, reshare-from-archive ("as story" with fresh
  lifetime / "as post"), and permanent deletion. Verify in browser: archived
  story reshares as a new story and as a post; permanent deletion removes it;
  a visitor session cannot access the section.

## 9. Integration and docs

- [ ] 9.1 End-to-end smoke: compose media story → appears in follower rail →
  viewer interactions work (react/comment/reshare) → set a text status → it
  plays as a text card and mirrors dedupe holds → expiry hides items from
  social surfaces → archive item appears owner-only → reshare-from-archive
  works → permanent deletion destroys it. Verify: one scripted/browser run
  covering the full lifecycle on the test deployment.
- [ ] 9.2 Update PRD (stories scope resolved — replaces open question 3;
  expiry-to-private privacy disclosure), STATUS.md, wiki design screens index,
  and add the cross-protocol mapping document (Pixelfed PAE-06 / FEP target,
  per design.md's compatibility table) so a future AP adapter stays mechanical.
  Verify: docs committed and consistent with the shipped behavior.

## Workflow follow-up (untracked)

- `/openspec-sync-specs` after apply, then `/openspec-archive-change`.
- Reconcile rail placement with `feed-refocus` at its apply time.
- **Spaces experiment (optional, gated on Spaces alpha):** prototype the
  archive's private-content boundary backed by Atproto Spaces permissioned
  records ("timed public data that expires to private" test case); behavior
  must remain identical to the app-storage implementation.

# Tasks — add-events-standalone-site

## 1. Workspace restructure (no behavior change)

- [x] 1.1 Root `package.json` with `workspaces: ["apps/*", "packages/*"]`;
  `git mv bytescape-frontend apps/web`; move the lockfile to root; root scripts
  (`dev:web`, `dev:events`, `build:web`, `build:events`). Verify: `npm install`
  then `npm run dev:web` serves on 1420 with `/api` + `/uploads` proxies as
  before, and `npm run build:web` produces a working build.
- [x] 1.2 Find and update every hardcoded `bytescape-frontend` path (CI
  `.gitlab-ci.yml`, deploy scripts, docs, tooling configs — checked, not
  assumed). Verify: repo-wide search shows no stale path outside history/archives;
  CI pipeline dry-run passes for the moved app.
- [x] 1.3 Scaffold `apps/events`: Vite + React + `react-router-dom`, port 1421
  (strict), same dev proxies to `:8080`, placeholder route. Verify: dev server
  runs, proxy hits the backend, `npm run build:events` emits a standalone
  static build.

## 2. Data layer

- [x] 2.1 Next-numbered migration: create `calendar_events` (uri PK, cid,
  author_did, author_handle nullable, name, description, starts_at, ends_at,
  mode, status, location_text, locations JSONB, uris JSONB payload-only,
  record_created_at, source default `'atproto'`, indexed_at) with indexes
  `(starts_at)`, `(author_did)`, GIN tsvector on `name || description`;
  `calendar_rsvps` (uri PK, event_uri, author_did, status, record_created_at,
  index `(event_uri, status)`); `event_comments` re-keyed to
  `event_uri TEXT` (replace the UUID-FK table). Verify: `cargo build` passes
  and psql `\d` shows every column/index on the dev DB after boot.
- [x] 2.2 Pre-drop inspection: count rows in legacy `events`/`event_rsvps`/
  `event_comments`; if non-empty, export a dated snapshot file before dropping
  the three legacy tables (old migration files untouched — append-only).
  Verify: counts recorded in the migration's header comment; snapshot exists
  iff rows existed; tables gone afterward.

## 3. Ingestion

- [x] 3.1 Shared calendar parse/upsert module: canonical
  `community.lexicon.calendar.event`/`.rsvp` + legacy
  `events.smokesignal.Event` → flat columns (location union → `location_text`
  + payload); malformed records warn-and-skip; chat/social-graph namespaces
  never touch these tables. Verify: unit tests parse canonical samples, the
  legacy shape, and reject invalid/missing-required records.
- [x] 3.2 Relay arms in `appview/consumer.rs` for the three collection paths
  (create/update upsert by at-URI+CID, delete removes). Verify: synthetic
  commit-frame tests assert upsert, replay-idempotency, and delete.
- [x] 3.3 Local PDS arm in `pds/firehose_consumer.rs` (native did:web repos
  never reach the relay). Verify: synthetic local frame upserts; a delete op
  removes the row.
- [x] 3.4 Write-through: after our own create/RSVP `putRecord` succeeds, upsert
  the index directly. Verify: after create, the event reads back from the index
  immediately (no firehose wait).
- [x] 3.5 RSVP rollup: latest-wins per `(event_uri, author_did)` (foreign
  multi-record RSVPs included), counts by status, viewer's own status resolved
  from their record. Verify: seeded duplicate RSVPs yield correct counts and
  latest status.

## 4. Shared session (cookie)

- [x] 4.1 Login and refresh handlers additionally `Set-Cookie` the existing JWT:
  `HttpOnly; SameSite=Lax; Secure; Path=/; Domain=.bytescape.social` in prod,
  host-only (no Domain) on localhost; logout clears it (Max-Age=0). Verify:
  `curl -i` shows the cookie with correct attributes; browser login on the web
  origin lands the cookie scoped to the family domain.
- [x] 4.2 Auth extraction tries Bearer first, then cookie (identical claims);
  mutating requests whose identity came from the cookie require `Origin` ∈
  family origins. Verify: cookie-authenticated request authorizes identically
  to Bearer; a cross-site forged POST with the cookie is rejected; existing
  Bearer behavior/tests unchanged.
- [x] 4.3 `GET /api/auth/session`: identity from cookie or JWT, else 401.
  Verify: curl with cookie returns `{user_id, username}`; without → 401.
- [x] 4.4 Web login honors `?next=` restricted to same-family origins
  (fallback: current app). Verify: `/login?next=https://events.bytescape.social/x`
  returns there post-login; an external origin is ignored.

## 5. API rework (at-URI contract)

- [x] 5.1 List endpoint: status tabs (upcoming asc / past desc / all), search +
  date-range + location filters, cursor pagination, `id` = at-URI, flat fields
  (mode, status, location, uris/image, author did+handle, RSVP counts),
  anonymous allowed, deterministic tie-break. Verify: curl anonymous list;
  `EXPLAIN` shows index use for time/text filters; paging has no gaps/dupes.
- [x] 5.2 Detail endpoint taking `uri` as a query param: full record fields,
  local-time rendering inputs, author link, own RSVP, reaction/comment counts,
  at-URI/source link. Verify: curl detail for a network event and a native
  event.
- [x] 5.3 RSVP endpoint `POST {uri, status}`: maps going/interested/notgoing,
  writes the record (task 6.2), write-throughs the rollup, replaces (never
  duplicates). Verify: all three statuses; status change leaves one record;
  write failure returns an error with no index change.
- [x] 5.4 Comments and reactions re-keyed to at-URI (uri in body/query — never
  path segments); presentation cascades when the record is deleted. Verify:
  react/comment on a foreign event; after record deletion the event serves no
  comments/counts anywhere.
- [x] 5.5 Remove legacy `/api/events/:id/...` routes and stale response fields
  (`source`, `shares_count`). Verify: old routes 404; new responses match the
  `events/browse` + `events/participate` specs.

## 6. Record write path

- [x] 6.1 Create event: validate (name required, end ≥ start), upload image →
  `uris` entry `{uri, name:"image"}`, write via dual path — native
  `put_record_internal`, linked `repo_write` (with the stories'
  `ScopeMissingError` handling) — then write-through. Verify: native **and**
  linked test accounts each create; `listRecords` shows the record with correct
  lexicon fields; a revoked-scope failure surfaces an error and writes no index
  row.
- [x] 6.2 RSVP with deterministic rkey (`rsvp-<truncated sha1 of event uri>`)
  via `putRecord` replace; `subject` = event at-URI strongRef. Verify: repo
  shows exactly one RSVP record after multiple status changes; `subject`
  resolves to the event.
- [x] 6.3 Author-only actions gated by DID match against the record's author
  (no local ownership rows). Verify: a non-author is denied; the author gets
  the controls from any surface.

## 7. Shared UI package

- [x] 7.1 Extract `EventsLayout`/`EventsColumn`/`EventsSidebar`/
  `EventsRightPanel` + detail/create forms + scoped styles into
  `packages/events-ui` (source-shared `main: src/index.ts`), with the events
  API module using relative `/api` URLs and an optional injected token getter.
  Verify: `tsc` + both app builds pass; no duplicated component tree remains.
- [x] 7.2 Delete superseded `EventsScreen.tsx` and its orphaned styles from
  `styles.css`. Verify: repo-wide search shows zero references; builds pass.

## 8. Standalone site (`apps/events`)

- [x] 8.1 Screens on the router: browse (tabs, search, filters, pagination),
  detail (`/event/<encoded-uri>`), create, my-RSVPs; sign-in = SSO hop button
  (`bytescape.social/login?next=…`); session bootstrap via
  `/api/auth/session`; cookie-only auth (no token getter). Verify in browser:
  anonymous browse works; the sign-in hop round-trips back to the originating
  URL; create and RSVP work signed in.
- [x] 8.2 Deep links: opening an event URL in a fresh tab renders that event
  directly (no prior navigation state). Verify: fresh-tab load of a detail URL
  shows the event.

## 9. Main app integration

- [x] 9.1 Un-grey the Events nav item; mount `packages/events-ui` as the Events
  tab; keep the situational badge poll working. Verify in browser: the tab
  renders the shared package; layout matches the standalone site.
- [x] 9.2 Cross-surface smoke: create on the standalone site → visible in the
  main app; RSVP in the main app → counts current on the standalone site, with
  no sync job. Verify: one scripted run covering both directions.

## 10. Deploy

- [x] 10.1 Caddy block `events.bytescape.social` (static
  `/srv/bytescape/events`, `@backend` proxy of `/api /oauth /uploads /xrpc` to
  `:8080`, SPA fallback); extend `/caddy/ask` allowlist to the subdomain.
  Verify: `caddy validate` passes; the ask endpoint allows the subdomain.
- [x] 10.2 Per-app build/deploy scripts (`npm run build:events` → rsync) and
  CI path filters for the workspace. Verify: CI builds each app independently;
  deploying only the events build leaves `bytescape.social` serving its
  previous build.
- [x] 10.3 Live deploy: TLS provisions, the SPA loads, API calls succeed, and
  the login hop works end to end on `events.bytescape.social`. Verify: browser
  run against the live subdomain.

## 11. Backfill (launch content)

- [x] 11.1 One-time re-key SQL: event-classified rows already in
  `appview_posts` (~257) → `calendar_events`. Verify: count lands; those events
  are browsable.
- [x] 11.2 Scan local `pds_indexed_records` for calendar collections → upsert.
  Verify: pre-existing native records appear.
- [x] 11.3 Bounded `listRecords` backfill against an allowlist of prolific
  calendar authors (populated from census data — the `firehose_census.py`
  pattern; no network-wide scans). Verify: allowlist authors' events appear;
  the run is bounded and logged.

## 12. End-to-end verification and docs

- [x] 12.1 Full lifecycle browser run on the test deployment: anonymous browse
  → SSO sign-in → create (record visible via `listRecords`) → appears on both
  surfaces → RSVP → counts update both sides → change RSVP → single record →
  react/comment → delete the record → disappears from every surface. Verify:
  one run covering the whole chain, matching the specs' scenarios.
- [x] 12.2 Update `STATUS.md`, `DECISIONS.md`, deploy/test-server docs, and
  mark `docs/events-integration-notes.md` as landed-on (the "proper standalone
  build" now exists). Verify: docs match shipped behavior.

## Workflow follow-up (untracked)

- `/openspec-sync-specs` after apply, then `/openspec-archive-change`.
- Events in the Home feed (VISON dual-surface) when the feed freeze is
  deliberately lifted — not part of this change.
- The next section site (Classifieds, Groups, Messaging) copies the
  `apps/*` + `packages/*` + Caddy-block pattern established here.
- **ActivityPub actor foundation (`add-activitypub-integration` Phase A/B):**
  event actors ride the dual-protocol account model (AP actor + AT identity via
  `alsoKnownAs`, migration 080). When the events AP leg lands (Mobilizon/Gancio
  → `source` column), events dual-write AT + AP through the same actor — no
  second identity model.

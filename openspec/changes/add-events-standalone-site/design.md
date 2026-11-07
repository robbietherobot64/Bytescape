# Design — add-events-standalone-site

## Context

See proposal.md — Why for motivation and the ecosystem survey. The facts that
shape this design:

- **Frontend:** `bytescape-frontend/` is a single Vite + React SPA (port 1420,
  dev proxies `/api` + `/uploads` → `:8080`). Events UI already exists there
  (`EventsLayout`/`EventsColumn`/`EventsSidebar`/`EventsRightPanel`, nav item
  `disabled: true`, mobile "more" menu still reaches it) plus a superseded
  `EventsScreen.tsx` nothing imports. Events styles live in the global
  `styles.css`.
- **Backend:** one axum process (`:8080`), `api/events.rs` currently serves the
  legacy module over migrations 004/008/010 (`events` keyed by AP-era
  `ap_object_id`, `event_rsvps`, `event_comments` FK'd to `events.id UUID`).
  Auth = JWT in localStorage, `CorsLayer::permissive()`, no cookies anywhere.
- **Ingestion:** the relay consumer (`appview/consumer.rs`, `wss://bsky.network`)
  dispatches per collection into flat tables (`appview_posts` conventions:
  flat indexed columns, JSONB only for payload). The local PDS consumer
  (`pds/firehose_consumer.rs`) already records **every** local collection into
  `pds_indexed_records` — but did:web local repos never reach the relay, so
  native users' records need their own path. ~257 calendar-family records sit
  inert in `appview_posts` from the reverted experiment.
- **Writes to user repos:** two proven paths — `pds::put_record_internal` for
  native did:web users, `oauth::bluesky::repo_write` for linked Bluesky
  accounts (stories' dual path, incl. scope-missing error handling).
- **Deploy:** Caddy serves static SPA + proxies `/api /oauth /uploads /xrpc` to
  `:8080` per site block; on-demand TLS gated by the app's `/caddy/ask`.
- **Lexicons (verified against `lexicon-community/lexicon`):**
  `community.lexicon.calendar.event` — required `createdAt`, `name`; optional
  `description`, `startsAt`, `endsAt`, `mode` (inperson/virtual/hybrid),
  `status` (planned/scheduled/cancelled/postponed/rescheduled), `locations`
  (union: uri/address/fsq/geo/hthree), `uris` (`{uri, name}[]`),
  `rsvpExpected`; key `tid`. `community.lexicon.calendar.rsvp` — required
  `subject` (strongRef), `status` (interested/going/notgoing); key `tid`.
- The full behavior contract lives in `specs/events/*`; this document only
  resolves *how*.

## Goals / Non-Goals

**Goals:**
- One shared Events component tree serving a standalone deployable site and the
  main app's Events tab, on one shared API and one derived index.
- Events/RSVPs as portable records on user PDSes; interop with atmo.rsvp /
  OpenMeet / Smoke Signal archive in both directions.
- One login across `*.bytescape.social` without breaking the existing Bearer
  flow or local development.
- Workspace shape that the next section site (Classifieds, Groups, Messaging)
  copies without restructuring.
- Flat-column indexing throughout; no JSONB-only query paths, no regex scans
  (the documented pitfalls in `docs/events-integration-notes.md`).

**Non-Goals:**
- Events in the Home feed (frozen at MVP) — the dual-surface feed integration
  is a later, deliberate reopening.
- ActivityPub ingest (Mobilizon/Gancio) — only kept *compatible* (`source`
  column).
- Event search-engine features (relevance ranking, recommendation).
- Per-origin Bluesky OAuth clients (see Decision 5).
- Editing UI beyond create/RSVP (owner record updates ride the same write path
  when needed; no edit form in v1).

## Decisions

1. **Workspace layout: npm workspaces, source-shared packages.** Root
   `package.json` (new — none exists) with `"workspaces": ["apps/*",
   "packages/*"]`; `git mv bytescape-frontend apps/web`; new `apps/events`
   (Vite + React + `react-router-dom` for shareable event detail URLs — the web
   app's tab-state navigation has no URL model and is not extended for this);
   new `packages/events-ui` exporting the four Events components, the events API
   module, shared types, and its scoped styles, with `"main": "./src/index.ts"`
   (Vite processes linked workspace packages as source — no build step).
   *Why:* decision "workspace in this repo"; atomic refactors, one clone.
   *Alternative:* separate repos — rejected in proposal decision 1.

2. **Three ingestion sources, one idempotent upsert into `calendar_events`.**
   (a) **Write-through:** after our own create/RSVP `putRecord` succeeds, upsert
   the index directly — read-your-writes, zero firehose latency for the user's
   own action. (b) **Relay arm:** new dispatch arms in `appview/consumer.rs` for
   `community.lexicon.calendar.event/`, `.rsvp/`, and `events.smokesignal.Event/`
   — network events (atmo.rsvp, calendar.city, OpenMeet, Smoke Signal archive).
   (c) **Local PDS arm:** matching dispatch in `pds/firehose_consumer.rs` for
   native users' edits/deletes made outside the immediate write path (its
   generic `pds_indexed_records` write stays as-is). All three call the same
   upsert/delete keyed by at-URI + CID (idempotent replay). *Why three:* local
   did:web repos never appear on the relay (Decision 3), and the user must not
   wait seconds for their own RSVP to show.

3. **Derived schema replaces the legacy tables (drop, don't migrate rows).**
   New migration:
   - `calendar_events`: `uri` PK, `cid`, `author_did`, `author_handle`
     (nullable cache), `name`, `description`, `starts_at`, `ends_at`,
     `mode`, `status`, `location_text` (search/filter column extracted from the
     location union), `locations` JSONB + `uris` JSONB (payload only — never
     sort keys), `record_created_at`, `source` TEXT default `'atproto'` (AP
     pivot compatibility), `indexed_at`. Indexes: btree `starts_at` (upcoming
     ascending / past descending), GIN tsvector on `name || description`,
     btree `author_did`.
   - `calendar_rsvps`: `uri` PK, `event_uri`, `author_did`, `status`,
     `record_created_at`; unique rollup lookup on `(event_uri, author_did)`
     (latest-wins), index `(event_uri, status)` for counts.
   - `event_comments` re-keyed: new table `event_comments` keyed by
     `event_uri TEXT` (comments stay Bytescape-side — the calendar lexicons
     define no comment type; they die with the event's presentation when the
     record is deleted). Reactions need **no schema change** —
     `reactions.target_id` is already TEXT; call sites pass at-URIs instead of
     UUIDs.
   - Legacy `events`/`event_rsvps`/`event_comments(UUID)` dropped **after** a
     pre-drop row-count inspection (task step): if real rows exist, export them
     to a dated file before dropping. They are not records and would violate
     "no phantom rows" if kept. Old migration files stay untouched (append-only
     migrations).
   *Alternative:* keep the `events` table as a cache — rejected: two sources of
   truth, and its `ap_object_id` model is exactly the wrong shape.

4. **at-URIs travel in query strings and bodies, never path segments.**
   `at://did:plc:…/collection/rkey` contains `:` and `/`; percent-encoding
   slashes in path params is a routing trap (decode-vs-match differences).
   Routes become e.g. `POST /api/events/rsvp {uri, status}`,
   `GET /api/events/detail?uri=…`, `POST /api/events/comments {uri, …}`;
   list/my-rsvps stay collection-scoped. API responses expose `id` = at-URI.
   The old `/api/events/:id/...` routes are removed in the same release
   (in-repo consumers only — proposal marks this BREAKING-internal).

5. **Sign-in on the events site is an SSO hop, not a second OAuth client.**
   "Sign in" on `events.bytescape.social` redirects to
   `bytescape.social/login?next=<original URL>`; after login (cookie set,
   Decision 6) the web app honors `next` (validated: same-family origin only)
   and returns. No Bluesky OAuth client metadata on the events origin, no
   duplicate login UI (LoginFlow stays single-sourced). Events app bootstraps
   session state from `GET /api/auth/session` (new, ~15 lines: cookie/JWT →
   `{user_id, username}` or 401). *Alternative:* per-origin OAuth client —
   rejected: second client-metadata surface + second login UI for zero user
   value; revisit only if the events site moves off the family domain.

6. **Shared session = same JWT, issued once more as an HttpOnly cookie.**
   Login and refresh handlers additionally `Set-Cookie` the existing JWT:
   `HttpOnly; SameSite=Lax; Secure; Path=/; Domain=.bytescape.social` (prod)
   or host-only without `Domain` (localhost — cookies ignore ports, so both dev
   servers share it). Auth extraction tries `Authorization: Bearer` first, then
   the cookie — identical claims, identical authorization. Logout clears both
   (Max-Age=0 on the cookie). CSRF: for mutating methods, when identity came
   from the cookie, require `Origin` ∈ family origins (defense in depth;
   `SameSite=Lax` already withholds the cookie from cross-site POSTs). All
   calls in both SPAs are same-origin (each origin proxies `/api`), so CORS
   config is untouched. *Why:* proposal decision 3; localStorage stays for the
   web app's existing flow.

7. **Write path = stories' dual path, image via `uris`.** Create/RSVP resolve
   the acting identity to either a local-PDS write (`put_record_internal`) or a
   linked-account write (`repo_write` with refresh/DPoP, incl. the
   `ScopeMissingError` guidance stories already handle) — fail visibly on error
   (spec: no silent local-only substitute). The event image URL (existing
   upload endpoint) is stored as a `uris` entry `{uri: <url>, name: "image"}`;
   the UI also caches it for rendering. RSVP rkeys are **deterministic** —
   derived from the event URI (e.g. `rsvp-<truncated sha1 of event uri>`) — so
   re-RSVP is a `putRecord` replace at the same rkey (spec: replace, never
   duplicate). Foreign RSVPs we don't control are deduped latest-wins at rollup
   by `(event_uri, author_did)`.

8. **`packages/events-ui` gets auth via a tiny injected seam, API via relative
   URLs.** The package's fetch helper always calls relative `/api/...` (works
   on every origin thanks to the per-origin proxies) and attaches a Bearer token
   only if the host app supplies a token getter (web app does; events app
   doesn't — cookie carries it). No base-URL config, no package-level auth
   state. *Why:* relative URLs + per-origin proxy = zero environment config.

9. **Backfill, bounded and honest.** Launch content comes from three bounded
   steps (no network-wide scans): (a) one-time SQL re-key of the ~257
   event-classified rows already in `appview_posts` into `calendar_events`;
   (b) scan local `pds_indexed_records` for calendar collections (native
   users' existing records); (c) `listRecords` backfill against a small
   allowlist of prolific calendar authors (calendar.city, atmo hosts — the
   per-author bounded pattern from the stories catch-up and the notes'
   index-first guidance). The relay arm covers everything from live head
   onward.

10. **Shared package consumes styles by import; dead code dies in the same
    change.** Events-scoped rules move out of `styles.css` into the package
    (side-effect CSS import). Superseded `EventsScreen.tsx` and its orphaned
    styles are deleted at cutover (spec: no half-wired legacy screen).

11. **Deploy: one new static root, same proxy shape.** Caddy block
    `events.bytescape.social` mirroring `bytescape.social`: static
    `/srv/bytescape/events`, `@backend` path proxy to `:8080`, SPA fallback.
    `/caddy/ask` allowlist extended to the subdomain (on-demand TLS). Build:
    `npm run build -w apps/events` → rsync; `apps/web` deploy script keeps its
    own target. CI (`.gitlab-ci.yml`) path filters updated for the moves.

## Risks / Trade-offs

- **Legacy data loss on table drop** → pre-drop row-count inspection with
  exported snapshot before dropping; likely near-empty (nav was greyed), but
  checked, not assumed.
- **Workspace restructure breaks path assumptions** (CI, deploy scripts,
  docs, muscle memory) → `git mv` preserves history; a single dedicated task
  updates CI/deploy/docs and verifies both dev servers + both builds before any
  feature work; rollback is the move commit.
- **Two RSVP records per user from foreign apps** (they may use tid rkeys we
  don't replace) → rollup latest-wins by `(event_uri, author_did)`; our own
  writes always replace at one deterministic rkey.
- **Firehose latency for others' actions** (foreign RSVP counts, edits) →
  seconds-scale, acceptable for counts; own actions are write-through instant.
- **Did:web repos invisible to the relay** → local PDS arm + write-through
  cover native users; disclosed as the reason three sources exist.
- **Cookie widens the auth surface (CSRF)** → SameSite=Lax + HttpOnly +
  mutating-request Origin check (Decision 6); reads are public by contract
  anyway. If the family ever leaves `*.bytescape.social`, the cookie scope
  (spec: family domain) is the thing to revisit — per-site OAuth is the
  fallback, deliberately not built now.
- **`react-router-dom` is a new dependency for `apps/events`** → standard,
  boring choice for shareable URLs; the web app is not refactored onto it.
- **Others' events are public records — moderation is presentation-only** →
  labels + filtering posture from VISION applies unchanged; no new moderation
  surface invented here (records can't be deleted from others' repos).
- **Image-in-`uris` is a convention, not a lexicon field** → other apps render
  it as a named link (honest degradation); if Lexicon Community later adds a
  media field, the mapping is mechanical.

## Migration Plan

1. **Restructure commit:** root workspace + `git mv` + CI/deploy path updates;
   both apps build and run exactly as before (no behavior change) — verified
   before proceeding.
2. **Server cutover (one release window):** migration (create `calendar_*`,
   inspect+drop legacy), consumer arms + write-through, new `/api/events/*`
   (at-URI contract), cookie issuance + cookie-or-Bearer + `/api/auth/session`,
   `?next=` on web login, `/caddy/ask` extension. Old event routes removed in
   this deploy; the main app's Events tab is greyed, so the exposure is the
   mobile "more" menu during the window — deploy both frontends immediately
   after.
3. **Events site deploy:** `apps/events` build → `/srv/bytescape/events` +
   Caddy block → `events.bytescape.social` live with browse/create/RSVP.
4. **Main app deploy:** Events nav un-greyed onto `packages/events-ui`; legacy
   screens/styles deleted.
5. **Backfill runs** (re-key, local scan, bounded author list) after step 2;
   launch content verified before step 3 is announced.
6. **Rollback:** steps 3–4 are frontend-only (inert without the new API);
   step 2 rolls back by reverting the release — derived tables are additive and
   the legacy tables were dropped only with a snapshot. Records written to
   PDSes are user-owned and portable regardless.

## Open Questions

- Outcome of the pre-drop legacy row inspection (expected: empty/near-empty;
  decides only whether an export file is produced).
- Whether `.gitlab-ci.yml` and `compound-packs`/tooling configs hardcode
  `bytescape-frontend` paths — found and updated during the restructure task,
  not assumed.
- Exact backfill allowlist of calendar authors (populated during the backfill
  task from actual index/census data, e.g. the `firehose_census.py` pattern).

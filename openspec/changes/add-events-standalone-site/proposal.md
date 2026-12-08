# Proposal — add-events-standalone-site

## Why

Bytescape's four unique sections (Events, Classifieds, Groups, Messaging) must each
exist as a standalone site deployable on its own, integrated into Bytescape as they
mature — starting with Events. The AT events ecosystem has just consolidated on one
lexicon (`community.lexicon.calendar`, stewarded by Lexicon Community; Smoke Signal
sunset July 2026 as a read-only archive, OpenMeet merging into atmo.rsvp), so
building on that lexicon gives the new site a populated network on day one
(257 event records already sit inert in our index; atmo.rsvp and calendar.city
publish thousands more) instead of the empty-room problem that kills event products.
VISION and `mvp-scope.md` already mandate this path: **index the network before
creating our own** (gate T1), never fork the event lexicon.

## What Changes

- **Workspace restructure (frontend only):** the repo becomes an npm workspace —
  `apps/web` (today's `bytescape-frontend`, moved), `apps/events` (new standalone
  Events SPA), and `packages/` for shared code. Cargo layout is untouched; the
  Rust server remains the single shared backend.
- **Standalone Events site** at `events.bytescape.social` with full v1 scope:
  **browse, create, RSVP** — anonymous browse, authenticated participation.
  Caddy block alongside the existing `bytescape.social` / `feeds.bytescape.social`
  blocks (static SPA + `/api`, `/oauth`, `/uploads` proxy to `:8080`).
- **Events are AT Protocol records, not rows:** create writes
  `community.lexicon.calendar.event` to the creator's PDS and RSVP writes
  `community.lexicon.calendar.rsvp` to the RSVPer's PDS (stories' dual write path:
  local PDS `put_record_internal` for native did:web users, `repo_write` for linked
  Bluesky accounts). The events DB becomes a **derived index** keyed by at-URI,
  fed by a new firehose arm in `appview/consumer.rs`. Events created here are
  readable by atmo.rsvp/OpenMeet; events created there appear here.
- **Shared session:** login issues an HttpOnly cookie on `.bytescape.social`
  alongside the existing JWT; the API accepts cookie **or** Bearer. One sign-in
  covers `bytescape.social` and `events.bytescape.social`.
- **Shared events UI package:** the existing Events components
  (`EventsLayout`/`EventsColumn`/`EventsSidebar`/`EventsRightPanel`) move to
  `packages/events-ui`, consumed by both `apps/events` and the main app's Events
  tab. **BREAKING (internal API):** `/api/events/*` responses switch event `id`
  from local UUID to at-URI and the legacy ActivityPub-era `events` table
  (migrations 004/008/010, `ap_object_id`-keyed) is dropped in favor of the
  derived index. Only in-repo consumers exist; no public API contract is broken.
- **Main app integration:** the greyed-out Events nav item mounts the shared
  package — integration by import, one component tree for both surfaces.
- Out of scope: events in the Home feed (feed is frozen at MVP), RSVP/attendee
  social graph, event editing beyond the owner's record update, ActivityPub
  ingest (Mobilizon/Gancio — stays compatible via the index's `source` column),
  Messaging/Classifieds/Groups sites (later changes following this pattern).

## Resolved decision points (2026-11-07)

1. **Topology: workspace in this repo** — `apps/*` + `packages/*`, one clone,
   independent build/deploy per app. Not separate repos (cross-repo coordination
   cost) and not no-sharing (porting at integration time).
2. **Data: records on user PDS** — canonical `community.lexicon.calendar.*`
   records; DB is a derived index (stories precedent). Not DB-first (would lock
   the standalone site to our backend and defer interop).
3. **Session: shared cookie on `.bytescape.social`** — one login for the site
   family; API accepts cookie or Bearer. Not per-site OAuth (a login per site)
   and not anonymous-only (v1 includes authenticated RSVP).
4. **v1 scope: full browse + create + RSVP** before first deploy — not the
   index-first read-only milestone (user's explicit call, superseding the T1
   sequencing preference for this change; T1's substance — indexing the network
   — remains in scope and ships in the same v1).

## Capabilities

### New Capabilities

- `events/records` — the record contract: `community.lexicon.calendar.event` /
  `.rsvp` schema as written, dual write path (local PDS / linked Bluesky repo),
  portability guarantees, legacy `events.smokesignal.Event` read tolerance.
- `events/ingestion` — how records enter and leave the derived index: firehose
  arm, at-URI-keyed upsert/delete, RSVP rollups, reuse of the ~257 pre-ingested
  records.
- `events/browse` — read surfaces: upcoming/past/search/date/location listing,
  event detail with counts, anonymous access, identical on both apps.
- `events/participate` — writes from the UI: create event (record to PDS, then
  index), RSVP going/maybe/not_going (record to RSVPer's PDS), reactions and
  comments retained from the existing module, re-keyed to at-URIs.
- `events/session` — shared cookie auth across `*.bytescape.social`: issue on
  login/refresh, accept cookie-or-Bearer, logout invalidates both.
- `events/site` — the standalone deployment: workspace layout, `apps/events`
  build, Caddy block + on-demand TLS, shared `events-ui` package mounted by both
  `apps/events` and the main app's Events tab.

### Modified Capabilities

None. (No existing main spec owns events; the legacy `/api/events` endpoints are
replaced under `events/participate` and `events/browse`.)

## Impact

- **Server:** new firehose arm + derived index tables (replacing migrations
  004/008/010's `events`/`event_rsvps`/`event_comments` — dropped via a new
  migration, old files stay); `/api/events/*` rework to at-URI keys; record write
  path (stories' `put_record_internal` / `repo_write` reuse); cookie issuance +
  cookie-or-Bearer extraction in auth middleware; `/caddy/ask` covers
  `events.bytescape.social`.
- **Frontend:** npm workspace restructure (git-moves, Vite configs, lockfile),
  `apps/events` SPA, `packages/events-ui` extraction, main app Events tab
  un-greyed onto the package, dead `EventsScreen.tsx` (superseded by
  `EventsLayout`) removed in the cutover.
- **Deploy:** new Caddy site block + static root for `events.bytescape.social`;
  build scripts gain per-app targets; existing `bytescape.social` behavior
  unchanged except cookie issuance.
- **Interop:** events created in Bytescape become visible to atmo.rsvp/OpenMeet
  users; network events we index carry their original author attribution — we
  never present others' events as ours.
- **Cold start:** day-one content = already-ingested 257 records + live firehose
  sweep of `community.lexicon.calendar.event` across the relay (atmo.rsvp,
  calendar.city, OpenMeet, Smoke Signal archive authors).
- **Repos/ops:** one additional static site to deploy; backend stays a single
  process — no new service.

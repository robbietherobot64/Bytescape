# Proposal — overhaul-wiki-content

## Why

The hosted wiki (`bytescape.social/wiki`, live since 2026-11-08) publishes content
that is stale, internally contradictory, and organized for neither of its two
audiences:

- **Stale/false published pages:** `index.md` and `getting-started/overview.md`
  still say `npm run dev`, call the feed refocus "active development" (frozen
  2026-11-06), and list Events as roadmap (shipped 2026-11-08).
  `architecture/README.md` presents AD-00 "no ActivityPub" as current while the
  dual-protocol pivot (2026-11-02) and `add-activitypub-integration` are the
  active direction; `backend/database.md` claims 47 tables (live: 57) and lists
  the dropped `events`/`event_rsvps` tables.
- **No user-facing answers:** nothing on the site answers the standing FAQs —
  accounts, invite codes, Bluesky/fediverse login and linking, import status,
  data ownership.
- **No developer onboarding path:** no "how to get involved" page, no picture of
  the npm workspace, no current-sprint view (complete vs active changes).
- **Tangential published material:** `product/prd.md` (38KB, explicitly *archived*
  in the precedence chain) and `design/screens/` (13 pages of internal v2 target
  state specs, ~450KB) are working documents, not public-wiki content.

## What Changes

- **New information architecture**, organized by audience: `Users` (overview, FAQ,
  events-site guide), `Developers` (getting started, contributing, current work),
  `Architecture` (system overview, database, decisions, AP pivot), `Product`
  (mvp-scope), with a rewritten landing page. Sections are ordered for reading
  (Home → Users → Developers → …), not alphabetically.
- **Rewritten pages** where published content is wrong or missing: landing,
  overview, architecture overview (dual-protocol truth), database map (live
  schema), plus supersession banners on `architecture/decisions.md` (AD-00 and
  stale AD-03/AD-01c lines) and status-line corrections on the AP pivot and
  stories cross-protocol docs.
- **Publish-set exclusions:** `wiki/product/prd.md` and `wiki/design/**` stay at
  their repo paths (precedence references and the domain-home rule keep working)
  but join `wiki/product/code-audit.md` in the publish denylist.
- **Publish tooling:** `deploy/wiki-build.py` gains directory-prefix denylist
  entries and a preferred section order for the nav manifest.
- **Path moves:** `wiki/backend/database.md` → `wiki/architecture/database.md`
  (single Architecture section); `wiki/getting-started/` and `wiki/backend/`
  removed as their content is replaced; empty `wiki/features/`, `wiki/frontend/`,
  `wiki/operations/` dirs dropped.

## Non-goals

- No app, server, or CI behavior changes beyond `deploy/wiki-build.py`.
- No edits to `wiki/product/mvp-scope.md`, `wiki/product/prd.md`, or any
  `wiki/design/screens/*` file (canon and working docs stay untouched).
- No new publish targets — the exclusion list only grows.
- No publishing of invite codes or other `docs/test-server.md` internals.

## Impact

- **Public site:** sidebar sections reorganize; `#/getting-started/*` and
  `#/backend/*` deep links break (site is one day old; every other page is
  reachable from the new landing). Published set shrinks by prd + design specs.
- **Repo:** `wiki/` gains `users/` + `developers/`; existing precedence
  references (`VISION.md`, `mvp-scope.md`) keep resolving.
- **Specs:** `wiki/publishing` deltas for the publish set, the section order,
  and the moved deep-link example.

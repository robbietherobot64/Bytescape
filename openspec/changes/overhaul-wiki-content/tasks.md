# Tasks — overhaul-wiki-content

## 1. Publish tooling
- [x] 1.1 `deploy/wiki-build.py`: denylist entries ending in `/` prefix-match;
      shared `is_denied()` used by both the copy loop and the staging guard.
      Verify: build fails if `design/` or `product/prd.md` would be staged.
- [x] 1.2 `deploy/wiki-build.py`: `SECTION_ORDER` (Home, Users, Developers,
      Docs, Architecture, Product) applied in `sort_key()`. Verify: staged
      `pages.json` sections come out in that order.

## 2. Structure
- [x] 2.1 Create `wiki/users/` and `wiki/developers/`; move
      `wiki/backend/database.md` → `wiki/architecture/database.md`; remove
      `wiki/backend/`, `wiki/getting-started/`, and the empty `wiki/features/`,
      `wiki/frontend/`, `wiki/operations/` dirs. Verify: `git status` shows the
      move/removals; no orphaned links to old paths remain in `wiki/`.

## 3. Content — users
- [x] 3.1 Rewrite `wiki/index.md` as the audience-routed landing page.
- [x] 3.2 New `wiki/users/overview.md` — what Bytescape is and what works today
      (grounded in STATUS "What works today").
- [x] 3.3 New `wiki/users/faq.md` — accounts, invite codes, Bluesky/fediverse
      login and linking, import status, feeds/stories/chat/events, data &
      privacy, moderation, what's coming.
- [x] 3.4 New `wiki/users/events.md` — the standalone Events site: URLs,
      records-on-PDS model, interop, main-app tab.

## 4. Content — developers
- [x] 4.1 New `wiki/developers/getting-started.md` — repo/workspace layout,
      local dev commands, tests, live environments.
- [x] 4.2 New `wiki/developers/contributing.md` — precedence chain,
      design-decisions-from-user rule, openspec workflow, evidence-based
      verification, tooling map.
- [x] 4.3 New `wiki/developers/current-work.md` — dated snapshot: complete vs
      active sprints (from `openspec/changes/`), pointers to STATUS.

## 5. Content — architecture & corrections
- [x] 5.1 Rewrite `wiki/architecture/README.md` — dual-protocol system
      overview, workspace components, current data model, AD summary with
      superseded markers.
- [x] 5.2 Rewrite `wiki/architecture/database.md` against the live schema
      (57 tables; calendar_* replaces events/event_rsvps; drop code-audit link).
- [x] 5.3 Supersession banners in `wiki/architecture/decisions.md` (AD-00,
      AD-01c Mobilizon note, AD-03 did:plc clarification). No history rewritten.
- [x] 5.4 Status-line updates: `ap-pivot-plan.md` (decisions resolved →
      add-activitypub-integration), `stories-cross-protocol.md` (AP leg now
      active work).
- [x] 5.5 Fix stale sign-in line in `docs/README.md`; update the
      `wiki/index.html` sidebar subtitle to name both protocols.

## 6. Exclusions
- [x] 6.1 Add `product/prd.md` and `design/` to the denylist with comments.
      Verify: staged tree contains neither; guard passes.

## 7. Verify
- [x] 7.1 Build staging; assert `pages.json` sections/order, excluded paths
      absent, expected pages present.
- [x] 7.2 Link check: every relative `.md` link in staging resolves.
- [x] 7.3 Stale-string sweep over staging (bare `npm run dev`, `47 tables`,
      `event_rsvps`, feed-refocus-as-active, `#/getting-started`).
- [x] 7.4 `openspec validate overhaul-wiki-content --strict` passes.

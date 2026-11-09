# Design — overhaul-wiki-content

## Information architecture

Nav sections come from top-level directories under `wiki/` (`section_of()` in
`deploy/wiki-build.py`), so the IA *is* the directory tree:

| Section | Pages | Rationale |
|---|---|---|
| Home | `index.md` + the four auto-published root docs (`VISION/STATUS/DECISIONS`, `docs/README`) | Landing routes readers to the two audiences; canon docs stay one click away |
| Users | `overview.md`, `faq.md`, `events.md` | Answers the standing FAQs: accounts, invite codes, Bluesky/fediverse login, import status, data ownership; `events.md` documents the flagship standalone site |
| Developers | `getting-started.md`, `contributing.md`, `current-work.md` | Workspace layout, local dev, test/verify conventions, the openspec workflow, and a dated snapshot of complete-vs-active sprints (living truth stays `STATUS.md`) |
| Docs | `docs/README.md` (auto-published root doc) | The canonical repo map; kept, not duplicated — new pages link to it |
| Architecture | `README.md`, `database.md`, `decisions.md`, `ap-pivot-plan.md`, `stories-cross-protocol.md` | One section for system design; `database.md` moves here from `backend/` so the section is complete |
| Product | `mvp-scope.md` | Ship gates; canon, untouched |

Section order is enforced in `sort_key()` via `SECTION_ORDER` (Home, Users,
Developers, Docs, Architecture, Product); unknown sections sort last. Page order
within a section remains alphabetical by title — acceptable because the landing
page carries the explicit reading order.

## Publish-set exclusions

`DENYLIST` grows from one exact path to support **directory prefixes** (entries
ending in `/` are prefix-matched) so `design/` needs one entry, not thirteen:

- `product/code-audit.md` — live vulnerability inventory (existing).
- `product/prd.md` — archived reference, below VISION and mvp-scope in the
  precedence chain; archived material is not public-wiki material.
- `design/` — internal v2 target-state screen specs (Plane/PRD-era working
  docs). Stays at its repo path: the domain-home rule ("product docs → wiki/")
  and every reference to it keep working; it just never reaches the site.

The build's staging guard checks the same helper, so a denylisted file that
somehow lands in staging still fails the build.

## Content accuracy rules

- **Shipped claims** come from `STATUS.md` "What works today" and the events
  change (36/36, live on the test host).
- **Active work** (ActivityPub integration) is described from the
  `add-activitypub-integration` proposal + landing commits (Mastodon sign-in,
  `AP_INGEST_ENABLED` ingest) — phrased as "rolling out", never as deployed.
- **Snapshots are dated.** `current-work.md` carries an explicit snapshot date
  and defers to `STATUS.md` as living truth, so it cannot silently rot.
- **Superseded decisions get banners, not rewrites** (owner choice): AD-00 and
  stale AD-01c/AD-03 lines keep their history with "Superseded/Clarified" notes
  pointing at the 2026-11-02 pivot.
- No invite codes, host-internal tables, or `code-audit` coordinates anywhere in
  published pages; `docs/test-server.md` stays repo-only.

## Deep links

`#/getting-started/*` and `#/backend/*` die with the old tree. The spec's
deep-link example scenario moves to `#/users/overview`. Site age (one day) makes
the breakage cost negligible; every old page has a successor reachable from the
landing page.

## Verification

1. `python3 deploy/wiki-build.py --out <staging>` — builds, prints page count.
2. Assert `pages.json`: section order = SECTION_ORDER; excluded paths absent;
   expected pages present.
3. Link check: every relative `.md` link in the staging tree resolves to a
   staged file.
4. Stale-string sweep over staged content: `npm run dev` (bare), "47 tables",
   `event_rsvps`, "feed refocus" as active, `#/getting-started` references.
5. `openspec validate overhaul-wiki-content --strict`.

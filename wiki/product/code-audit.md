---
title: Bytescape Code Audit vs MVP Scope
created: 2026-10-04
status: snapshot 2026-10-04 — evidence base for the keep/polish/cut roadmap; superseded items noted inline
---

# Code Audit vs MVP Scope

Audit frame: the six MVP demo steps in `mvp-scope.md`. Sources: two parallel
read-only code audits (frontend, backend) + build smoke checks, 2026-10-04.
**Bottom line: keep. All six demo steps exist end-to-end; the work is
consolidation and rewiring, not construction.**

## Build status

- Frontend: `tsc --noEmit` exit 0, `vite build` exit 0. Bundle ships an 897 kB
  `matrix-wasm` chunk (Matrix is dead per AD-01d) and an 806 kB main chunk.
- Backend: `cargo check` exit 0, dead-code warnings only.
- Tests: ~6 unit tests backend (3 `identity.rs`, 3 `import_facebook.rs`), **zero
  frontend tests**, zero integration tests. **(2026-11-19: frontend now has
  vitest unit tests — 11 `*.test.ts(x)` files under `apps/web/src` and
  `packages/map-ui`; the server suite is 420 tests. Still no browser/UI tests.)
  **(2026-11-30: frontend now has 33 `*.test.ts(x)` files; server suite is 555
  tests, counted as `#[test]`/`#[tokio::test]` attribute lines. Still no
  browser/UI tests.)**
- **VCS risk — RESOLVED (2026-10-04):** the codebase was fully gitignored at audit time;
  it is now under version control and the trees live at repo root. (Kept for history.)

## Per-step verdicts

| # | Step | Frontend | Backend | Verdict |
|---|---|---|---|---|
| 1 | Sign up | done — `BlueskyLanding.tsx` (76) + `LoginFlow.tsx` (118); no email/invite UI ~~(stale)~~ → **2026-11-30:** email + invite + Fediverse sign-in all shipped: `LoginScreen.tsx:65` flow map, `:193` invite-code input, `:112` `blueskySignup`, `:342` `mastodonStart` (Fediverse form at `:315-316`) | done — `api/auth.rs` (613, invite codes, verification, refresh) + `api/oauth.rs` (~~994~~ **1154, 2026-11-30**; Mastodon routes `:36-37` → handlers `:866`/`:905`, provider checks `:661,677`; helper `oauth/mastodon.rs`) + `oauth/bluesky.rs` (~~2048~~ **2481, 2026-11-30**, PAR+DPoP) | **keep** |
| 2 | Import | done — `ImportStep.tsx` (471) ZIP+SSE+4 live counters; **duplicate SSE reader** in `AccountsScreen.tsx` (~50 ln); ~~ImportStep mounted only via broken tour~~ → **2026-11-30:** mounted from `ImportScreen.tsx:24`, `ProfileScreen.tsx:391-395`, `ProfileFeed.tsx:269-273` | done — `api/import.rs` (996) SSE phases; `import_facebook.rs` (~~2040~~ **2331, 2026-11-30**) DOM+JSON parser; `import_instagram.rs` (~~880~~ **1754, 2026-11-30**); dead ~320 ln streaming fn; divergent stream/non-stream paths (non-stream skips contacts) | **keep + polish** |
| 3 | Friend matching | ~~**ORPHANED** — `ImportResults.tsx` (441): match list, badges, Follow-All; `sessionId` dropped by ImportStep → unreachable~~ → **FIXED (2026-11-30):** `ImportStep.tsx:294-298` gates `finishImport` on `session_id` and `:326-331` renders `<ImportResults sessionId={importResult.session_id} …>`; match list/badges/Follow-All reachable | done — handle matching (`certain`, auto-follow both directions) + mutual-archive reverse name matching (`likely`); `GET /api/import/{id}/social-graph`; N+1 queries; migration 035 gap (see below) | **keep + rewire** (smallest fix of the demo gaps) |
| 4 | Profile populates | done — `ProfileScreen.tsx` (638) → `ProfileGrid.tsx` (215) → 10 live widgets; `WidgetPosts` timeline, `WidgetPhotoGallery` lightbox | done — `api/profile.rs` (~~1402~~ **2363, 2026-11-30**) merges local+imported+linked posts, source/date filters; offset pagination, N+1 reshare resolution | **keep** |
| 5 | Customization | real drag/resize (`react-grid-layout/legacy`), `ProfileToolbar` palette, `WidgetThemeEditor`, music embeds (Bandcamp/SoundCloud/Spotify), custom links; GIF upload via gallery; **3 preset themes = dead CSS** (`styles.css` ~2745-3164) wired only to orphaned `ProfileEditForm`/`ProfileLayout` ~~(stale)~~ → **2026-11-30:** preset themes have a live UI — `api.ts:1306` `readPresetEffectiveValues` consumed by `SettingsScreen.tsx:12,68-69` and `WidgetThemeEditor.tsx:3,32`; `ProfileEditForm`/`ProfileLayout` no longer exist (0 hits in `apps/web/src`); no linked-GIF (Tenor/Giphy) widget | done — generic JSONB store: `users.widget_layout/widget_themes/theme/custom_css` (migrations 001/014/025); no widget catalog (frontend owns semantics) | **polish** — decide preset-theme story: rewire or delete ~600 lines |
| 6 | Feed | done UI — `FeedColumn.tsx` interest picker (min 3) → `saveInterests` → `subscriptionApi.bootstrap`; `FeedLayout.tsx` (756) two-phase seed/full; `PostCard.tsx` (1276) media-first render (HLS, carousel, grids); zero-friends → discover fallback | **rough** — `api/feed/mod.rs` ~~**3578-line monolith**~~ → **2026-11-30:** now a 9,879-line `feed/` directory (mod.rs + `sources`/`filter`/`normalize`/`sort`/`snapshots`/`paginate` + sibling `interest_sources.rs`), still one big file; **media-first ordering unimplemented — STANDS** (`has_media` written only at `sources.rs:2872,2901,2907,2921`, never queried by `sort.rs`); dual interest mechanisms / `feed_follow_status` unrouted (unverified 2026-11-30) | **rewrite/consolidate `mod.rs`**; keep clean submodules (`sources/filter/normalize/sort/snapshots/paginate`) + `interest_sources.rs` + `subscriptions.rs` |

## Demo blockers (small, ordered) — **SHIPPED 2026-10-07** (commits `fa26b5d`, `247cae0`) — kept for history

1. **Orphaned `ImportResults`** — the "find your friends" moment never displays.
   Fix: pass `session_id` from `ImportStep.onComplete` and mount the screen.
   *(Fixed as of 2026-11-30: `ImportStep.tsx:326-331` passes `sessionId`.)*
2. **Onboarding tour dead-ends at step 2** — coachmark targets
   `[data-tour="import-button"]`, which exists only in orphaned `ProfileFeed.tsx`;
   `CoachMark` retries 6× then renders null. Worse: `onboarding_complete='false'`
   re-routes to Profile on every reload (`App.tsx:88-97`).
3. **Preset themes invisible** — the "pick a theme" beat of the demo has no live UI.
   *(Fixed as of 2026-11-30: preset UI lives in `SettingsScreen.tsx:68-69` +
   `WidgetThemeEditor.tsx` via `api.ts:1306`.)*

## Landmines (fix before any external user touches it)

- `pds/mod.rs:643` `createSession` accepts **any password**; `:667` `getSession`
  returns `did:web:placeholder`; `oauth_server/mod.rs:457` DPoP jkt =
  `"placeholder_jkt"`; `api/identity.rs:12-13` return literal `"TODO"`.
  **(2026-11-30: all four RESOLVED —** pds tests assert real-password gating
  (`pds/mod.rs:2864` docs, `:2866` `create_session_is_password_gated_and_issuance_is_validated`,
  `:3015` "getSession is not a placeholder any more", `:2476-2478`/`:2912` reject old
  `pds_token_` shape); `placeholder_jkt` → 0 hits in `bytescape-server/src`;
  `api/identity.rs:12-16` now returns `StatusCode::NOT_IMPLEMENTED` "not
  implemented yet" with no literal `"TODO"`. **)**
- **Migration runner skips 12 files** (032-035, 037, 042-049; admitted in `055`
  header). `muted_accounts` (049) and `imported_contacts.category` (035) are
  queried by shipping code but absent from fresh DBs/backups — social-graph
  handler can 500. Replace with sqlx migrate before any deploy.
  *(2026-11-30: `migrations/` now holds 116 files (001-118); `db/mod.rs` has
  started wiring skips back in — e.g. `raw_sql(MIGRATIONS_032)` at `:334` — but
  120 `include_str!` vs 97 `raw_sql` calls leaves ~23 consts possibly unwired;
  the exact live skip list is unverified as of 2026-11-30. The `055` header
  admission remains the citable fact.)* Confirmed live
  2026-10-07: a fresh DB also lacks `users.visitor_count` (it exists in NO
  migration file) — signup 500s until patched manually.
  *(Resolved 2026-11-30: `visitor_count` now appears in
  `migrations/074_schema_drift_catchup.sql`.)* After any manual schema
  patch, restart the server: the pool's prepared statements otherwise raise
  `cached plan must not change result type`.
- `APPVIEW_CONSUMER=true` is opt-in → fresh deploy has an empty local index.
- Hardcoded `http://localhost:8080` in ~~4~~ **8 frontend files (2026-11-30)**:
  `vite.config.ts:25-26`, `AuthorHoverCard.tsx:6`, `ComposerModal.tsx:5`,
  `FeedLayout.tsx:14`, `PostCard.tsx:16`, `ExchangeScreen.tsx:172`,
  `utils/api.ts:3`, `utils/matrix.ts:11` (`EventsColumn.tsx` no longer exists).
- Composer exists (`ComposerModal.tsx`, 190 ln) — answers the open MVP question
  cheaply if a post composer is wanted in v1.

## Dead-weight inventory (cut candidates)

> **2026-11-19:** since this audit, chat (DMs + group chat), events (incl. the
> standalone site), and Exchange/classifieds have shipped and are live — the
> chat/events/exchange/forum entries below are historical, not current cut
> candidates.

> **2026-11-30:** further corrections to the entries below — `bluesky_chat` is
> now load-bearing (routes merged at `api/mod.rs:64`, background sync started
> at `main.rs:107`); `rss_sync` **never started — STANDS** (`rss_sync.rs:8`
> defines `start_rss_sync`, spawns via `worker::spawn_supervised` at `:9`, but
> zero callers anywhere in `bytescape-server/src`); `google_import` is now
> **OAuth-real / import-noop** (real token exchange at
> `google_import.rs:55-75`, but the three workers only run
> `UPDATE import_sessions SET status='completed'` at `:82,88,94` — session +
> OAuth implemented, data import unimplemented); the ~420 lines of preset-theme
> CSS are no longer dead (live UI: `SettingsScreen.tsx:68-69`,
> `WidgetThemeEditor.tsx`). Still live cut/hygiene candidates: matrix shim,
> Lemmy remnants, `games` orphan table, vendored-unused
> `rsky-firehose`/`palomar-sync`.
>
> **2026-12-05:** `rss_sync` correction — the worker now starts in production
> (`main.rs` spawns it supervised); the never-started claim above is stale.

**Frontend ~2,900 lines + deps:** 19 orphaned files (~2,460: `ImportResults` is
NOT dead — rewire it; the rest is), ~420 lines dead preset-theme CSS,
`matrix-js-sdk` dep + `utils/matrix.ts`, `utils/crypto.ts`, `utils/formatSource.ts`,
duplicate SSE reader. Non-MVP screens still in nav: Forums (334), Exchange (499),
Events (596 + orphaned `EventsScreen.tsx` 317), Chat (~390).

**Backend ~3.5k+ lines:** events stack (843 + db + 4 migrations, Mobilizon
leftovers, no-op `bootstrap_event_follows`), forums (295), exchange (410),
matrix shim (326), bluesky_chat (742), rss (428) + rss_sync (137, **now started —
see 2026-12-05 note above**), google_import (106, **pure stub** — marks "completed" without
importing), wall, cached_posts (unused inserts), Lemmy remnants (~10 dead match
arms + `fix_lemmy.py`), `games` orphan table, `rsky-firehose`/`palomar-sync`
vendored-unused. Load-bearing keepers: `vendor-rsky-min` (rsky-repo MST/commits
for the PDS), appview consumer + endpoints, auth/oauth, import parsers, profile.

## Roughness totals

- 0 TODO/FIXME in frontend (roughness is architectural, unannotated); 6 TODOs in
  backend (the landmines above).
  **(2026-11-30: 0/0 real `TODO`/`FIXME` word-boundary matches on both sides —
  the earlier 8/2 naive-grep counts were substring false positives inside
  `MASTODON_*` constants ("MASTO-DON" contains "TODO").)**
- ~15 `console.log` debug lines in feed hot path; multiple silent `catch {}`;
  `#![allow(dead_code)]` at top of `api/mod.rs` and `db/mod.rs`.
  **(2026-11-30: 0 `console.log` in `apps/web/src`; `#![allow(dead_code)]`
  STANDS at `api/mod.rs:1` and `db/mod.rs:1` — now 13 sites total.)**
- Frontend size: ~14,100 TS/TSX lines + 6,097-line `styles.css`. Backend src:
  ~30,000 lines (92 files). Monoliths: `feed/mod.rs` 3578, `oauth/bluesky.rs`
  2048, `import_facebook.rs` 2040, `profile.rs` 1402.
  **(2026-11-30 `wc -l`: frontend 29,922 TS/TSX + 9,045 CSS; backend 135 `.rs`
  files / 95,854 lines. Monoliths now: `api/feed/mod.rs` 9,879 (inside a
  `feed/` directory with `sources/filter/normalize/sort/snapshots/paginate`
  submodules), `oauth/bluesky.rs` 2481, `import_facebook.rs` 2331,
  `import_instagram.rs` 1754, `profile.rs` 2363, `api/oauth.rs` 1154.)**

## Verdict

**Keep — from scratch is not justified.** Steps 1, 2, 4 are demo-able today
(import via Accounts fallback), step 5's editor is real, step 6's UI is done.
The demo gaps are rewiring (ImportResults, tour selector, preset themes) — days,
not months. The real work is: (0) put code under version control, (1) demo
blockers, (2) security/migration landmines, (3) dead-weight cut (~6.5k lines
across both sides), (4) feed `mod.rs` consolidation + media-first mode.

**2026-11-30 addendum:** demo blockers 1 and 3 are fixed (ImportResults wired,
preset themes have live UI) and Step 1's auth surface now covers email, invite,
Bluesky OAuth, and Mastodon sign-in — see the dated rows/landmine notes above.
Remaining structural work unchanged: migration-runner hygiene, media-first
feed ordering, `feed/mod.rs` consolidation. Migration skip list and the
`feed_follow_status`/dual-interest claims are unverified as of 2026-11-30.

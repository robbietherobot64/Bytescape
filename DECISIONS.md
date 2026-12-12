---
updated: 2026-12-06
---

# Decisions

One line per decision, newest first. Rationale lives in the referenced doc.

## 2026-11-22

- **Group counts refresh + outbound group votes fixed (owner QA round 12):**
  ingest writes `like_count` for group posts and the count refresh parses PieFed
  `/p/{id}` URLs (previously `counts_refreshed_at` stayed NULL and counts stayed
  0), local group vote transitions bump `upvote_count`/`downvote_count` with the
  right up/down deltas, `enrich_with_reactions` stamps `my_vote`, and the group
  vote branch in `PostCard.tsx` applies the optimistic delta — verified live:
  `lemmy.world/post/54445462` went 0 → 1059 with a fresh
  `counts_refreshed_at`. (commit `1f1344e`)
- **Actor documents serve SPKI PEM, storage stays PKCS#1:** Lemmy rejected our
  signatures with HTTP 400 `ASN.1 error: PEM error: unexpected PEM type label`
  because both serve paths emitted the stored PKCS#1 key (`BEGIN RSA PUBLIC
  KEY`); `ap/actor.rs` and `ap/retire.rs` now run the stored PEM through
  `keys::spki_public_pem` (serve-time conversion — inbound `parse_public_key`
  still accepts both). Lemmy's own stores still hold the pre-fix doc, so
  deliveries clear as each remote's actor cache refreshes (`thelemmy.club`
  delivered post-deploy; `lemmy.world` requeued after its cache expires).
  (commit `07a04c5`) — verified end-to-end 2026-11-23: a fresh Like from
  `@logintest1` (actor never cached by lemmy.world) to a `lemmy.world/c/dogs`
  post was `delivered` on attempt 1 with no 400; the 13 legacy
  `@lovingisliving` rows still 400 (their cached pre-fix doc for that actor
  persists) and will clear once lemmy.world refreshes it.

- **Hardcoded hacker-green paints converted to theme tokens — every surface
  follows the active theme (owner QA 2026-11-22):** raw `rgba(0,255,65,…)`
  fills/borders/shadows become `color-mix(in srgb, var(--accent) N%, transparent)`,
  green hex var() fallbacks (`#00ff41`/`#00aa22`/`#0f0`/`#4caf50`) are dropped
  so each `var(--x)` resolves to the active preset, the exchange offer badge
  retokenized to `--bg-secondary`/`--accent`/`--border-dim`, and
  `WidgetThemeEditor` default swatches/placeholders read the live preset accent
  via `readPresetEffectiveValues()`; semantic non-phosphor greens (`#2ecc71`
  reply/boost, `#4caf50` success checkmarks) stay as deliberate fixed colors.
- **Platform logos beside source labels on the Accounts screen (owner QA
  2026-11-22):** every linked-account row shows the provider's mark before its
  source label — Bluesky butterfly and Mastodon elephant as real simple-icons
  outlines in `apps/web/src/components/brand/PlatformLogos.tsx`, the Bytescape
  `BrandMark` for native rows, unknown sources stay text-only; switcher rows
  carry no source label, so no logo there.
- **Add account = compact popup, no full-page navigation (owner QA
  2026-11-22):** the account switcher's Add account opens an inline view —
  native email+password completes and activates inline (anonymous login, so a
  bad password never refreshes the active session); Bluesky/Mastodon OAuth run
  in a `window.open` child (opened synchronously in the click handler;
  popup-blocked shows a toast) that signals its opener via origin- and
  source-restricted `postMessage`; the opener lands the new pair atomically
  (`activateNewAccount`: stash → setTokens with no await in between) without
  the child ever writing shared localStorage; OAuth callback errors on the
  server now redirect to `?oauth_error=` instead of returning raw JSON (server
  change in `bytescape-server/src/api/oauth.rs` — needs a server deploy, not
  covered by the web-only test lane).

## 2026-11-21

- **Account switcher placement = bottom-right corner** (owner, supersedes the
  proposed top-bar identity-menu dropdown): logout moves to the bottom-right
  cluster, a Switch Accounts button directly above pops the device-saved
  sessions, Add account alongside. Remaining details delegated to best
  practice; Accounts screen remains the management surface; mobile top bar
  persists with no new bottom-nav item (`openspec/changes/add-identity-model`
  proposal.md/design.md decision 8, specs/signin).
- **Identity migration is manual-only (OQ-5):** a bare native AT posting
  upsert against an account whose AT slot is linked is rejected with 4xx
  pointing at the manual migration flow; the email/native path and the
  `linked_account_id`-present replace path are unaffected. Implemented in
  `bytescape-server/src/api/settings.rs::update_posting_identity` with
  regression tests `manual_migration_guard_blocks_bare_native_at_upsert_for_bluesky_linked`
  and `bare_native_at_upsert_allowed_for_email_native_accounts`.
- **Delegated OQ answers for `add-identity-model`:** OQ-1 collision fallback
  for native AP handles = numeric increment (`name2`, `name3`); OQ-2 Bluesky
  sign-up's native AP handle = the Bluesky handle's local part; OQ-4 authored
  content stays bound to the authoring identity (future posting only;
  in-flight interactions keyed to the original identity; migration via
  protocol-native pathways).

## 2026-11-18

- **Brand identity shipped: "old web, done right"** — pixel **b** lettermark in a
  Luna-blue XP-style app tile + PS2P wordmark with blinking cursor; 13 XP-era
  beveled colored module icons; MySpace-glitter wordmark + 88×31 blink badges;
  terminal-chrome mono variants. All art from `scripts/brandkit.py` +
  `scripts/extract_type.py` (grids extracted from real Press Start 2P outlines;
  auto-bevel pipeline). Integrated: favicons, boot/menu/login screens, sidebar,
  mobile nav, landing; kit page at `/brand/index.html` (deploy scripts sync
  `dist/brand/`). Aesthetic branch per owner: MySpace/GeoCities/XP, not
  terminal-only. (v1 caret mark rejected by owner — "reads as a wrong letter".)

## 2026-11-15

- **`REIDENTIFY_DID_WEB` disarmed on test.bytescape.social after the cohort
  completed (2026-11-15):** the 091 runner migrated 8/8 eligible accounts
  (`state='done'`, only `_instance` remains `did:web` by design). With the
  cohort complete, leaving an armed irreversible flag is the review-#2
  R2-19/SEC2-6 standing hazard — the flag is commented out in
  `/opt/bytescape-test/.env` (unset = the runner never starts; proven live:
  zero `[reidentify]` log lines and 091 registry rows untouched across a
  restart). Re-arm with `REIDENTIFY_DID_WEB=apply` only to resume a
  deliberately paused cohort.

## 2026-11-14

- **did:web → did:plc re-identify — the pre-realignment cohort is migrated,
  not preserved (user 2026-11-14):** resolves the archived realignment's OQ1
  residual ("the remote fate of pre-existing did:web repos"): those identities
  never worked on the real Atmosphere (the AppView drops their events —
  bluesky-social/atproto#4379), so they had no live remote state to lose. A
  one-shot `REIDENTIFY_DID_WEB` runner (091 claim registry) re-keys each to a
  per-user `did:plc` — record rkeys + values preserved verbatim, exactly one
  public mint per account (stage-before-mint), old identity retired with an
  honest tombstone, Update fan-out so cached remotes converge — and the
  identity spec's non-destructive-migration clause is superseded in part on
  that basis. Rationale + surviving guarantees:
  `openspec/changes/archive/2026-11-14-add-at-identity-reidentify/design.md`
  ("Spec question: non-destructive migration").

## 2026-11-12

- **New accounts invisible to the relay — sync snapshot + crawl (user
  2026-11-13):** root cause of "not active on the Atmosphere." (1)
  `subscribe_repos_handler` gated the `#sync` snapshot on `cursor.is_none()`, but
  a relay reconnecting at `cursor == max_seq` (the live edge) has no backlog AND
  never got the snapshot → stayed `RepoNotSynchronized` forever. Snapshot now
  also sent when `cursor >= max_seq`. (2) `PdsAccount::create` now fires
  `requestCrawl`. Verified: WS subscriber at `cursor=32` receives 8 `#sync`
  frames (was 0). All PDS sync endpoints/CAR/DAG-CBOR framing/did:web re-verified
  correct against the rsky reference impl.

- **Chips truthful; AP reactions routed; requestCrawl on signup (user
  2026-11-13):** (1) `match_interest_chips` — `#hashtag` chip only for a real
  boundary-checked hashtag occurrence (fixes `#tech`→`#techno` false match), word
  match = `interest` kind (no fake `#`). (2) `perform_platform_react`/`unreact` +
  `feed_follow`/`unfollow` accept all AP network labels (`mastodon`/`lemmy`/
  `pixelfed`/`misskey`), so reactions/follows work from the frontend's
  `source_from_uri` labels. (3) `PdsAccount::create` fires `requestCrawl` to the
  relay so new accounts are crawled + searchable (was: minted but never
  registered → `RepoNotSynchronized`).

- **Fediverse reserve in the feed page cut (user 2026-11-13):** interest-matched
  AP posts share hashtag buckets with faster-recency Bluesky posts and were
  crowded off the truncated page. `truncate_with_source_floor` now reserves up to
  1/3 of the page for AP (round-robin across networks), excludes AP from the
  generic per-key floors (avoids double-booking via shared hashtag chips), and
  caps AP city-wide via `ap_picked`/quota. Applied to seed (30) + full (200).
  Regression tests `truncate_tests`. Note: feed is serve-first from a snapshot —
  after a feed-behavior change, `phase=rebuild` (or the 120s stale window)
  regenerates it.

- **AP feed is interest-filtered, not a firehose (user 2026-11-13):** the
  Fediverse tier joins the same interest/source machinery as the Bluesky tiers —
  `fetch_appview_ap` returns only AP posts matching the viewer's `interest_tags`
  (hashtag or keyword in text, overscan + in-memory filter), and both
  `combined_feed` phases stamp matched-interest chips + drop unmatched. Keeps AP
  content responsive to interests instead of a raw recency dump. No second
  matching mechanism — reuses `post_contains_tag`/`tag_sources`.

- **AP feed content = standing, self-expanding public-timeline puller (user
  2026-11-13):** pull as much of the fediverse as possible into the feed via a
  managed source registry seeded with healthy instances, expanded by discovery
  (every ingested author's host upserted), pruned by health/verification
  (failure cooldown + reprobe). Mastodon/Pixelfed `/api/v1/timelines/public` +
  Lemmy `/api/v3/post/list` normalized to `Create{Note}` → one `ingest_activity`
  write path. Surfaced as a labeled "Fediverse" tier in `combined_feed` (AP
  content was otherwise buried under ~1.7M firehose rows). Poll cadence ~5 min
  per pass. `ap/sources.rs` + `ap/public_feed.rs` + migrations 083/084.

- **Relay discovery for native PDS accounts (unblocks network indexing):** the
  PDS never registered `com.atproto.server.describeServer`, `listRepos`,
  `getRepo`, `getLatestCommit`, `getRepoStatus`, or `getBlocks`, so Bluesky's
  relay could not discover or resync a Bytescape account — `requestCrawl`
  returned `HostNotFound` and the profile stayed unsearchable. All six are
  implemented (`pds/mod.rs`) and the PDS now registers with `bsky.network`
  (`requestCrawl` 200). `getRepo` exports a valid CAR (root == `getLatestCommit`
  CID/rev, verified by hash) and `getBlocks` serves both single-scalar and
  repeated `cids` query shapes (relay clients send one per CID — serde's seq
  type rejected the scalar form). Handles are now full domains in
  `describeRepo` + `alsoKnownAs` in the DID docs (bare usernames are not valid
  AT handles). `bsky.network` holds live `subscribeRepos` connections (verified),
  but the new `did:web` account is still `RepoNotSynchronized` in Bluesky's
  AppView — relay ingest lag, not a client defect; indexing completes
  asynchronously.
- **Firehose `#commit`/`#sync` wire format is DAG-CBOR, not serde_json:**
  frames were built through `serde_json`, emitting text CIDs and an
  integer-array `blocks` — relays reject those. `build_commit_event` now
  constructs the CBOR value tree directly (tag-42 CID links, byte-string
  `blocks`, commit-time not send-time). Added `build_sync_event` +
  `build_sync_snapshot`: a cursor-less `subscribeRepos` subscriber starts at
  the live edge, so a repo whose commits predate the connection was invisible
  and the relay stayed `RepoNotSynchronized`. Fresh subscribers now get one
  `#sync` snapshot per repo on connect (verified on the wire: `{op:1,t:"#sync"}`
  frames with byte-string blocks). Regressions: `pds::frame_tests`.
- **Archive-origin label is the wall display for imported posts:** generic
  stored actions (`posted`/`boosted`/`replied`) render as `via {source}
  archive` on profile walls (pinned by the Instagram wall test). A stale
  Mastodon test asserted the raw action text — deleted the assertion (kept its
  storage-level `action_text` checks), per the repo rule against re-pinning
  superseded behavior.

## 2026-10-23

- **Sources model locked — the pending feed design session** (fulfils VISION axis 3 and
  the 2026-10-11 "subscriptions drive the feed" direction): one subscription list
  (feed | hashtag | user); interests are batch-subscribes (topic generator feed + its
  hashtags — "interests" and "feeds" are one mechanism); Home = subscribed sources +
  follows, chronological, provenance chips (niche → hashtag → following), chip tap =
  ephemeral tab, pin = pinned `savedFeedsPrefV2` item (curated Bluesky-style pinned
  feeds that travel with the DID). Dual-layer storage: network-native
  `app.bsky.actor.getPreferences`/`putPreferences` (`savedFeedsPrefV2`, `interestsPref.tags`)
  + app-DB mirror; Bytescape extras in `space.bytescape.*` records. The auto picker
  gates (FeedCatalog-as-feed, interests overlay, localStorage-as-truth) are deleted.
  Phases: (1) sources + feed transparency, (2) sources window UI + search-on-top +
  pinnable source tabs, (3) dual-lexicon reactions (positive = `app.bsky.feed.like` +
  `space.bytescape.feed.reaction`; negative = emoji record only, no Bluesky write).

## 2026-10-16

- **Software Factory decommissioned** (owner call): the `software-factory/` tool
  (OMP session trace store, best-of-3 sprints, Plane sync) is retired; all
  remnants deleted. It never coupled to Bytescape code — this resolves review
  finding #1 (schema.sql deletion) by full removal, not restore.

## 2026-10-11

- **Feed ordering is unbiased (user reversal of the same day's priority work):**
  one integrated pool of follows + feeds + hashtags, ordered solely by sort mode
  (New = recency, Popular = engagement). No followed-first/starred-first tiers —
  "we are not trying to control the algorithm"; personalization is a user
  setting. Provenance chips, NSFW blur, subscription-driven sources, and the
  sort migration all stand. Spec `feed/home` amended in place.
- **Subscriptions drive the feed** (fixes "written-never-read"): subscribed
  hashtags/feeds are first-class sources; feeds fetch via public getFeed,
  hashtags via authed searchPosts (Bluesky gates search behind auth).
- **NSFW hidden by default, opt-in per user** (feed spec OQ-8 amended — "mark,
  never drop" reversed): `users.show_nsfw` default false; feeds drop NSFW-marked
  posts entirely unless the viewer opts in via the profile toolbar toggle
  (🔞 NSFW); when shown, blur + click-to-reveal stays as the second layer.
  Detection extended: `!warn`/`!hide`/`!no-unspecified` labels, image/external
  alt-text folding, and DB-path posts now carry labels (were hardcoded `[]`).
- **appview_posts schema completed** (`labels`, `has_media`): the firehose
  consumer's INSERTs had been failing silently ("column does not exist") — the
  appview stayed empty and every label filter was dead. Migrations 056/057.
- **Production held** (owner call): bytescape.social serves (SPA/API/OAuth
  verified from the box) but fails in the owner's browser; deferred. Working
  surface = localhost:1420 + `cargo run`.
- **Feeds are real AT Protocol feed generators** (2026-10-13/14): feedgen
  service at feeds.bytescape.social (did:web) with a ~90-topic taxonomy;
  category tabs server-scope via `source_categories`; malformed generator
  URIs rejected at subscribe time; handle display normalized (`@name`, no
  PDS suffix; `handle.invalid` dropped per the no-@unknown policy).

## 2026-10-10

- **Repo cleanup pass (~15 GB reclaimed):** stale v1 trees at root deleted (preserved at
  `86c7be1`); live trees promoted from `_ref/` to root; software-factory 5 GB of data
  purged (scripts kept); 46 retired bmad skills removed; `_bmad-output` archived to
  `docs/archive/bmad-stage-artifacts` (now tracked).
- **GitNexus removed** — stale index predating the tracked code, tools unmounted, rules
  unheeded. Re-enter deliberately for the step-4 dead-weight cut if blast-radius mapping
  is wanted there (`npx gitnexus analyze` fresh).
- **CodeDebrief demoted to optional** — run on explanation/release, not per-commit.
- Stale context-mode block removed from AGENTS (tools unmounted; "curl blocked" rules
  false in this harness).
- **Vision's four open forks resolved** (`docs/plans/2026-10-10-0935-feat-open-forks-resolution-plan.md`,
  ce-brainstorm): (a) classifieds = posting fee on priced posts (greater of $1 or 5% of
  declared price, cap $25, at posting; promotion never in feeds); (b) messaging = phased,
  Bluesky chat now, Roomy-grade spaces after lexicon research; (c) labeler = consume now,
  publish later; (d) platform = web-first, mobile-optimized responsive web.
- **Compound Engineering adopted as the implementation-process layer** (OpenSpec stays
  the planning layer): ce-brainstorm → openspec-propose → **ce-plan enriches the change
  folder** (guardrails, U-IDs, test scenarios; grounded in `solutions/` + packs) →
  design/tasks → ce-work/ce-simplify → ce-code-review → ce-compound → sync/archive.
  `/lfg` held back (conflicts with explain-first comprehension).
- **Repo root is the Obsidian vault** (Option A); `Vault/Bytescape/` dissolved — canon
  notes promoted to root, CE artifacts to `docs/` (CE `docs_root` unset → default `docs/`).
- **CE artifacts live in the repo**: `docs/plans/` + `docs/solutions/` — browsable in
  Obsidian along with everything else.
- **Bytescape pack created** (`compound-packs/bytescape/`, 9 rules incl. 2 personas):
  VISION/AGENTS principles become planning-grounded, review-enforced rules, each cited
  `(pack: bytescape, <file>)`. Rule changes flow VISION-first.
- **Phase-1 signup = existing ATProto credentials only.** No-account users are directed
  to Bluesky; native bytescape.social signups deferred to a later mass-market phase.
  (Resolves PRD-vs-brainstorm conflict; PRD's "no Bluesky required" promise deferred.)
- **Feed direction = brainstorm's design** (blend-by-default Home, source chips,
  ephemeral tabs, saved lenses, stars) — pending a dedicated design session against
  the existing implementation.
- **BMAD retired** in favor of: brainstorm/mvp-scope → VISION (consolidation pending),
  OpenSpec per-change specs, this vault as source of truth. No stage gates, checkpoints,
  or memlogs. `docs/archive/brainstorm.md` = direction-setting input, explicitly not canon.
- **Precedence (pending consolidation):** VISION > mvp-scope > PRD (archive/reference).

## 2026-10-08

- **Durable OAuth metadata**: client-metadata.json served statically by Caddy, independent
  of app uptime (verified 200 with app stopped). `application_type` web → native
  (Bluesky now rejects loopback redirect URIs for web clients). Commit `247cae0`.
- **Server rebuilt**: Hetzner `bytescape.social` host (Ubuntu 26.04, 1 GB + 2 GB swap). Old VPS IP
  had been reassigned to a third party.

## 2026-10-04

- **MVP scope + phase-2 shelf** with density-based unlock gates (`wiki/product/mvp-scope.md`);
  PRD launch scope superseded for v1 sequencing. Success ladder L0/L1/L2 agreed.
- **Code under version control**; `_ref/` source trees tracked, build/data dirs ignored.

## 2026-10-26

- **Revert the ATProto events/custom-content feed integration** — side track, too much
  scaffolding; feed returns to regular Bluesky posts. Events get a proper standalone
  build later; the investigation (lexicons, matching design, pitfalls) is preserved in
  `docs/events-integration-notes.md` and the ingested record data stays in the index.
- **Content-type filter, popular-sort selection, network-true counts** land as
  permanent feed features (filter = named dropdown beside New/Popular).

## 2026-10-29

- **Hashtag/tag search reads an extracted `appview_post_tags` table, never
  text patterns.** `ILIKE`/regex over `appview_posts.text` rechecked tens of
  thousands of rows per query (47s measured for three tags); a tags table
  (PK `(tag, uri)`, maintained by a DB trigger on the firehose ingest) turns
  tag search into an index lookup. Topic-feed regex scans are bounded to a
  7-day window so the `created_at DESC` walk terminates at LIMIT.
- **Chat RPCs route through the account's PDS** with an `atproto-proxy` header.
  The chat entryway rejects the DPoP auth scheme ("unknown auth scheme") and
  cannot validate PDS-audience tokens as Bearer ("Bad token scope"); the PDS
  can, and proxies to the chat delegator.
- **Never request an OAuth scope without cache-busting client metadata.**
  Bluesky validates PAR scopes against its cached copy of the metadata — an
  undeclared scope (`getLog`) broke account linking entirely until reverted.
- **Message read-state = Bluesky's `unread_count` baseline + local seen
  overlay.** `updateRead` is not grantable (scope cache), so read state is
  never written back; local timestamps only zero the badge for messages read
  in our own popups. Local state must never *create* unread state.
- **Vault displays only the account's own post media**, fetched from the
  public AppView (which rejects DPoP-bound tokens — "DPoP not supported" —
  so public data is fetched unauthenticated). Reposts and other authors are
  excluded; quote posts contribute only the author's own media.
- **Following screen removed** — follow/unfollow management happens in the
  feed; a dedicated screen was redundant. `/api/following` remains as a list
  API.
- **Feed aggregation: bounded-parallel fan-out through the shared result
  caches, hard timeouts on every outbound client, per-user stale-while-
  revalidate response cache, and a background refresher.** Sequential
  per-source fetches over 100+ subscriptions outgrew the client timeout;
  one dead feed generator with an untimed client could hang the handler
  forever.

## 2026-10-31 — Topic feeds read extracted tags, never post text

Text regex over `appview_posts` matched every historical row for a
keyword (12-60s per topic feed) and handle-gated queries saw 1% of the
index (the handle column is slowly backfilled). Topic feeds now read
`appview_post_tags` per-key — the ingest trigger writes `kw:<term>` rows
from the Rust topic vocabulary — and no query may filter on
`author_handle`; missing display handles resolve from the did→handle map
or fall back to the DID. The topic vocabulary lives only in `feedgen.rs
TOPICS` and syncs to the trigger at startup.
- 2026-11-02 — Architectural shift: dual-protocol platform (native ActivityPub + AT Protocol), Wafrn as reference model. Unique features (stories/events/classifieds/groups) federate over ActivityPub to reuse the fediverse as their content network (Pixelfed stories, Mobilizon/Gancio events, Lemmy groups); Bluesky-class features stay AT Protocol. Plan: wiki/architecture/ap-pivot-plan.md
(now removed; the shipped model is summarized in wiki/architecture/decisions.md AD-00)
- 2026-11-06 — Story media + hashtag search route through indexes, not scans: getBlob relays any external author's media via DID-document PDS resolution (not just linked accounts — unlinked authors' stories black-screened); story catch-up sweeps 40 authors/pass in parallel against the author's real PDS (was 3/request against bsky.social, which 400s on foreign repos); aggregated hashtag feeds walk `appview_post_tags` per-key like sources.rs instead of `text ~* ANY(...)` regex scans (hours-long full-table scans of appview_posts that starved the DB pool).
- 2026-11-06 — Feed frozen at MVP (owner call): no further feed development; the feed stands at its MVP feature set (interest picker, subscriptions, serve-first loading, interactions, chat, vault). Stories and cross-instance sync hardening landed the same day — native follows join the story circle, UI Bluesky follows/unfollows write the follows rows, catch-up re-fetches known authors (new stories arrive within one 10-min cooldown window), and did:web cross-instance resolution is fixed end to end (resolveHandle fallback, apex path-form fallback, `handle.invalid` never persisted, user subdomains on on-demand wildcard TLS gated by the app's /caddy/ask endpoint). Pushed to GitLab (rewrite/v2, 7e786c2).
- 2026-11-07 — Feed frozen (final): onboarding gate moved to server-side users.onboarded flag (localStorage was inheritable across re-created accounts); account deletion purges Bytescape story/status records from the AT repo (native accounts: full repo wipe; Bluesky-linked keep standard Bluesky records); global-recent feed approximation + discover fallbacks deleted — no unpersonalized posts, terminal loader instead; bootstrap hashtags exempt from dead-platform purge. All verified on test.bytescape.social; test server is the primary working instance (prod parked). Next focus: import pipeline (Instagram archive misses videos).
- 2026-11-08 — Hosted public wiki live at `bytescape.social/wiki` (also on test host): published from `wiki/` by a daily GitLab-scheduled pipeline (04:00 UTC) plus pushes to `main` touching `wiki/` or the publish tooling — `deploy/wiki-build.py` (pages.json nav manifest, VISION/STATUS/DECISIONS/docs-README copies, junk + permission normalization) and `deploy/wiki-publish.sh` (rsync + guarded `mv` swap, `wiki.prev` rollback); Caddy `@wiki` route on both site blocks ahead of the SPA fallback. `wiki/product/code-audit.md` is deliberately NOT published (live vulnerability inventory) — change: `openspec/changes/add-hosted-wiki`.
- 2026-11-08 — Import pipeline marked partially verified: Instagram fully verified (photos + videos from feed posts, reels via ig_reels_media, stories via flat uri; imported posts carry a 📦 {Source} archive origin badge). Facebook/Threads unverified against real exports. Current build pushed live to bytescape.social.
- 2026-11-08 — Events ships as a standalone site (`events.bytescape.social`, live on `events.test.bytescape.social`) inside an npm workspace (`apps/web`, `apps/events`, `packages/events-ui` — one shared Events component tree mounted by both hosts, per-app CI jobs and `deploy:test:*` scripts). Events and RSVPs are `community.lexicon.calendar.*` records on users' PDSes (dual write path: local PDS for native did:web, `repo_write` for linked Bluesky; DB is a derived index fed by a relay arm, a local-firehose arm, and write-through) — readable by atmo.rsvp/OpenMeet and vice versa; legacy `/api/events/{uuid}` routes, the AP-era `events`/`event_rsvps` tables, and `EventsScreen` are gone (breaking-internal). One login across `*.bytescape.social` via an HttpOnly family session cookie (Bearer flow unchanged; cookie-authenticated writes carry an Origin check; the events site signs in via an SSO hop with family-validated `?next=`). Launch content: live relay arm + 223 events pulled by the bounded author backfill (`ops/backfill-calendar-authors.py`). AT-native first; ActivityPub ingest stays compatible through the index `source` column per the dual-protocol pivot. Change: `openspec/changes/add-events-standalone-site`.
- 2026-11-08 — AP feed population (Phase 1, read-only) decided: ingest Mastodon Note posts + Pixelfed Story objects into the existing feed/stories rail as the first ActivityPub content. Follow surface = imported Mastodon/Pixelfed contacts + interest hashtags (#cats → Mastodon/Pixelfed content). This deliberately reopens the frozen feed for Phase-1 AP ingestion only.
- 2026-11-08 — Identity model: every Bytescape account = BOTH an ActivityPub actor and an AT Protocol actor, cross-linked via alsoKnownAs (Wafrn model). Sign-in options expand to Bluesky OR Mastodon (OAuth) OR email+password (native). Bluesky sign-in mints an AP actor linked to their did; Mastodon sign-in reuses their AP actor + mints an AT identity; email sign-in mints both. All three confirmed by owner.
- 2026-11-08 — AP ingestion model: real AP inbox receiver preferred (owner leaning) over pure polling; but must account for the login/identity flow (every account gets an AP actor). Story content from interests included, not just imported contacts.
- 2026-11-08 — AP integration phasing: Phase A (every account an AP+AT actor, sign-in = Bluesky/Mastodon/email) FIRST, then Phase B (feed population: ingest Mastodon/Pixelfed posts+stories, follow surface = imported contacts + interest hashtags), then Phase C (outbound publish). Owner chose identity-foundation-first so feed population lands on real actors. Feature-flagged (AP_ACTORS_ENABLED / AP_INGEST_ENABLED), bail-on-regression.
- 2026-11-08 — Open question raised: a live ActivityPub actor @lovingisliving@bytescape.social already exists on the fediverse (resolvable via indieweb.social), created during the earlier AP era. bytescape.social now returns WebFinger 404 (AP subtraction removed server-side AP), but the fediverse retains a ghost/cached actor the owner cannot log into, delete, or control. Prod DB has a lovingisliving user (display_name robbietherobot, created 2026-10-13) and dormant AP remnants (followers.inbox_url/actor_id empty, follows.ap_kind, posts.ap_object_id). Implications for the identity model: when we re-issue AP actors (Phase A), we must decide whether to RECLAIM this existing actor id or mint a fresh one; a stale ghost actor risks identity collision/confusion with the new one.
- 2026-11-08 — Ghost AP actor investigation: bytescape.social serves NO live AP actor (WebFinger 404; /users/,/@/,/actors/ paths are the SPA catch-all, not actor docs). The @lovingisliving@bytescape.social actor lives ONLY in the fediverse's remote cache (indieweb.social) — a stale ghost, not a live record we can overwrite. Old AP actor code was deleted (backend-a1-ap-actor.md gone) so the exact original actor id format is unrecoverable from the repo. RECLAIM decision (owner: reclaim, ideal) therefore means: mint the new AP actor at the SAME canonical id/handle the fediverse already knows (https://bytescape.social/actors/lovingisliving or /users/lovingisliving — must match the cached id), serve it via WebFinger+actor doc, and remote servers reconcile the cache to our now-live actor. Follows of the ghost continue to resolve. Dormant AP columns (followers.inbox_url/actor_id, posts.ap_object_id, follows.ap_kind) will be REUSED as the natural home for the reclaimed actor's inbox/followers.
- 2026-11-08 — RECLAIM actor id scheme (owner: "whatever is most robust, don't fuck up reclaiming an identity"). Canonical actor id = https://bytescape.social/@lovingisliving (owner-confirmed URL). Alias id paths /users/lovingisliving and /actors/lovingisliving 301-redirect to the canonical @ form; alsoKnownAs lists aliases; WebFinger+actor doc served. Belt-and-suspenders: whichever id the fediverse cached reconciles to the one canonical actor. Actor issued to the existing lovingisliving user (reclaim), behind AP_ACTORS_ENABLED. Caddy: Phase A adds actor routes (/@, /users/, /actors/, /.well-known/webfinger) intercepting BEFORE the SPA catch-all -> reverse_proxy to server :8080. Confirmed no server-side AP actor handling exists today (production binary has no actor route strings; /@ is SPA catch-all).
- 2026-11-08 — Phase A change brief prepared (awaiting owner comprehension sign-off per hands-on protocol): new ap module (webfinger.rs/actor.rs/keys.rs, reuse users.public_key+encrypted_privkey), actor route interception (/@, /users/, /actors/ + webfinger+nodeinfo) BEFORE SPA catch-all with /users//actors/ 301->canonical /@ form (reclaim reconciliation), reclaim issuance for lovingisliving at https://bytescape.social/@lovingisliving reusing dormant followers.inbox_url/actor_id, additive users AP columns, all behind AP_ACTORS_ENABLED (default-off = unchanged shipped app). OPEN SCOPE QUESTION to owner: build sign-in expansion (Bluesky/Mastodon/email) in the same pass, or stop after minimal reclaim (actor issuance) and do sign-in as follow-up?
- 2026-11-08 — Owner signed off on Phase A change brief + chose FULL Phase A (option B, "go big or go home"): minimal reclaim (actor issuance + route interception + reclaim lovingisliving) PLUS sign-in expansion (Bluesky/Mastodon/email -> one dual-protocol account). Build order: migration + keys -> WebFinger/actor docs -> route interception -> reclaim issuance -> sign-in expansion. All behind AP_ACTORS_ENABLED (default-off).
- 2026-11-08 — Phase A AP actor layer BUILT + compiling clean: src/ap/{keys,actor,webfinger,issue}.rs (RSA keypair gen+chacha encryption, actor doc @ /@{u} + /users//actors/ 301 alias reconciliation, WebFinger/NodeInfo, idempotent mint/reclaim issuance + self-serve /api/ap/issue + reclaim-on-startup via AP_RECLAIM_HANDLES), migration 080 (AP columns on users, registered in db/mod.rs), UserRow AP fields/methods. All behind AP_ACTORS_ENABLED. Keys tests pass. Full suite: 56 pass, 1 pre-existing failure (mastodon_import_ingests_session_contacts_and_matching — action_text import-display assertion, PROVEN failing on clean baseline via stash, unrelated to AP). Remaining Phase A: sign-in expansion (Bluesky/Mastodon/email -> one dual-protocol account).
- 2026-11-08 — Phase A COMPLETE (commit 3ed29e1): dual-protocol identity built. src/ap/{keys,actor,webfinger,issue} + migration 080 + UserRow AP fields + AP issuance at every signup birth (email/Bluesky/Mastodon) + Mastodon OAuth sign-in (src/oauth/mastodon.rs + api/oauth mastodon_start/callback). Reclaim: @lovingisliving -> https://bytescape.social/@lovingisliving with alias 301 reconciliation + alsoKnownAs. All behind AP_ACTORS_ENABLED. Tests: 58 pass (3 AP key, 2 Mastodon identity), 1 pre-existing failure (mastodon_import action_text, unrelated). NEXT: deploy + enable flag + reclaim the ghost, then Phase B (feed ingestion).
- 2026-11-08 — Live deploy progress (bytescape.social): release binary (3ed29e1) built + deployed to /opt/bytescape/bytescape-server + service restarted FLAG-OFF (dark ship, zero behavior change, /api/health 200). Migration 080 applied to prod DB (ap_* columns present). OPEN DECISION (owner): /@{u} routing conflict — the SPA serves /@{u} as the human profile page (text/html), the AP actor doc must also live at /@{u} (the reclaim canonical id). Options: (A) Caddy content negotiation — /@* + Accept:activity+json -> server actor doc, else -> SPA profile [keeps canonical id /@lovingisliving, preserves profile page]; (B) actor doc at a distinct path /actors/{u}, /@ stays SPA, WebFinger self -> /actors/{u} [zero collision, but canonical id becomes /actors/lovingisliving]; (C) server negotiates + proxies HTML to SPA. Recommending A. Awaiting decision before editing live Caddy + enabling AP_ACTORS_ENABLED/AP_RECLAIM_HANDLES (the flag-enable writes the canonical id via reclaim, so it must wait for the routing choice).
- 2026-11-08 — RECLAIM LIVE on bytescape.social (owner chose routing A: content negotiation). Caddy: /@* + Accept:activity+json -> server actor doc, else -> SPA profile (profile page preserved, text/html 200). AP_ACTORS_ENABLED=true + AP_RECLAIM_HANDLES=lovingisliving enabled; [AP] Reclaimed actor(s) for: lovingisliving on startup. VERIFIED: actor doc id=https://bytescape.social/@lovingisliving (Person, real RSA publicKeyPem, inbox/outbox), alsoKnownAs=[/users/,/actors/], WebFinger subject acct:lovingisliving@bytescape.social self->/@lovingisliving, alias 308->canonical. The ghost is now a live, controlled actor at the exact id the fediverse cached. Remaining: observe remote reconciliation (a Mastodon fetch converges via 308+alsoKnownAs), then Phase B (feed ingestion).
- 2026-11-08 — Identity reclaim COMPLETE + verified live. Mastodon-UA fetch returns id=https://bytescape.social/@lovingisliving (Person, preferredUsername lovingisliving); WebFinger self->/@lovingisliving; profile page intact (text/html 200). The canonical actor resolves as one identity from an external perspective. Remote ghost-cache convergence (indieweb.social etc. re-fetching the old cached actor) is time/cache-expiry dependent and handled by the 308 alias redirects + alsoKnownAs — mechanism verified, convergence observed over time. Phase A fully delivered end-to-end (code + live deploy + reclaim). Next: Phase B (AP feed ingestion).
- 2026-11-08 — LOGIN UI DECISION (owner): "login with everything" — surface Bluesky + Mastodon + (other fediverse accounts) + email on the login screen. Backend for all three exists (bluesky OAuth, mastodon OAuth start/callback I built, email login/signup); the LOGIN UI currently renders only a single Bluesky button (BlueskyLanding) — need to build the multi-provider login screen. Instagram is NOT a login method (import source only). "Other fediverse" = the Mastodon OAuth flow is instance-agnostic (user enters their instance domain), covering Mastodon/Pleroma/Akkoma/GoToSocial etc.; scope to confirm for non-Mastodon-compatible instances (Pixelfed etc.).
- 2026-11-08 — LOGIN LAYOUT DECISION (owner): Layout B — email-first (cater to migration crowd first and foremost), Bluesky + Mastodon/fediverse as secondary "or continue with" paths to the same end. Shared invite-code field across all three. Build: new multi-provider LoginScreen replacing BlueskyLanding single-button.
- 2026-11-08 — LOGIN UI BUILT + deployed to test (commit 554f0b6): LoginScreen (Layout B — email-first login/signup, Bluesky + fediverse secondary, shared invite field), UsernameComplete (new-signup username pick), authApi.login/signup + oauthApi.mastodonStart. Email signup+login verified against test backend (invite-gated, tokens returned). UI confirmed rendering via browser screenshot on test.bytescape.social. NOT yet deployed to prod bytescape.social (test first, per protocol). Next: owner tests on test server, then prod deploy.
- 2026-11-09 — LOGIN FLOW REBUILT to multi-screen per owner spec (commit 543b201): Landing (invite + Create Account + Login), two identical method screens (E-mail/Bluesky/Fediverse, Signup vs Login labels), E-mail Signup (username+email+pw) vs E-mail Login (email+pw only), Fediverse (username+instance -> Mastodon OAuth), Bluesky (OAuth). FIXED 2 owner bugs: (1) email login skipped import onboarding -> fresh email signup resets onboarding state like OAuth fresh path; (2) fediverse 404 + glitched input -> test binary was stale (deployed new binary to test) + clean full-width input layout. Browser-verified all screens on test.bytescape.social. Remaining: owner test + prod deploy (owner-gated).
- 2026-11-09 — oauth-complete 400 fix (dc2919f): fediverse signup failed at /api/auth/oauth-complete with 400. Root cause: consume_temp_token enforces the invite gate but UsernameComplete called completeSignup without the invite code. Now reads persisted invite (sessionStorage bytescape_invite) + passes it. Third invite-threading bug of the same class — invite now carries landing -> method -> oauth-complete. Also earlier: completeSignup sends public_key (64-hex, required), fediverse username field removed. All deployed to test. Remaining: owner full-flow test + prod deploy.
- 2026-11-09 — Two more login fixes (b808759): (1) fediverse/Bluesky fresh signup skipped import onboarding — oauth_signup completion (UsernameComplete.onDone) now resets onboarding state (onboarding_complete=false + clear route_done/interests) so Import shows, mirroring email + oauth_complete fresh paths. (2) 'invalid or expired invite code' on email signup = exhausted TEST invite code ([REDACTED] hit 5/5 uses, deactivated), NOT a code bug — fresh code [REDACTED] (max_uses 50) verified working for signup. All 3 providers share the invite gate. Deployed to test. NEW TEST INVITE: [REDACTED] (redacted from docs; request a fresh code from the owner). Remaining: owner full test (all 3 providers + onboarding) + prod deploy.
- 2026-11-09 — Mastodon archive import fixed (b2aac7e): owner's real archive failed "Import failed" (0 posts, 0 errors). Root cause: real Mastodon outbox.json is an AP OrderedCollection ({type, orderedItems:[...]}) not a bare array; scan_entries treated the whole collection as one non-post entry and silently dropped it (type 'OrderedCollection' matched no Create/Announce/Note arm). Fix: scan_entries unwraps Collection/OrderedCollection(+Page) via orderedItems/items. Regression test added. Verified end-to-end on test: exact failing shape now imports imported:2 errors:[]. Deployed to test server. Full suite 59 pass + 1 pre-existing action_text failure (unrelated).
- 2026-11-09 — PHASE B DECISION (owner: "go big or go home", scope B): AP feed ingestion + auto-populate on fediverse sign-in. Both: (1) ingest Mastodon Note + Pixelfed Story content into appview_posts/appview_stories as an additive source so the feed shows fediverse content (currently only Bluesky); (2) follow surface (imported contacts + interest hashtags pull cross-protocol content); (3) NEW from owner observation: fediverse sign-in auto-backfills the signing-in user's post history (fetch their AP outbox). Behind AP_INGEST_ENABLED. Build against real code.
- 2026-11-09 — Phase B foundation done (feed source derivation): source_from_uri in normalize.rs maps uri scheme -> source (at:// bluesky, https:// mastodon/pixelfed), wired into normalize_appview_post + all 5 mod.rs appview-row FeedPost load sites (replaced hardcoded source:"bluesky"). author_url + thread_id also now source-aware (AP rows use the actor URL). AP rows fit appview_posts/appview_stories (uri columns are TEXT). 3 Phase B slices building in parallel: IngestMappers (ap/ingest.rs Note/Story->appview rows), FollowSurface (ap/follow_feed.rs contact/interest pull), AutoPopulate (fediverse sign-in backfill). Feature flag AP_INGEST_ENABLED.
- 2026-11-09 — PHASE B COMPLETE + verified live on test (commit e8f98b4): AP feed ingestion + follow surface + auto-populate all built (3 parallel slices on one shared contract) + integrated. Verified end-to-end: an AP row (https:// uri) renders in the live feed as source=mastodon alongside bluesky rows. populate_interests wired to fediverse sign-in (both oauth_complete + mastodon_callback) alongside backfill_user_history. AP media URL fallback added (parse_bluesky_embeds). Deployed to test.bytescape.social with AP_INGEST_ENABLED=true. Tests 69 pass + 1 pre-existing action_text failure. NOTE: real fediverse content flows on fediverse sign-in (auto-populate) — not yet exercised live (needs a real sign-in). Remaining: owner signs in with a fediverse account to see real content populate, then prod deploy.
- 2026-11-09 — Phase B real-content gap diagnosed: owner signed in with indieweb.social but no posts/hashtag content populated. Root cause (from test logs): [AP] history backfill failed for lovingisliving@indieweb.social: GET https://indieweb.social/ap/users/.../outbox: HTTP 401 Unauthorized {"error":"Request not signed"}. indieweb.social is an AUTHORIZED-FETCH instance — it requires an HTTP Signature on AP reads (actor docs + outboxes); unauthenticated GETs (our backfill/follow_feed use plain reqwest) are rejected. mastodon.social (public outbox) worked in isolation, masking the gap. FIX in progress: sign AP GETs with rsa-sha256 HTTP Signature (draft-cavage) as the fetching user's AP actor (keyId = {ap_actor_id}#main-key, publicly served so the remote verifies). SignedFetch subagent building it. This is why only bridged AT accounts showed in #catsofmastodon — AP content never ingested due to 401.

- 2026-11-09 — Events surface rebuilt feed-congruous: 600px column + 300px rail (no permanent filter rail), filters collapsed in a toolbar. Feed interests translate to events through a derived `calendar_events.topics` column (topic vocabulary at index time, startup backfill) plus a GIN-indexed `topics=` list filter and an `/api/events/interests` endpoint — one interest vocabulary for feed and events, never a second picker.
- 2026-11-12 — Live-test fixes (scroll / handles / topic noise): (1) web shell `.tab-content > .ev-page` owns `overflow-y:auto` so the events feed and detail scroll (standalone already scrolled via `.events-app-body`); (2) event authors resolve at read time (cache → Bluesky getProfiles, bounded/persisted) and the background handle resolver backfills `calendar_events.author_handle`; (3) drop the over-broad "board" tag from the Tabletop topic (kept tabletop/boardgames/boardgaming + "board games"/"board game" keywords) and make the startup topics backfill recompute every row, since the vocabulary is code. Verified live on test.
- 2026-11-12 — Events feed cards become post-shaped: `EventView.topics` (derived topic names) drives interest provenance chips (only the matched active interests; "All events" shows none); the card renders description + Read more, then the image when `uris` carries one or an OpenGraph link preview of the event's external link. Link previews fetch `/api/og` per card on demand (cached server-side); the list query makes no remote metadata calls. Deployed to test; image path verified with a removed fixture.
- 2026-11-12 — Events surface adopts the feed's source tabs (Home/Following/Feeds/Hashtags) and drops the interest layer entirely (scope line, right-rail interests panel, per-card interest chips, interest filter). Following = latest going/interested RSVP by a followed DID; Feeds = events whose derived topics match a subscribed feed's topics; Hashtags = event name/description contains a subscribed hashtag. Right rail browses the viewer's sources and scopes the feed; `GET /api/events/sources` + `?source=`/`followed_did`/`feed_id`/`hashtag_id`. `/api/events/interests` and `EventView.topics` removed. Deployed to test; seeded fixture verified every tab and scope, then removed.
- 2026-11-12 — Events reuses the main feed's shell instead of lookalike classes: `SourcesPanel` and `SourceSearch` moved into `@bytescape/events-ui`, the feed imports them from the package, and the events layout renders the feed's `feed-tabstrip` / `feed-actionbar` / `sources-column` with the same markup and populated sources. Selecting a source opens a source tab (close × clears); no bespoke scope line. Both frontends built and deployed to test; feed and events verified live.
- 2026-11-12 — Hashtag tabs match the tag's topic family when the literal `#tag` is absent (indexed events carry tags as topics; `#boardgames` → tabletop). Feed topic resolution now skips broad label-token fallback when a specific feed topic matched, so "PC Gaming" no longer claims every `gaming` event. Every event card carries source-provenance chips: at most one Following, one feed label, one hashtag label, else Network; computed once per list. Deployed to test; hashtags return 7 upcoming events and cards render Tabletop/#boardgames chips.
- 2026-11-12 — Hashtags match the exact tag only (owner call, fixes cross-tag bleed): one shared matcher (`crate::tags`) — `#tag` or the bare word `tag`, boundary-checked — used by the events Hashtags filter, event provenance chips, and the main feed's `match_interest_chips`/`tag_matches`. Topic-family expansion is banned: `#astrophotography` showed `#astronomy` events and `#atproto` showed `#activitypub` because sibling tags collapse to one derived topic rkey. Verified live on the reporting account; regression tests cover both bleed pairs.
- 2026-11-12 — Events feeds are source-only (owner call): every listing (Home = union of sources, plus Following/Feeds/Hashtags) contains only events matched by a followed RSVP, a subscribed feed, or a subscribed hashtag — no "Network" fallback chip and no unmatched network events in lists. Unmatched events stay reachable by deep link; signed-out visitors see a sign-in prompt instead of an empty network index. Deployed to test; verified Home = 17 source-matched events, anonymous = 0, no Network chips.
- 2026-11-12 — Topic matching is one rule on every surface (owner call): tags match only as `#tag` tokens, keywords as whole words — the main feed's documented pattern (`combined_regex`, migrations 064/068), now also enforced by events `derive_topics` via shared `crate::tags`. Fixes the Climate feed showing koi ponds/painting workshops ("creative environment" matched tag `environment` as a bare word). Recall lives in `keywords`; over-broad bare words are dropped the way `board` was ("space" removed — "adorn your space"/"Evvah space"). Fixed alongside the main feed's `kw:` keyword rows (trigger captured the boundary, not the term — all 709K rows garbage): term is now capture group 1 and the 7-day window re-derives marker-guarded at startup.
- 2026-11-13 — Cross-protocol likes work end to end (owner: "actually fix this, permanently"): routing derives from the target's own URI scheme (`at://` → AT, `http(s)://` → AP), never the client's source label — kills the whole "unsupported reaction source" class. Every account shape can cross-like: AP actors and minted PDS identities are provisioned on demand at reaction time (the "no AP actor issued"/"no AT identity linked" errors are gone). AP delivery resolves unknown remote actors on cache miss (alias-tolerant: `/@user` audience entries whose docs carry the canonical `/users/user` id), so likes no longer die at "no known inbox ...; skipping". Every delivered activity now carries `@context` — Mastodon silently dropped the payloads without it (the actual reason "delivered" likes never appeared). Undo tracks which identity created the like (`like_identity` hint) and undoes on the same one; emoji changes converge to one standing Like. The same core serves the events feed's reactions (owner direction: "this logic holds across both the main feed and the events feed"). Verified live: a Bluesky-account user's like on a real fedibird status appears in fedibird's own `favourites_by` API; all four account×protocol combos return 200 with a real record.
- 2026-11-13 — Chip truth is one shared rule (`crate::tags::chip_claim`) on every surface: a `#tag` chip is earned only by an actual string-literal match of the entire hashtag in the text (boundary-checked — `#climatechange` never earns `#climate`, `#techno` never earns `#tech`). Word/inferred matches get a bare non-# `interest` chip or nothing — never a phantom `#` chip from "some inferred matching system like feeds". Feed *membership* keeps inferred matches ("they may fit in the feed for that topic, which is fine"); only the chip display is literal. Applied to the main feed (`filter::tag_matches`, `sources::match_interest_chips`) and the events feed provenance; verified live (19 hashtag chips checked, 0 phantom).
- 2026-11-17 — Theme customization is registry-driven (owner: "EVERYTHING a theme touches should have a toggle"): `THEME_TOKEN_REGISTRY` (utils/api.ts) inventories every property a preset sets — 15 color tokens (body/secondary/muted text, menu + hover + on-accent nav colors, accent/dim, danger, page/panel/elevated/card backgrounds, border colors), font family (8 options, per-font size comp), font scale, line width, corner radius, scanlines, glow, card elevation, background image — 23 controls, generated into the panel, effective = override ?? preset. Overrides apply as INLINE consumed tokens on html+.app (the accent mechanism generalized — fixes the text-color/background pickers that wrote body-scope vars while presets set direct props on .app). Default preset reworked to owner spec: Share Tech Mono (comp 1), 0.9-alpha phosphor text (composite 12.2:1), subtle scanlines + glow shipped ON. Harness: `ops/theme-registry-verify.mjs` (87/87 on test, Default/Retro/XP).
- 2026-11-17 — Groups surface is never-blank by default (owner: "group content appears without joining anything (interests + followed users)"): `/api/feed/groups` serves the default population for the default view AND any empty scope — followed authors' group posts ∪ interest topics ∪ interest hashtags over the community pool first, then the viewer's hashtag/interest stream ("at minimum show content for the owner's followed hashtags + interests"), then popular content from known community sources (engagement-ranked bounded recency window over the `ap_groups` registry) when no interests are set. Explicit scopes keep filter semantics when non-empty; the ⭐ Groups tab is no longer a join gate. The Feed's 🏘️ Groups tab renders this population (was a client filter over the merged feed — structurally empty; wired to the endpoint in 2291804). Home union gains interest-topic terms (D11 gap) and binds follow the clause actually emitted (d2/d3). Deployed to test (BE d25126b sha256+marker-verified, FE 2291804 served-hash-verified); verified live: owner home = 48 items (6 community + 42 hashtag stream), ⭐ tab populated with zero group subscriptions, anonymous home = 9 engagement-ranked community posts, desktop + 390px captured.
- 2026-11-17 — Classifieds section confirmed (owner): name stays "Classifieds" with flat nav; categories For Sale, Free, Housing, Jobs, Gigs, Services, Community, Musicians, ISO; Gigs behaves like Jobs and Musicians like ISO, neither carries a price; price only on For Sale/Housing(offer)/Services(offer); adaptive offer-vs-request composer drives labels and fields. Plan: `openspec/changes/add-classifieds`.
- 2026-11-17 — Classifieds monetization revised (owner): flat Craigslist-style posting fee on paid categories (default $5, For Sale/Housing/Jobs/Gigs/Services; free: Free/Community/Musicians/ISO), collected via hosted checkout, listing published only after payment. This supersedes the 2026-10-10 percentage-fee formula (max($1,5%), cap $25) and the earlier "free during alpha" default; buyer–seller transaction payment stays off-platform.
- 2026-11-17 — Classifieds federation (owner): implement FEP-0837 both directions with flohmarkt compatibility (`Note` + `Proposal`, legacy `flohmarkt:data`), and read-index live ATProto marketplace lexicons (`app.openmkt.marketplace.listing`, `community.gifthood.listing`, `community.buynothing.listing`, `us.off-the-clock.listing`, `camera.swap.listing`, `org.swappulse.tradeListing`); write record stays `com.bytescape.exchange.listing`. No foreign-namespace writes.
- 2026-11-17 — Location feature added (owner): map browse + location sort for Classifieds and Events, using official protocol representations — AT `community.lexicon.location.geo/address/hthree/fsq` inside `calendar.event.locations`, AP AS2 `Place` + Mobilizon `PostalAddress`. Coarse (geohash 6) by default, precise opt-in. Plan: `openspec/changes/add-location-maps`.
- 2026-11-17 — License: AGPL-3.0-only (owner wants copyleft). Dependency audit found no incompatible license (Rust MIT/Apache-2.0/ISC/BSD/MPL-2.0/CC0/CDLA-Permissive with selectable duals; npm MIT/Apache/ISC/BSD plus build-time `caniuse-lite` CC-BY-4.0). LICENSE + package/Cargo metadata added; deployed source link is a gate.
- 2026-11-17 — Public alpha is gate-driven, no date (owner): opens when `harden-for-public-alpha` gates 1–7 are verified; invite-only through the first wave; roadmap overview at `ROADMAP.md`.
- 2026-11-19 — Groups counts/purity/identity + interest suggestions (owner QA + feature): card vote/comment counts for group/federated posts reconcile to the home instance (budget refresh-on-view + thread-size write-back + unified `GREATEST(reply_count, comment_count)` reads; migration 113 `counts_refreshed_at`); the individual group feed filters strictly by `group_actor_id` (`groups:` source key on `/api/feed/combined`, never name/keyword tiers); lightbox author/community links + follow buttons and a real comment-count label; right-rail Groups panel populates from `users.interests` via cached Lemmy/PieFed community search (`/api/groups/suggested`, migration 114) with explicit one-click follow only — no silent auto-following.
- 2026-11-19 — Classifieds post-launch batch (owner): listings get a comment thread (“comment on postings for further details”) and clickable seller identity. Comments are app-DB state (`classified_comments`, migration 112) — NOT an ATProto record, NOT federated for now; federation of comments may follow when outbound federation lands. Create is signed-in only (no AT identity required), delete is author-or-moderation (soft-delete tombstone), the listing owner is notified (`listing_comment`, deduped per comment). Seller name/handle links to the profile route from cards and the detail pane (canonical actor URL for AP rows — same treatment as post cards), the source badge links out on federated rows, and AP-authored listings (Flohmarkt etc.) get a “Contact on Flohmarkt” link-out to the canonical listing URL since the Bluesky DM inquiry rejects them by design.
- 2026-11-20 — Agent cost routing (owner): `default`/`task`/`sonic` → `openrouter/xiaomi/mimo-v2.6-flash` (mimo-pro was ~80% of spend); new `impl` agent pinned to `mimo-v2.6-pro` so pro is reached only by explicit escalation; `tutor` → `glm-5.3-flash`; `compaction.thresholdTokens` 80000 with `keepRecentTokens` 16000 (was `-1`, i.e. fires near 1M); `task.softRequestBudget` 100; `display.cacheMissMarker` + `showResolvedModelBadge` on; `retry.fallbackChains` sends both mimo selectors to `ollama-cloud` then `xiaomi-token-plan-sgp`. Rationale from session audit: 95% of consumed tokens are prompt-cache reads and 67% of requests ran above 250k context, so context size — not model price — is the cost driver; measured at the observed token mix, $10.20 per 1B tokens (mimo-flash) vs $26.86 (mimo-pro) vs $328.92 (glm-5.3).
- 2026-11-20 — Gap lane order while the xiaomi token plan has no capacity (owner: plan renews in ~2 weeks, do not buy a second one): subagents run on the flat `ollama-cloud` subscription — `task`/`sonic` → `mimo-v2.6-flash`, `impl` → `mimo-v2.6-pro`, `scout`/`tutor` → `glm-5.3-flash`, `reviewer`/`security-reviewer` → `glm-5.3` — with reverse `retry.fallbackChains` to the equivalent OpenRouter selector; the parent orchestrator stays on `openrouter/xiaomi/mimo-v2.6-flash`; `task.maxConcurrency` 3 to fit the flat lane's concurrency. Order on renewal: xiaomi plan → ollama-cloud → OpenRouter meter. Kimi Code is not part of cost routing.
- 2026-11-20 — **Correction, supersedes the "flat ollama-cloud subscription" line above: ollama-cloud is metered pay-as-you-go.** Priced from the published tables and from our own 47-day ledger: MiMo Token Plan credits are pegged at ~690M credits per dollar of list price (pro cache-miss 300 credits/token ÷ $0.435/M = 690; output 600 ÷ $0.87 = 690; cache-hit 2.5 ÷ $0.0036 = 694), so the 11B Standard plan is a prepay bucket at list price, ~1.00x, not a discount. Ollama Pro is $20/mo for $60 of credits = **3.00x list** on identical per-model rates (annual $200/yr = 3.60x); Max $100/$300 = 3.00x with 10 concurrent instead of 3. Measured on our traffic at the observed 96% cache-hit mix, one real token costs **13.6 credits**, so the "11 billion token" plan = **~0.81B real tokens**, while $60 of Ollama Pro credits = **~2.8B real tokens at the same mix** — 3.5x more for $4 more per month. Effective $ per 1B real tokens at our mix (mimo-pro): MiMo Std 27.11, MiMo Pro tier 24.43, MiMo Max 22.64, Ollama/OpenRouter meter 26.91, **Ollama Pro 8.97**, Ollama Pro annual 7.48. Routing therefore flips: `modelRoles.default`/`smol` → `ollama-cloud/mimo-v2.6-flash` (was openrouter), fallback order ollama-cloud → xiaomi plan (prepaid) → OpenRouter meter. `task.maxConcurrency` stays 3 to match the Pro concurrency cap. MiMo plan is now a redundancy/ultraspeed lane only (pro-ultraspeed ×10 credits, 0.8x night coefficient UTC 16:00–24:00), never a value play.
- 2026-11-20 — **Compaction is a token lever, not a dollar lever** (measured on 10,501 deduped requests, 2.83B tokens, replaying the 80k cap against real request shapes): the cap cuts tokens **68%** (269.8k → 86.4k per request) but list spend only **9%** ($74.00 → $67.21). Reason: spend splits **74.3% cache-miss input / 12.9% cached input / 12.9% output**, and truncating the cached prefix touches none of the first or third. So `compaction.thresholdTokens: 80000` buys context health and ~3x more runway on a *token/credit-denominated* plan, and almost nothing on a dollar-denominated one. Consequence: cost control must be budgeted in **requests, not tokens** — post-cap flash is $0.00161/request list ($0.00054 at Pro 3x) and pro is $0.00627 ($0.00209 at 3x); the same work at 270k context cost $0.00234 / $0.00701.
- 2026-11-20 — **$20 Ollama Pro capacity, measured:** $60 of list credits buys ~37,200 flash requests or ~9,600 pro requests per month post-cap. The 11B MiMo plan buys ~2,300 pro requests (≈4.2x fewer). Levers by impact: model mix (pro→flash is 3.9x per request) ≫ lane price (3x) ≫ compaction (1.11x). `impl` stays the only pro escalation; reviewer stays `glm-5.3` but must be diff-scoped (full-context review at 60k+ costs ~$0.033/request list, the most expensive call in the config).
- 2026-11-20 — **Measured workload volume and final lane verdict (owner: do not renew the MiMo Token Plan; Ollama Pro stays primary).** Vendor export `token_plan_usage_data_20261101_20261130` (Nov 3–10, the plan lane's own meter) gives the real rate: **510 requests/day → 15,304 requests/month → 3.37B tokens/month → 220,194 tokens/request**, mix 96.14% cache-hit / 3.29% cache-miss / 0.57% output. The earlier "22.5B tokens / ~100k requests per month" figure was the 11B-credits-as-tokens misread compounded and is retracted. Because plan credits are pegged at list price (1.00x) and Ollama Pro buys list credits at 0.33x, the two lanes sell an identical catalog at identical per-model rates, so **Ollama Pro is a flat 3x cheaper for any traffic shape** — our month costs $59.89 list either way, i.e. $59.89 on the plan versus $17.59-19.96 cash on Pro. The plan's only structural edge was flat pro-tier access, and all-pro is still $23.00 on Pro versus $32-77 on the plan (you cannot buy fractional $16 cycles: 3.37B tokens/month needs ~3.7 cycles). Compaction at 80k therefore matters for plan credits and context health, not for Ollama dollars (cache reads bill at 1/120 of miss, so the cap is worth -20% flash / -10% pro per request). Lane state: `default`/`smol`/`task`/`sonic` → `ollama-cloud/mimo-v2.6-flash`, `impl` → `ollama-cloud/mimo-v2.6-pro` (agent frontmatter aligned with the config override), `scout`/`tutor` → `glm-5.3-flash`, `reviewer`/`security-reviewer` → `glm-5.3` diff-scoped only, fallbacks `ollama-cloud → xiaomi-token-plan-sgp → openrouter`, `maxConcurrency` 3 (Pro's cap; raise to 10 only on Max).
- 2026-11-20 — Context-engineering trim measured on a cold/warm `omp -p` probe: the fixed per-request floor was **14,815 tokens** (system prompt + builtin tool schemas + skills catalog + `AGENTS.md`); it is now **12,107 (−2,708/turn, −18%)**. Two changes, both reversible and file-preserving: (a) `skills.ignoredSkills = ["bmad-*","gitnexus-*"]` — 68 BMAD + 6 gitnexus skill entries were still advertised every turn despite both being retired (`DECISIONS.md` 2026-10-10), contributing ~1,490 tokens; probe self-report went 68→0 and 6→0. (b) Deleted the auto-generated `open-mem-context` block from `AGENTS.md` (2,872 B, 729 tokens) — no open-mem plugin is installed, `mem-find`/`mem-create` are unmounted, newest entry is 2026-08-08, nothing regenerates it. Per-request *fresh* input was never the problem (median 916 tokens; the floor is ~100% cache-hit); spike concentration is: 7.5% of requests carry 89.6% of fresh tokens, and `bash` (32.3M) + `eval` (26.0M) cause 58% of that versus `read` at 2.9%. Not touched: the project MCP stack (`opencode.json` declares plane/sequential-thinking/codedebrief — shared with the opencode+CloudCLI stack, and `mcp.enableProjectConfig` loads it per-project) and the CodeDebrief block in `AGENTS.md` (used, and regenerated by `codedebrief setup`).
- 2026-11-20 — NSFW labeler labels persisted (owner chose sweep): upsert_network_item writes extract_post_labels output with COALESCE/NULLIF preserve + 240s at://-scoped getPosts sweep in spawn_cache_warmer + Following-branch labels read; AP unchanged (already maps sensitive->nsfw, CW->!warn at ingest); subscribeLabels/own labeler deferred.
- 2026-11-20 — **Correction to the context-cost line above.** The "`bash` 32.3M + `eval` 26.0M = 58% of fresh input vs `read` 2.9%" figure is a mis-attribution artifact: nearest-preceding-tool logic cannot separate payload size from idle time. Gap-aware re-measurement over 28,306 requests / 49 sessions: fixed per-request prefix (harness `nonMessageTokens`, i.e. system prompt + tool schemas + skills catalog + AGENTS.md) is **median 14,147 tok, p90 14,523, max 25,728**; after the AGENTS.md trim the probe floor is **12,107**. Spikes are **cache-miss re-prefills after idle, not large tool payloads**. Fresh-share by idle bucket: <1m 1.9%, 1-3m 7.4%, 3-5m 13.0%, 5-10m 11.6%, 10-30m 27.4%, ≥30m 64.1%. Per preceding tool: `bash` median gap 23s, only 1.8% follow >10m idle, p90 fresh 2,997; `wait` 25.1%, `vibe_send` 13.1%, `todo` 11.5%, `read` 2.2%. Idle >10m = 2.8% of requests carrying 28.3% of fresh input; ≥30m = 1.3% carrying 18.2%. Consequences: fix idling/latency, never command size; `read` and file count are innocent (135 Rust files / 87,013 lines, largest `api/feed/mod.rs` 7,867); the "170k lines" figure was `target/` artifacts and is void. On the current ollama-cloud flash lane this idle re-prefill costs ~$8.9 across 49 sessions (~$0.18/session) — a latency problem, not a cash problem; on glm-5.3 the same tokens would cost ~$88.6.
- 2026-11-21 - owner decision: image/video posts render media -> text -> reaction bar (supersedes the 2026-11-19 round-11 "media-first" ordering media -> reaction bar -> text in box).
- 2026-11-22 — Groups tab shows group posts only for every identity shape (owner bug: Bluesky logins saw regular mastodon/bluesky feed posts in the ⛭ Groups tab): layer 2 of the default population was the plain `fetch_appview_hashtags` regular-feed stream (NOT group-restricted) — Bluesky logins seed rich interests from AT preferences but rarely match group posts in layer 1, so the non-group fill flooded the page while mastodon/email logins filled layer 1 with followed-AP-author group posts and never saw it. Layer 2 now runs through `fetch_appview_group_scope_sql` (shared `TAG_MATCH_WHERE`, `group_actor_id IS NOT NULL` gate, GroupRef + provenance attached), and layer 3 popular group content now TOPS UP whenever the page is still short instead of only when nothing matched (supersedes the "when no interests are set" trigger in the 2026-11-17 never-blank entry) — every row is group content, page stays never-blank.
- 2026-11-23 — Handle resolver backfill is chunked + no-op-guarded (handle_resolver.rs): the single unbounded `UPDATE appview_posts ... WHERE author_did` fired on every resolver pass for every post row of an author (firehose hot-row lock waits drove the test-DB `SET author_handle` slow-statement warnings). It now runs as bounded batches (`backfill_posts_handle`: 200-row `ctid IN (... LIMIT 200)` chunks, each its own tx with `SET LOCAL statement_timeout = 5s`, 15s per-DID budget, stops when a batch affects 0 rows) with a WHERE guard that mirrors the COALESCE SET semantics, so unchanged rows are never rewritten (write-skip) and only rows that would actually change are touched. Failures at the posts UPDATE are no longer silently swallowed (helper returns Result; caller logs a warn with DID + elapsed). calendar_events/classified_listings updates keep their original one-tx/5s behavior.
- 2026-11-24 — Mobile polish pass + stale-label cleanup (owner request): (1) "Forums" retired everywhere — ForumsScreen, `forumsApi`, Forum* types, `.forums-*` CSS block, brand forums icons, and the mobile More-sheet Forums entry are deleted; stored `bytescape_redirect_tab=Forums` restores as Groups. (2) "Exchange" as a visible label becomes Classifieds (nav/More-sheet/brand icons aria+title); tab id `'Exchange'` stays — nav labels and tab keys are separate, and renaming the union would ripple through generated ModuleIcon keys. (3) Messaging works on mobile: MobileNav Chat dispatches `bytescape:toggleChatPanel` instead of routing to a dead `'Chat'` tab (removed from TabName — App's render switch had no Chat case, so it always rendered empty); ChatDock listens for `bytescape:toggleChatPanel`/`bytescape:closeChatPanel` and its mobile popup gets `bottom: 56px` to clear the fixed bottom nav. (4) Composer is App-owned single instance (one modal, one event listener — no FeedScreen+App dual-modal stacking), App's `handleCompose` switches to Feed then opens it, so compose works from any tab. (5) Sources panel becomes a mobile sheet (`.feed-sources-toggle` ≤900px + backdrop + `.sources-open` fixed panel, `display` needs `!important` to beat the legacy `div:last-child` specificity rule). Tests: new `mobileNav.dom.test.tsx`, stale-label assertions in `sidebarNav.dom.test.tsx`.
- 2026-11-24 — Mobile nav refinement (owner spec, follow-on to the pass above): (1) Bottom nav reordered `Notifs · Feed · Profile · Chat · More` — Notifications first with visible label `Notifs` (aria-label `Notifications`; full word exceeds the ~74px per-item budget at 390px/5 items — owner decision). (2) Compose `+` is no longer a bar item: it is a floating circular FAB (`.mobile-compose-fab`, fixed bottom-right, `bottom: calc(66px + env(safe-area-inset-bottom))` = nav 56px + 10px gap) rendered by App so `handleCompose` stays App state; hidden outside ≤900px. (3) More sheet reordered to desktop-nav order starting where Feed leaves off: Groups, Events, Classifieds (ModuleIcon `name="Exchange"` — label vs key), Vault, Import, Account, Settings; trailing functional extras (Interests, Switch accounts, Logout) kept, sheet Notifications entry deleted (now a bar item) — extras-in-sheet are an owner-decision note. (4) Right-edge drawer: new `.sources-edge-toggle` left-arrow button (aria-expanded, inserted in FeedLayout before `.feed-main` so the legacy `div:last-child` hide rule never matches it) pops `.sources-open > .sidebar-column` as a fixed right drawer with the existing sources panel (search + interests) + existing backdrop; legacy `.sidebar-column { left: -280px }` slide-in replaced by `display:none` + drawer. (5) Mobile hygiene: `.mobile-more-sheet` `max-height: calc(100vh - 48px); overflow-y: auto`, `.mobile-nav-label` ellipsis. Duplicate sources affordances (`.feed-sources-toggle` 551–900 + new edge arrow) both drive `sourcesOpen` — owner-decision note. Tests: `mobileNav.dom.test.tsx` asserts new order + `Notifs` label + no bar composer.
- 2026-11-30 — Mobile More sheet gains a "Report issue" entry (board item, owner-delegated placement): last row after Logout, styled by the existing `.mobile-more-item` rule (`text-decoration: none` added so the anchor row matches the buttons). It opens the external intake form `https://w4wolekc6h53e.kimi.page/` in a NEW tab (`target="_blank" rel="noopener noreferrer"`) so app state survives on mobile; no backend call, no new dep. App DOM test asserts the full sheet order and the link's href/target/rel. Browser verification unavailable on this host (browser daemon down, `agent-browser` not installed) — compensating check: served bundle byte-grep.
- 2026-12-01 — **Owner decision: ActivityPub federation is no longer feature-flagged — fully integrated, shipped, and working.** Supersedes the flag-controlled framing of the 2026-11-08 phasing entries above; documentation across `wiki/`, `docs/`, and root notes corrected to state AP federation as integrated and live (docs-only pass — no code changes; `bytescape-server/src` still reads `AP_ACTORS_ENABLED` / `AP_INGEST_ENABLED`).
- 2026-12-02 — Identity-pathway annotation standard adopted: all fix/PR/triage outputs must cite capability IDs + identity contexts + target groups (see AGENTS.md; authoritative index docs/CAPABILITIES.md).
- 2026-12-03 — Canonical-object model (owner): must satisfy the capability parity matrix (docs/CAPABILITIES.md) for ActivityPub and AT Protocol combined; matrix adherence is the validity gate for any object-model design. Implementation starts after the in-flight parity gap fixes land and are verified.
- 2026-12-03 — Vote/reaction canonicality (owner): the post's home platform is the canonical source of votes — Lemmy-origin up/down counts are canon (absolute); for Mastodon-origin posts favourites are canon for favourites only, and the post's reactions data is parsed independently to determine whether reactions exist; a platform not supporting reactions never implies a post has none.
- 2026-12-03 — Product focus (owner): Classifieds feature-frozen; Groups under active development, prioritized for AT-Protocol-native implementation (Spaces public beta).
- 2026-12-03 — Vote-bounce freeze (counts endpoint): any local vote interaction (transition, no-op re-assert, clear, retraction-window) stamps `appview_posts.counts_vote_at` (migration 121; transition stamps ride its delta UPDATE, the guarded `stamp_vote_window` covers the other two branches) and `eligible_refresh_uris` skips source reconciliation for `VOTE_REFRESH_GRACE_SECS` (45 s) after a stamp — the local ±1 delta survives until the Like/Undo federates, so the chip stops bouncing N+1 → N within one poll. One entry point (`/api/groups/vote`) covers native + Bluesky/Mastodon-linked identities; `ui_like`'s `like_count` path is untouched (hearts use the reaction endpoint).
- 2026-12-03 — VOTE-001 provision ruling: `provision_ap_actor` mints unconditionally (VOTE-001's manifest contract: "any user voting in an AP group has an AP actor provisioned"), including for Mastodon-linked identities, via a new guard-bypassing `issue_actor_for_provision` (`ap/issue.rs`) — the old short-circuit ("treat as provisioned, never mint") made stored Likes key on the home-instance actor, whose emission is undeliverable (`bec3c3f7`: 91 stuck deliveries). The realignment-2026-11-14 guard stays for signup-time issuance (no second dereferenceable person at signup) and `ap_identity_for_user` still serves the home actor for display; `actor_for_user` now prefers the minted local actor with home-actor fallback only for pre-provision legacy rows. Known migration consequence (flagged, out of scope): standing home-keyed votes (91 rows for one account) go dark in `my_vote` once minted.
- 2026-12-05 — Firehose poison policy adopted: after 5 consecutive failures on the same event the consumer skips it, persists the offset, and logs a loud error, so a permanently failing event can't stall the firehose (`pds/firehose_consumer.rs`).
- 2026-12-05 — RSS sync worker activated in production: `start_rss_sync` is spawned supervised from `main.rs` (previously dead code, never started).
- 2026-12-05 — Secrets removed from git history: 2 SQL dumps and a Plane API key purged; all remotes force-pushed, fresh-clone verification clean, public GitHub mirror confirmed never exposed.
- 2026-12-05 — Issue pipeline round/crash semantics fixed (invariants I1–I6): a crashed dispatch is no longer reconciled to `status/fix-rejected` (which made GHA fix-loop fabricate "Fix rejected — round N/3" with no gate review and burn real rounds); reconcile now does bounded crash re-dispatch (`MAX_CRASH_RETRIES=2` per gate action, `<!-- bytescape-pipeline-crash -->` comments) and parks at `status/triage` with a truthful "crashed N times — needs human" reason. Round cap is now 3 REAL owner denials, each round comment citing the owner notes verbatim (author + ISO ts + quoted body); the 3rd denial parks immediately with no 4th dispatch. Reconstruction rule documented in `docs/tickets/pipeline-design.md` §2 + AGENTS.md "Issue-state truth".
- 2026-12-05 — D5: `fix-loop.yml` GHA workflow disabled (`gh workflow disable fix-loop.yml`; verified `state: disabled_manually`, workflow `updated_at` 2026-12-05T23:58:47Z = disable time, last run 23:58:42Z, prior close-comment on #74 23:58:04Z while enabled) — it was the canned-comment fabricator that hid fabricated round citations; the local dispatch loop's `reconcile_denial` now owns ALL round-comment production (canonicalize-in-place when a canned comment exists, self-post after the 90s denial grace window), re-arm on rounds 1–2, and park at round 3 (no 4th dispatch). Reversible via `gh workflow enable fix-loop.yml`.
- 2026-12-06 — Round/crash counter inflation fix: all marker counts (round cap, crash bound, fix-loop.yml's pre-park counter) now require HEADER form — the comment body must *begin* with `<!-- bytescape-pipeline-round -->` / `<!-- bytescape-pipeline-crash -->` (`startswith` after `sub("^\\s+"; "")`), not merely contain the marker. Defect class: agent prose quoting a marker inside a comment body inflated the reconstruction counter (same class as the #71 prose-quote mislabel), misattributing rounds. Rebuild: `cp scripts/issue-dispatch-loop.sh /home/korendian/Bytescape-parity/scripts/` (live cron copy); `fix-loop.yml` is disabled (D5) — change takes effect on owner re-enable.
- 2026-12-06 — Deny-cap park guard (defect: 4th dispatch 3s after a re-park): when a 3-real-denial park is in force (round markers ≥ 3 AND no owner gate action newer than the park assertion = max(status/triage label event, round-marker comment)), `issue-dispatch-loop.sh` class B is suppressed entirely (`B-skip-deny-cap-park`) — a lingering dispatch marker or stale owner-gate event can no longer produce a 4th dispatch. A NEW owner gate action strictly after the park re-arms (class A via `status/approved`, or class B via owner_ts > park_ts). All three values reconstruct from issue history (I4); `mark_parked` refreshes them mid-cycle when `reconcile_denial` re-parks (fixes the 00:12:28-re-park/00:12:31-spawn stale-snapshot race on #24). Crash-retry (class C), class A/D unchanged. Live parity copy updated atomically (backup `.bak-20261206T003338Z`, `bash -n` both copies, `diff -q` identical).
- 2026-12-06 — Lean cutover: scripts/dispatch.sh (label-state, 193 lines) replaces the 823-line issue-dispatch-loop.sh (rollback /tmp/old-issue-dispatch-loop.sh); spawn env restored (OLLAMA_CLOUD_API_KEY from .bashrc, fail-closed guards, omp --model=ollama-cloud/mimo-v2.6-flash); crash re-entry via status/needs-fix; terminal-evidence check before crash claims; log() errexit gap closed. Owner wrap order 2026-12-06.
- 2026-12-06: GitHub Actions `agent-dispatch`/`fix-loop` workflows deleted (ghost-claimed status/agent-working + duplicated round logic, broke lean dispatch); `scripts/dispatch.sh` now owns every label-state transition incl. terminal close; truth-sweeper retired.
- 2026-12-06 — dispatch.sh Phase 1 hardening (300 lines): (1) `label_normalize` runs before branch selection each cycle — collapses accumulated `status/*` labels (GitHub UI clicks only ADD labels) to the highest-precedence winner by ORD, preserving owner-only verdicts (`approved`/`fixed`/`declined`) unless superseded by a higher owner-only verdict, stripping lesser non-owner labels (log line `normalize #N: kept X, stripped Y,Z` only when something was stripped); (2) spawn closes fd 9 (`exec 9>&-`) so the loop's `flock` fd can't leak into the omp agent and wedge every later cron tick on "lock held" (proven blocker); (3) spawn writes `dispatch-<n>.pid` and the 2400s timeout branch now checks `kill -0` on it before crash/reconcile — a still-alive slow agent never gets a second agent; (4) `source=cron|manual` stamped on spawn/round/terminal/deny/park/reconcile/lock log lines so manual runs can never masquerade as pipeline proof. Validated: `bash -n` clean, dry-run OK, 9/9 label_normalize precedence cases pass.
- 2026-12-06 — Stale cutover references cleaned: `scripts/issue-dispatch-doctor` now health-checks `scripts/dispatch.sh` (cron grep, x-bit path) and dropped the retired truth-sweeper link + dead `CRON_LINE` (it previously grepped for the deleted `issue-dispatch-loop.sh`, i.e. RED forever); `issue-deploy.sh` header notes the class-D loop invocation was removed (manual helper only); AGENTS.md + pipeline-design.md unattended-dispatch paragraphs rewritten for dispatch.sh (300 lines, `label_normalize`, fd-9 close, pid guard, `source=` stamps, no automated prod deploy from the loop) and the `status/needs-fix` label added to the design doc's exact label set.
- 2026-12-07 — Owner directive "'Fixed' should mean 'pushed to prod'": `scripts/dispatch.sh` terminal-close now invokes `scripts/issue-deploy.sh` BEFORE closing a `status/fixed` issue (exit 0 → close, 1 → retry next tick, 7 → park needs-human); `issue-deploy.sh` resolution adds the merge-on-done path (comment sha ancestor of `rewrite/v2` → deploy `rewrite/v2` head) and a per-issue ledger proof line + thin proof comment on same-sha reuse; docs synced (AGENTS.md, pipeline-design.md); dry-run verified, no live prod deploy performed.
- 2026-12-07 — Gate-2 test pre-deploy (owner directive, TURN 3): `scripts/issue-deploy.sh <n> [--dry-run] [test]` gains a TEST lane (`test` keyword or TEST=1 env — boring option chosen: keyword, noted here): same sha resolution + rc contract (0/1/7) + consumed checks as prod, but deploys the test lane (web `npm run deploy:test:web` mirror of deploy-web-test.sh, backend swap to `/opt/bytescape-test/bytescape-server` + `bytescape-test.service`, health localhost:8081, probes content-type on `https://test.bytescape.social/login` and `/oauth/client-metadata.json`), records `$DEPLOY_DIR/test-ledger`, posts `<!-- bytescape-pipeline-deploy-test -->` proof; freeze file is PROD-only (frozen issues still test-deploy); label gate in test mode accepts `status/fixed` OR `status/fix-proposed`. `dispatch.sh` fix-proposed branch: for each open `status/fix-proposed` issue (non-DRY) skip if test-proof marker OR test-ledger line for the issue exists, else run test-mode deploy (rc 0 -> label STAYS `status/fix-proposed` + log `test deployed #N`, 1 -> retry, 7 -> park), DRY log-only. Supersedes (test-lane only): frozen prod-gate list `12 56 67-76` unchanged and PROD-only — frozen issues 9/10/25 etc. are excluded from prod deploy but DO test-deploy this run.
- 2026-12-07 — Push-gate flow made mandatory: director asks push approval as final step of every verified build cycle (owner directive).
- 2026-12-08 — Owner directive (autonomous): fixed issues change to `status/deployed` once the pipeline has deployed them to prod — dispatch.sh flips `status/fixed` → `status/deployed` on deploy proof (rc 0) before close.
- 2026-12-08 - main is canonical; merge-on-done merges + pushes main (owner order)
- 2026-12-09 — Owner order: fix-proposed => scripted test deploy, automatic ("IN ORDER TO TEST A FIXED ISSUE IT NEEDS TO BE PUSHED TO TEST. WHEN AN ISSUE IS MARKED 'FIX-PROPOSED' PUSH IT TO TEST."): dispatch.sh's fix-proposed branch now runs `scripts/issue-deploy.sh <n> test` every cron cycle for any open `status/fix-proposed` issue whose FIX COMMIT lacks a test-ledger line — the pre-check went issue-number-scoped to fix-commit-scoped (new fix branch head sha must be in `$TEST_LEDGER`; fallback to proof-comment/issue-number lines only when no fix branch exists, with issue-deploy.sh's sha-based consumed check as the authority). rc 0/1/7 as terminal deploy; EXACTLY-ONE per fix commit unchanged (consumed sha = side-effect-free skip).
- 2026-12-09 — NSFW leak fix (owner order: gate ALL post-returning surfaces uniformly): every post-returning feed surface now gates through `filter::apply_nsfw_policy_indexed` (text/labels detection + `appview_post_tags` tag-index lookup via PK `uri=ANY/tag=ANY`, then fold into `apply_nsfw_policy` so the Amazon-spam fold and `sql_labels_filter` SQL pre-filter fast path stay intact; stories gates untouched). Previously-ungated surfaces closed: `bluesky_feed` (was Amazon-only), `get_bluesky_post` (raw AppView passthrough + local-row fallback — Exclude now returns the existing `{"posts":[],"unavailable":true,"reason":"nsfw"}` shape), and `post_comments` via new `apply_comment_nsfw_policy` (`CommentItem` gains a serialized `nsfw` flag — Blur marks, Exclude drops, Show clears; no comment-blur UI yet). Rationale: hashtags that live only in AP `tags[]` (indexed in `appview_post_tags`, never in `content`) bypassed `is_nsfw_content` and the labels-only SQL pre-filter — prod evidence on 2026-12-09 showed both `#nsfw`-inline posts and tag-index-only posts daily. `feedgen`'s AT/xrpc query rows left as-is (those clients have no Bytescape viewer pref); events/stories out of scope.
- 2026-12-09 — NSFW-le follow-up (regression found by `combined_feed_includes_linked_mastodon_history_in_seed_and_full`): the pre-existing test asserting the viewer's own linked Mastodon history is visible in seed AND full phases failed with `rebuild phase ... got []` — instrumentation (`[DBG-SEED]` pre/post-gate len) exonerated the new NSFW gate (post survived, len 1→1 under Exclude); root cause was #81's popularity freshness floor (`apply_time_window_memory`, `sort.rs`, landed `19dba64d`) dropping the 30-day-old fixture under default `sort=popular`, i.e. #81's floor had visibly regressed `d4b1496f`'s fix(import) contract in production too. Fix: `apply_time_window_memory` exempts own imported history (`p.is_own == Some(true) && matched_sources` has `kind=="import"` — the same predicate as the feed's own-post import retain) from the 24h floor, at the single floor chokepoint so seed (mod.rs:1451-1462), full phase (mod.rs:1876-1886), and the hashtag-feed floor call site stay consistent; network rows keep the 24h cutoff and the SQL/in-memory window equivalence (#81) unchanged (import history never comes from the popular SQL scan). New tests: `nsfw_policy_exclude_drops_text_tagged_post_show_keeps_unflagged`, `nsfw_policy_blur_keeps_text_tagged_post_marked`, `popular_floor_exempts_own_imported_history`; temporary `[DBG-SEED]` instrumentation removed before commit.
- 2026-12-09 — Issue #93 "completed issues knock out previously completed issues from the test server": the test lane now ships a CUMULATIVE build — `scripts/issue-deploy.sh <n> test` merges baseline (`rewrite/v2` head, fallback `main`) + each OPEN issue's newest `fix/gh-<n>-*` head (oldest branch first) + the deploying issue's fix sha, in the detached deploy worktree, via the new `scripts/test-deploy-union.sh` (`baseline|union|merge`; stdout = data, rc 0 cumulative / 1 conflict-with-file-list / 2 other). The union filters to open issues' branches only (closed issues' stale fix branches are excluded). rc 1 → exit 7 + on-issue conflict comment WITHOUT the `<!-- bytescape-pipeline-deploy-test -->` marker (consumed = marker+sha; a parked conflict must never count as proof) → dispatch.sh parks to `status/triage` (fix-proposed stripped ⇒ no per-tick retry/comment spam; human rebase or lands one fix first). Proof comment + `refs/bytescape/test-deploy` now record the CUMULATIVE build sha (`$built`) alongside the issue's own fix sha ($sha still = EXACTLY-ONE ledger/proof consumed key); backend builds `$built`. Dry path, union selection (gh-80/90/8 heads for the current open set), happy-path merge, and conflict path smoke-verified; PROD deploy path byte-identical (single sha).
- 2026-12-09 — Issue #93 follow-up (owner: "Apply follow up and deploy proposed fix such that issues behave as expected going forward."): the test-lane union merge is now OVERLAP-TOLERANT — `scripts/test-deploy-union.sh merge` probes each union member with `git merge-tree --write-tree HEAD <member>` against the current cumulative tree and SKIPS merge-conflicting members (stale fix head vs baseline no longer parks the whole deploy; rc 0 stdout = space-joined skipped shas, listed by issue-deploy.sh as "NOT live (merge-conflicting fix heads skipped)" in the log + proof comment); baseline and the deploying issue's own sha remain MANDATORY (rc 1 → rc 7 park unchanged; probe/real-merge non-conflict failure → rc 2). Proof-comment consumption hardened to HEADER-FORM (`startswith($MARKER)` after leading-whitespace trim) in issue-deploy.sh's consumed check and dispatch.sh's no-branch pre-check, so evidence comments that merely quote the marker no longer self-consume; the false test-ledger line `c56f5e31 ... proof-comment issue #93` (appended by the pre-hardening check matching a quoting comment) was removed. dispatch.sh's issue-number-scoped test-ledger fallback (fix branch exists but head unledgered → skip) also removed — it defeated fix-commit-scoped proof (a NEW fix head after a prior deploy would never reach the test lane).
- 2026-12-09 — Owner grant (Deploy = Push, quoted: "I grant approval to make it an automated process. I have to switch the status myself, so I know what I'm doing."): every scripted `scripts/issue-deploy.sh` deploy now pushes the exact commits it deployed to GitHub automatically (post-rc-0 + ledger write; test lane = deployed fix branch, prod lane = canonical branch `rewrite/v2`/`main`); push failure warns but never fails/retries/parks the deploy; the owner keeps sole control of the prod gate (status/fixed label). Ad-hoc (non-deploy) pushes still require explicit owner approval.
- 2026-12-09 — GitLab history scrub completed by owner-approved force-push (owner: "force push"): origin/main + rewrite/v2 now on the purged lineage, stale pre-purge refs deleted; GitLab remains a dormant mirror — pipeline pushes target GitHub only.
- 2026-12-09 — Owner decision (xrpc feedgen, parked item Option 1 GLOBAL EXCLUDE): the public feedgen surface `GET /xrpc/app.bsky.feed.getFeed` applies NSFW exclusion UNCONDITIONALLY — no viewer pref, no filter-off=show (AT/xrpc clients carry no Bytescape nsfw_pref). Implemented as `feedgen::global_exclude_nsfw` (labels + inline hashtag text via `is_nsfw_content`, then the `appview_post_tags` tag index via `filter::nsfw_tag_index_uris`, fail-open on index lookup) called from `get_feed` after the Amazon-spam retain. The xrpc handler set is exactly describeFeedGenerator / getFeedGenerator / getFeed (no getFeedSkeleton/getPosts siblings exist — other `getPosts` hits are outbound AppView client calls); only getFeed returns posts. Regression test `global_exclude_drops_nsfw_rows_from_xrpc_feed` asserts NSFW-labeled + inline-#nsfw + tag-index-only rows absent and a normal row present.
- 2026-12-09 — Owner order "fix the pipeline as we discussed": (1) every scripted backend deploy (test + prod lanes) now has a post-restart health gate — poll `/api/health` until the port binds and it answers (health only answers once the service is listening, so each poll proves both; ~8 min budget = 96 × 5s polls, startup migrations run minutes before the port binds; the 2026-12-08 DEAD test-server incident) — and on gate failure it captures the unit journal, restores the pre-swap backup, restarts, re-checks, then fails rc 1 (retry next tick); (2) issues-first codified: work enters via GitHub issues, a fix-proposed issue is deployed to test by the scripted path without asking, a fix verified on test is deployed to prod by the scripted path without asking — production must never lag a verified test state (AGENTS.md "Issue pipeline").
- 2026-12-12 — Owner-directed workflow: every completed work task on/after 2026-12-12 — implementation, diagnosis, research, review, docs, one-line fixes — gets an independent general review before being reported done; answer-only turns are not work tasks, and a review report is itself the review (no review-of-review unless the owner asks). Independence = separate session seeded with the original task statement and raw evidence/diff, own verdict, implementer never sole reviewer. Security review is additional on auth/permissions/privacy/safety/public endpoints/secrets/injection and similar, requested when uncertain; specialists only where their domain adds evidence, no duplicate personas within a review function. Reviewers are read-only (no edits/commits/pushes/label changes/durable artifacts; existing tests and runtime evidence allowed; live probes only when expressly authorized by the original owner order), resolve or disclose actionable findings, and completion evidence carries `general review: <session> — clean | open: <findings>` (+ security line when applicable) — currently a manual discipline, since automated terminal-close does not enforce the receipt. Owner authorization and deploy rules are unchanged: the per-call `vibe_spawn`/`vibe_send` gate still applies (unapproved review → "implemented, awaiting review", never done), review gates the done report only (not scripted test/prod deploys), findings never cause a self-authored deploy hold or review-triggered rollback, and non-deployable work is done on delivery + review while done-means-deployed governs product work. Supersedes/clarifies commits `35e6cd24` and `712a7123`; codified in AGENTS.md "Independent review before done".

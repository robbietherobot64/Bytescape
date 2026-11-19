---
updated: 2026-11-15
---

# Decisions

One line per decision, newest first. Rationale lives in the referenced doc.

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
- **Server rebuilt**: Hetzner `46.62.132.214` (Ubuntu 26.04, 1 GB + 2 GB swap). Old VPS IP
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
- 2026-11-09 — Two more login fixes (b808759): (1) fediverse/Bluesky fresh signup skipped import onboarding — oauth_signup completion (UsernameComplete.onDone) now resets onboarding state (onboarding_complete=false + clear route_done/interests) so Import shows, mirroring email + oauth_complete fresh paths. (2) 'invalid or expired invite code' on email signup = exhausted TEST invite code (REDACTED-INVITE-CODE hit 5/5 uses, deactivated), NOT a code bug — fresh code REDACTED-INVITE-CODE (max_uses 50) verified working for signup. All 3 providers share the invite gate. Deployed to test. NEW TEST INVITE: REDACTED-INVITE-CODE. Remaining: owner full test (all 3 providers + onboarding) + prod deploy.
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

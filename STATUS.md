---
updated: 2026-12-05
---

# Status

**In one line:** Bytescape works — sign in with Bluesky, see your feed, like and share,
follow people, chat (DMs and groups), and browse a growing catalog of real topic feeds.
The basics are solid; automated coverage of the interaction flows is the biggest gap.

## Current phase (2026-12-05)

Public-alpha hardening: the containment batch is deployed to prod (commits 9fab5e1e,
80916bb8 on bytescape.social). Task counts live in `openspec/changes/*/tasks.md` and
`ROADMAP.md`.

- **Public alpha is gate-driven, no date.** Opens when `harden-for-public-alpha` gates 1–7 are
  verified. Overview: `ROADMAP.md`.
- **Deployed to prod:** fail-closed invite-code consumption (all 4 call sites + regression test);
  SSRF guards at 13 user-influenced fetch sites; migrations 119/120 registered (fresh-DB schema
  gap fixed); firehose poison policy (skip after 5 consecutive failures, offset persisted, loud
  error); Google OAuth redirect URI config-plumbed; RSS sync worker started in `main.rs`
  (was dead code); client-metadata templated with `__BASE_URL__`; git history purged of 2 SQL
  dumps + a Plane API key (fresh-clone verified clean; public GitHub mirror never exposed).
- **Next actions:**
  1. Register the prod redirect URI in Google Cloud Console and set `GOOGLE_REDIRECT_URI` on
     the box.
  2. Remaining alpha gates: rate limiting (2.1), reports/moderation (2.3–2.8), dependency
     audit triage + CI gating (5.x), legal docs (3.x).
  3. Ops probes + backups (4.x), contributor packaging (6.x), rollout drills (7.x).
- **Sprint C1 (classifieds foundation) landed:** lexicon, migration, dual write path, validation,
  and category/fee config are live — `openspec/changes/add-classifieds` 1.x, 2b.1 (rest continues).
- **Classifieds shape confirmed:** nine categories, flat posting fee on paid categories, adaptive
  offer/request composer, FEP-0837 + ATProto read adapters, feed-shell UI.
- **License:** AGPL-3.0-only; `LICENSE` added.
- **Location/maps:** shipped 2026-11-19 via `add-map-view` (geocoding at create time,
  Leaflet/OSM map on Events + Exchange, "View on map"). `add-location-maps` is archived as
  superseded (`openspec/changes/archive/2026-11-19-add-location-maps/DISPOSITION.md`).
- **Identity restore for re-used handles (2026-11-21):** deleting an account left its
  `retired_ap_actors` registry row alive forever, and the AP serving paths check that registry
  *before* live users — so signing up again with the same handle produced an actor that answered
  a Tombstone and a WebFinger 404, killing the account's fediverse identity (root cause of the
  QA "no identity after signup" observations). Fix: re-minting an actor id whose owning user is
  gone releases the stale registry row (`ap/issue.rs`, regression test
  `remint_same_username_releases_stale_retirement_registry`), and Bluesky OAuth signups no longer
  mint a second native AT identity — their identity is their linked did:plc (`auth/oauth_signup.rs`
  per-provider mint gate + unit test).
- **Bandcamp embeds fixed (2026-11-20):** `BandcampEmbed` resolves the real track/album id via
  `/api/og` (`og.rs` extracts `bandcamp_id`/`bandcamp_kind` from the page's og:video/data-id)
  before building the `EmbeddedPlayer` iframe — no more "track not available" error page; a plain
  anchor renders until the id resolves. Bandcamp URLs are excluded from link-preview cards (no
  duplicate), content-URL Bandcamp links render the embed block like content-YouTube, and card
  order is media -> text -> reactions (interaction row always trailing). Tests:
  `apps/web/src/components/bandcampEmbed.test.tsx` + 4 `og.rs` unit tests.


## What Bytescape is

An open social app built on the AT Protocol (the tech behind Bluesky). The idea: people
leaving Facebook and Instagram get a home where they keep their history, find their
friends, and control their feed. It connects to the whole Bluesky network — over 40
million people (external network figure, not our measurement).

## Where it runs

- **Live site:** bytescape.social (a rented server in Germany). It works and is up to
  date with the latest code.
- **Topic feed service:** feeds.bytescape.social — publishes real, followable feeds.
- **Local development:** run the Rust backend (`cargo run`) and the React frontend
  (`npm run dev:web`), then open localhost:1420.

## What works today

- **Sign in with Bluesky** (OAuth). Your account is linked securely; we never see your
  password.
- **Home feed** — a mix of posts from people you follow, your topic feeds, hashtags you
  subscribed to, and discovery. Loads in a few seconds (was 23 seconds a week ago).
- **Topic feeds done right.** "Feeds" are now real AT Protocol feeds — anything from
  punk and ska to hockey and curling to photography and cats (about 240 topics in
  the `feedgen.rs` vocabulary). Anyone
  on any Bluesky app can look them up and follow them. You can also combine topics into
  your own custom feed and share it.
- **Interactions** — likes (the heart), emoji reactions, reposts/shares, comments, and
  follow/unfollow, including a hover card on shared posts with a follow button.
- **NSFW content hidden by default** — there's an opt-in toggle in the profile toolbar.
- **Import your history** from Facebook / Instagram / Threads GDPR exports.
  **Verification status (2026-11-08): partially verified — Instagram fully
  verified.** Instagram archives now import photos AND videos (feed videos,
  Reels via `ig_reels_media`, stories via flat `uri`) and imported posts show a
  "📦 {Source} archive" origin badge on the profile. Facebook and Threads
  archives are unverified against real exports (Facebook has a synthetic test
  fixture only). The parser covers the JSON + legacy HTML export formats.
- **Chat — done.** Direct messages and group chats over Bluesky's chat: live
  updates in open windows, unread badges that track what you've actually seen,
  and group chats with their own identity (title/member list, not collapsed
  into a DM).
- **Vault** — a media browser of the images from your own posts, pulled from
  the AT Protocol. (Uploaded/imported archive media lands here too once the
  import path is exercised again.)
- **Stories work across instances** — followers on another Bytescape server see
  each other's stories; new ones arrive within about 10 minutes.
- **Feed layout, redesigned** — permanent tabs (Home / Following / Feeds / Hashtags),
  a proper search bar, sort control, and navigation on the left.

## What we just fixed (2026-11-13) — new accounts invisible to the relay (root cause)

The real cause of "AP-signup accounts not active on the Atmosphere." Two layered
bugs, both fixed:
1. **No `requestCrawl`** on account creation (`PdsAccount::create`) — new accounts
   were never registered with the relay.
2. **`#sync` snapshot gated on `cursor.is_none()`** (`subscribe_repos_handler`):
   a relay reconnecting with `cursor=32` (== current max seq) had no backlog to
   replay AND never received the `#sync` snapshot that establishes existing repo
   heads → it sat connected, waiting for events after seq 32 that never come →
   `RepoNotSynchronized` forever. The snapshot now also goes to live-edge
   subscribers (`cursor >= max_seq`). Verified: a WS subscriber at `cursor=32`
   now receives 8 `#sync` frames (was 0).

Every PDS sync endpoint (getRepo/getLatestCommit/getRepoStatus/listRepos/
describeServer), the CAR, the DAG-CBOR firehose framing (matches the rsky
reference impl), and the `did:web` DID doc were re-verified correct — the gap
was purely the snapshot gating + missing crawl registration.
  *(Corrected 2026-11-14: "purely" is no longer true — the `did:web` cohort also
  proved permanently invisible to the AppView (bluesky-social/atproto#4379), now
  resolved by the did:web→did:plc re-identify, see `DECISIONS.md` and the archived
  change `add-at-identity-reidentify`.)*

## What we just fixed (2026-11-13) — chips truthful, AP reactions, relay registration

Three live-reported issues:

1. **Phantom hashtag chips on AP posts.** The AP matcher stamped `#activitypub`
   on a political post with no such hashtag. Two causes: a `#tech`-matches-`#techno`
   substring bug (no boundary), and word-matches labeled as `#hashtag`. Now a
   chip is `#hashtag` ONLY for a real hashtag occurrence (boundary-checked); a
   word mention is kind `interest` (rendered as the label, no `#`). Verified:
   6/6 hashtag chips truthful, 0 phantom; word matches render as `interest`.
2. **AP reactions 400 "Interaction failed."** `perform_platform_react`/`unreact`
   only accepted `ap`/`activitypub`/`bluesky`, but the frontend sends the real
   network labels (`mastodon`/`lemmy`/`pixelfed`) from `source_from_uri`. Now all
   AP network labels route to the AP bridge (matching `feed_follow`, which also
   gained `lemmy`/`pixelfed`/`misskey`). Verified: like/unlike a `mastodon` post
   returns ok.
3. **AP-signup accounts "not active on the Atmosphere."** New accounts minted a
   `did:web` handle + profile record but were **never registered with the relay**
   (no `requestCrawl`) → `RepoNotSynchronized`, profile not found, not searchable.
   `PdsAccount::create` now fires `requestCrawl` to `bsky.network` on creation so
   every signup is crawled + indexed. (Our sync endpoints + `describeServer` are
   healthy; relay ingest is async — a pre-fix account needs the relay to catch up.)

## What we just fixed (2026-11-13) — fediverse content crowded off the feed

The feed went "just Bluesky again" — interest-matched AP posts existed (scoped
`fediverse` showed them) but got sliced to 0 in the merged 30-item page. Two
causes:
1. **Crowding:** AP posts share `hashtag:X` buckets with Bluesky posts that win
   on raw recency (firehose seconds vs AP hours), so `truncate_with_source_floor`
   cut them all. Added a **fediverse reserve** — up to 1/3 of the page for
   interest-matched AP, round-robin across networks (Mastodon/Lemmy/Pixelfed) so
   one network can't starve the others, capped so it can't swallow the page. AP
   posts are excluded from the generic per-key floor pass (they'd double-book via
   their shared hashtag chips). Applied to both seed (30) and full (200) caps.
2. **Stale snapshot:** the serve-first feed snapshot cached the pre-fix page.
   `phase=rebuild` regenerates it; a deployed build's snapshots refresh on the
   120s stale window.

Regression tests `truncate_tests` cover the crowding bug and the reserve cap.
Verified live: `xxlovingislivingxx` merged feed = 30 items, **10 AP** (was 0),
interest-chipped (activitypub, linux, hardware, politics, games, gaming, steam).

## What we just fixed (2026-11-13) — fediverse content now responds to interests

The Fediverse tier was a raw recency firehose (newest `https://` rows, no
matching) — disconnected from the interest/source system the Bluesky content
uses. Now AP content is filtered to the viewer's interests (hashtag *or*
keyword match in text) and labeled with the matched-interest source chip,
exactly like the Bluesky tiers.

- `fetch_appview_ap` takes `interest_tags` and returns only posts matching one
  (a wider recent window is scanned then filtered in memory — matches are the
  minority). No network call.
- Both `combined_feed` phases stamp each AP post's matched-interest chips
  (`post_contains_tag` → `tag_sources("hashtag", tag)`) plus the `Fediverse`
  chip, and drop unmatched AP rows.

Verified live: `korendian` (cats, dogs) → dog AP post with `dogs` chip;
`xxlovingislivingxx` scoped to `fediverse` → astronomy/stargazing AP posts with
those interest chips. Every surfaced AP post carries an interest chip.

## What we just built (2026-11-12) — ActivityPub content live in the feed

The feed now shows real ActivityPub content pulled from across the fediverse —
Mastodon, Pixelfed, Lemmy/PieFed, Misskey and other AP software. This is a
standing, self-expanding ingestion, not a one-shot import.

- **Standing puller** (`ap/public_feed.rs`, spawned from `main`): polls public timelines on a managed source set every
  ~5 min and ingests through the single `ingest_activity` write path
  (idempotent). Mastodon/Pixelfed via `/api/v1/timelines/public`; Lemmy via
  `/api/v3/post/list`, both normalized to `Create{Note}`. SSRF-safe
  (`ap::remote` guards).
- **Source registry** (`ap/sources.rs`, migration 083): a broad seeded set of
  instances plus **discovery** — every ingested author's host is upserted, so
  the registry grows across the fediverse (seeded 17 → 188 live). Health-based
  verification: repeatedly-failing hosts cool down and are periodically
  re-probed (the "criterion of verification").
- **Parser broadened** (`ap/ingest.rs`): accepts `Note|Question|Article|Page|
  Audio|Video`, so Lemmy `Page`/`Article` and Mastodon long-form/polls ingest
  (was `Note`-only, dropping Lemmy).
- **Surfaced in the home feed**: a labeled **Fediverse** tier in `combined_feed`
  (seed + full phases) so AP content is actually visible (it was buried under
  ~1.7M firehose rows by pure recency). `source_from_uri` now labels
  mastodon/pixelfed/lemmy by object path. Following tier extended to AP actor
  URLs so followed fediverse authors show.

Verified live on `test.bytescape.social`: `/api/feed/combined` returns AP posts
(real text + `Fediverse` chip + platform labels); 714+ rows across
mastodon/lemmy/misskey (pixelfed photo/story objects land in `appview_stories`).
Migration 084 adds a partial index for the AP feed query.

## What we just changed (2026-10-23)

Interests and feeds are now **one mechanism**: picking an interest
subscribes its real topic feed plus its hashtags, the Home feed shows
those sources with provenance chips, and removing the interest removes them
immediately. The old "pick your feeds" screen no longer hijacks the feed —
"Discover feeds" is a button you press, not a wall you hit. Picked feeds and
interests also sync to your Bluesky account's saved feeds/preferences (a
one-time account re-link is needed to enable that sync and live search
enrichment; old tokens lack the new permissions).

## What we just changed (2026-10-29)

**Chat is done** (see above), and the left navigation was reworked to the final
shape: Feed / Events / Classifieds / Groups / Vault / Profile / Accounts, with
Events/Classifieds/Groups greyed out until they exist, messages on a bottom-left
"Messages" button with seen-aware unread badges, logout in the bottom-right
corner, and situational notification badges instead of a notifications page.
Account data was restored end to end: messages (chat now routes through your
PDS), the vault (media from your own posts), and account linking (a bad OAuth
scope had broken it).

**Feed loading is now serve-first.** The feed had stopped loading entirely:
with 100+ subscriptions it fetched every source one after another with no
network timeouts, so one slow source — or one dead feed generator — could
hang the request forever. The deeper problem turned out to be database
query plans: hashtag and follow-set searches matched against post *text*
and mis-ordered indexes, so every load re-scanned millions of rows. Now
there is an extracted hashtag table, per-source lookups that stop as soon
as they have enough rows, correctly-ordered indexes, and hard timeouts on
every outbound call.

The last step made load time independent of feed size: the seed response is
**precomputed and stored** (one JSON row per user+sort) and served back in
the pipeline's place — measured **70-120ms including after restarts** (it
was 45 seconds). A request with no snapshot gets an **approximation of the
user's own feed** instantly (recent network content, muted/NSFW filtered,
interest-tagged posts first) while the real feed is rebuilt in the
background; the first-ever visit is never slow again. Scroll to the bottom
auto-loads the next page (the seed's own cursor continues into live,
bounded page fetches with zero overlap), and posts newer than the visible
feed top appear at the top as soon as they exist — immediately if the user
is at the top, otherwise when they return to it. Per-tier timings stay at
debug level (`[FEED-T]`), snapshot activity logs as `[FEED-SNAP]`.

**The interest catalog was expanded from 51 to 240 options** across 17
categories. The server already carried a deep topic vocabulary (131 topics
— punk, ska, hockey, reggae, esports…) that the picker barely exposed; the
picker now surfaces all of it and the topic table grew to 241 with new
families: animals (rats, spiders, fish, dolphins, whales…), gaming by
platform (PC, Xbox, PlayStation, Switch, VR…), individual music genres (no
more combined "X & X" picks), full sports, homesteading and lifestyle,
food & drink, faith, and communities & identity (gay, lesbian, bisexual,
transgender, asexual, aromantic, pansexual, polyamory, nonbinary,
intersex). All 51 old picker ids still resolve, so nobody's saved
interests break. The selection cap is 50 (shared constant).

**Feed quality: thin topic feeds and junk-scoped hydration are fixed.**
Two bugs: (1) topic feeds like Polyamory showed 2 posts while Bluesky
search showed dozens — every handle-gated query read only the ~1% of
index rows that had display handles, and the topic matcher regex-scanned
all history (12-60s, or 3 items); (2) the first open of a topic feed
showed unrelated network posts (the serve-first approximation's top-up
violated "exactly that source"). Now: no query filters on
`author_handle` (handles resolve from the did→handle map, fall back to
the DID, and a backfill fills the column), topic feeds read extracted
`kw:<term>` rows written by the ingest trigger from the topic vocabulary
(synced from feedgen.rs TOPICS at startup), and scoped views never get
the approximation. Polyamory: 30 on-topic posts at 24ms warm / 1-2s
cold (was 2-3 items). The historical keyword backfill (7-day window) is
still draining in the background; speeds settle as it finishes.

## What we just built (2026-11-02)

**Stories shipped end-to-end** (OpenSpec `add-stories`, 21 tasks + interaction
extensions). `com.bytescape.story` records on users' PDSes (real blob media via
the new PDS blob store — stories follow the DID), flexible lifetimes (24h/7d/
Until date/Never + scheduled start + pin-to-front), and **statuses are
stories**: `app.bsky.actor.status` renders as rich text cards (backgrounds,
SoundCloud/Bandcamp) in the same rail and viewer. Expiry is a transition, not
erasure: media copies to private storage, the public record is deleted, and the
story lives on in the owner-only Vault archive — reshareable (as story or
post) or permanently deletable. Post-parity interactions (emoji reactions,
comments, reshare) ride the existing post machinery against story URIs.
Pixelfed/AP compatibility is described in the stories entry of
`wiki/architecture/decisions.md` (the stories-cross-protocol page was removed
in the 2026-11-19 wiki refresh).

## What we just fixed (2026-11-06) — story sync across instances

Stories were invisible between people on different Bytescape servers, and new stories
from people you already followed never arrived. Three fixes, all verified live on
bytescape.social and test.bytescape.social (27/27 tests):

- **Native follows now enter the story circle.** The circle read only Bluesky-import
  rows, so local follows (`https://domain/@user`) were dropped — you couldn't see a
  local friend's stories. The circle now resolves them to the follower's AT identities
  (native PDS DID and/or linked Bluesky DID) and includes both. UI Bluesky follows and
  unfollows also write/delete the `follows` rows now — before, only the repo record was
  created, so follows made through the UI stayed invisible until the next login.
- **Catch-up re-fetches known authors.** The sweep only fetched authors missing from the
  index, so new stories from already-indexed authors never arrived. It now sweeps
  missing-first then known authors, bounded at one fetch per author per 10 minutes.
  Evidence: a story published on the test server appeared on the live server 8m37s
  later — one cooldown window.
- **Cross-instance resolution works end to end.** Bluesky's profile API can't see
  unindexed did:web users, so handle-follows of foreign Bytescape users resolved to
  nothing; a `resolveHandle` fallback now resolves them. The `handle.invalid` sentinel
  (an unresolved-account marker) is never persisted anymore — it had been overwriting
  real handle mappings and poisoning by-handle lookups. did:web documents fall back to
  the apex path-form URL when a subdomain is unreachable.
- **User subdomains have TLS and routing.** Caddy now serves `/.well-known/*` to the
  app (it fell through to the SPA before, so handle resolution and OAuth discovery were
  broken through the domain) and covers `{user}.bytescape.social` /
  `{user}.test.bytescape.social` with on-demand certificates gated by the app's
  `/caddy/ask` endpoint. Same-server (test-gamma → test-delta) and cross-server
  (test-gamma → live) story rings both verify.

## What we just fixed (2026-10-14 to 16)

A code review found 18 real problems in the interaction code. All the important ones are
fixed: toasts that failed silently on the Profile tab, a heart counter that double-counted
likes, a follow button that couldn't handle Bluesky users, expired-token errors that
asked you to re-link unnecessarily, and a hover card that closed under your cursor. Two
were rejected as false alarms.

## What we just built (2026-11-08) — Events: standalone site + records

**Events exists now** — the greyed nav item is live, and the section has its own
deployable site.

- **Standalone site** at `events.bytescape.social` — **live and verified on
  `events.test.bytescape.social`** (anonymous browse → SSO sign-in → create →
  RSVP → replace → delete all exercised over real TLS). The prod Caddy block is
  ready in `deploy/Caddyfile` (owner applies it at prod deploy);
  `events-check` CI job + `npm run deploy:test:events` ship the build.
- **The repo is an npm workspace now**: `apps/web` (moved from
  `bytescape-frontend/`), `apps/events`, `packages/events-ui` — one shared
  Events component tree mounted by both the site and the main app's Events tab
  (integration by import; per-app independent builds and deploys).
- **Events are AT Protocol records**: creation writes
  `community.lexicon.calendar.event` to the creator's PDS and RSVP writes
  `community.lexicon.calendar.rsvp` (dual path — native local PDS / linked
  Bluesky `repo_write`); the database is a derived index fed by a relay arm, a
  local-PDS arm, and write-through after each of our own writes. Events made
  here are readable on atmo.rsvp/OpenMeet and theirs here — **223 events pulled
  in as launch content** via the bounded author backfill
  (`ops/backfill-calendar-authors.py`), with the live relay arm feeding both
  deployments continuously.
- **One login across `*.bytescape.social`**: login also sets an HttpOnly family
  session cookie (Bearer flow unchanged; cookie-authenticated writes require a
  family `Origin`); the events site signs in via an SSO hop with a
  family-validated `?next=`.
- Legacy `/api/events/{uuid}` routes, the AP-era `events`/`event_rsvps` tables,
  and the old EventsScreen are removed (breaking-internal — both frontends
  shipped together). Migration replay gained two guards (010 legacy-shape
  check, 079 idempotent drop) so restarts can never wipe comments.
- Local dev: `npm run dev:events` (port 1421) beside `npm run dev:web` (1420).

## What we just changed (2026-11-09) — Events surface rebuilt

The events section now reads like the feed instead of fighting it:

- **Layout**: a 600px reading column plus a 300px rail, centered — the feed's
  own widths. The permanent filter rail is gone (it was crushing the column);
  status tabs, search, a **collapsed Filters** disclosure, and **+ New event**
  share one compact toolbar row.
- **Right rail is functional**: **Your events** (going / maybe RSVPs) and
  **Your interests** — your feed interests translate into the default listing,
  so a Ska subscriber opens events and sees ska events (toggle topics or switch
  to *All events* from the rail).
- **How matching works**: `calendar_events.topics` is derived at index time
  from the feed's topic vocabulary (migration 081; startup backfill repaired
  228/236 existing events). The list API gained a `topics=` filter (GIN-indexed)
  and `/api/events/interests` returns the viewer's interests as topics.
- **Feed interests carry over without a second picker**: the rail only toggles
  what is already chosen in the feed.
- Verified in dev on both hosts (events tab + standalone site): filters
  collapsed by default, interest-filtered listing, chip toggles, detail view
  inside the column, RSVP-rail fallback for accounts without a linked identity.

## What we just changed (2026-11-12) — live test feedback: scroll, handles, interest noise

Three defects reported on test.bytescape.social, fixed and verified live:

- **Scrolling**: the events grid (`.ev-page`) never owned an overflow container
  in the web shell — `.tab-content` clips, so the event list and the event detail
  were cut off. The web host now makes the grid the scroll owner
  (`.tab-content > .ev-page`); the standalone site already scrolled via
  `.events-app-body`.
- **Usernames, not DIDs**: `calendar_events.author_handle` was NULL for every
  event (firehose indexing has no handle). Authors now resolve at read time
  (local DID→handle cache → Bluesky getProfiles, bounded and persisted), and the
  background handle resolver also backfills `calendar_events`. Verified: 0 DID
  fallbacks in the interest-filtered list; the detail view shows the handle.
- **Interest noise**: `"board"` was a tag of the Tabletop topic, so "Advisory
  **Board** Meeting" matched `tabletop` for a tabletop subscriber. The tag is
  gone (tags now tabletop/boardgames/boardgaming; keywords "board games" and
  "board game"), and the startup backfill now recalculates
  `calendar_events.topics` for every row instead of only filling empty ones
  (8 rows corrected). The advisory meeting now has no topics; real board-game
  events still match.

Deployed to test.bytescape.social (binary + web static). 81 server tests pass.

## What we just changed (2026-11-12) — events cards read like feed posts

- **Provenance**: every event card shows the interest(s) that surfaced it
  (`EventView.topics` from the derived topic index, intersected with the active
  interests). "All events" shows no chip — nothing filtered it.
- **Post layout**: title/date/location/author, then the description clamped to
  four lines with **Read more**, then the media slot: the event image (16:9
  cover) when the record carries one, otherwise an OpenGraph link preview of
  the event's external link (title/description/thumbnail, domain fallback).
  Links in the description are clickable and must not open the card.
- Live on test on both surfaces; a synthetic image event verified the cover
  path and was removed.

## What we just changed (2026-11-12) — events feed gets source tabs

- **Source tabs**: Home / Following / Feeds / Hashtags above the toolbar,
  mirroring the main feed. Home = every event; Following = events RSVP'd
  going/maybe by accounts you follow; Feeds = events whose derived topics
  match your feed subscriptions' topics (a Tabletop feed shows tabletop
  events); Hashtags = events whose name/description contains a hashtag you
  follow. The status/search/Filters/+New event bar sits directly below.
- **Same shell as the feed**: the events section now renders the main feed's
  actual tab strip, action bar, and right column — the shared `SourcesPanel`
  and `SourceSearch` moved into `@bytescape/events-ui` and are imported by
  both the feed and events. The rail shows the same populated Following (8) /
  Feeds (8) / Hashtags (23), search, delete-confirm flow, and **Your events**
  below. Clicking a row opens a source tab exactly like the feed; closing the
  tab (or Home) clears the scope. No bespoke scope line or lookalike panel.
- **Interest layer removed**: the "Matching your interests" line, the
  "Your interests" panel, the per-card interest chips, and interest-based
  filtering are gone. The derived `calendar_events.topics` column remains
  (it powers the Feeds tab). `GET /api/events/sources` is the new source list;
  the old `/api/events/interests` endpoint is removed.
- **Hashtags match the exact tag**: `#tag` or the bare word `tag`,
  boundary-checked (`#cat` never matches `#cats`) via one shared matcher
  (`crate::tags`) used by both the events surface and the main feed's chip
  matchers. The earlier topic-family fallback is gone — it bled
  `#astrophotography` into `#astronomy` and `#atproto` into `#activitypub`
  (sibling tags share one derived topic rkey). Verified live on the reporting
  account: `#astrophotography` lists only astrophotography events, astronomy
  club events stay under `#astronomy`. Feed topic mapping also stops adding
  broad label tokens when a specific feed topic matched (PC Gaming no longer
  claims every `gaming` event).
- **Feed accuracy (Climate feed fix)**: topic derivation now follows the
  main feed's canonical rule — vocabulary tags match only as `#tag` tokens,
  keywords as whole words. Bare-word tag matching was bleeding prose into
  feeds ("creative environment" → climate; "art therapy" → mental-health;
  "Garden Layout", a Bengaluru neighborhood, → gardening). Verified live:
  the Climate feed now lists only climate events (a bat lecture on
  "climate warming", an architecture talk on buildings and climate); the
  Space feed lost "adorn your space" painting workshops. Fixed alongside: the
  main feed's `kw:` keyword rows never worked (regex captured the boundary,
  not the term — 709K garbage rows); the term is now captured and the
  7-day window re-derived. Recall is restored per-topic through `keywords`
  (`skateboard` added; `space` dropped as a bare word per the `board` rule).
- **Source-only feeds + provenance**: lists (Home and every tab) only contain
  events matched by a followed RSVP, a subscribed feed, or a subscribed
  hashtag — unmatched network events never surface (deep links still open
  them; signed-out visitors get a sign-in prompt). Home = the union of the
  viewer's sources. Cards carry one provenance chip per kind — Following, one
  feed label, one hashtag label — with no fallback chip. The backend computes
  matches once per list against the viewer's follows and subscriptions.
- Verified live on test with a seeded fixture (following RSVP, `#tabletop`
  text, tabletop topic) across all four tabs and per-source scoping; fixture
  removed. Re-verified after the shell extraction: the feed and events both
  render the shared `SourcesPanel` (Following 8 / Feeds 8 / Hashtags 23);
  clicking Tabletop opens a source tab and scopes to 4 events; closing it
  returns Home; the feed's search still lists Feeds/Hashtags/Generated feeds.
  Hashtags tab verified with real events; cards show `📡 Tabletop` plus
  `#️⃣ #boardgames`.

## What we just changed (2026-11-19) — group counts reconcile, group feed purity, lightbox identity, interest suggestions

- **Group/federated counts match the home instance** (owner QA: 4 upvotes / 0 comments shown where
  the source had 36 / 11): counts live in denormalized `appview_posts` columns frozen at ingest; the
  refresh-on-view reconciler only covered the first 25 URIs of a served page and the lazy thread
  fetch never wrote counts back. Now: a budget reconciler (most-stale-first, 40/page, age-scaled
  freshness — 3 min for young posts, 10 min after, `counts_refreshed_at` in migration 113),
  thread-size write-back on every comment fetch, and `GREATEST(reply_count, comment_count)` on
  every card query (the sources/discover/search/profile surfaces that hardcoded `replies_count: 0`
  now carry the real count).
- **Individual group feed is strictly the community** (owner QA: name-matched Bluesky posts):
  `GET /api/feed/combined?ids=groups:<actor_id>` now serves the group's own posts by
  `group_actor_id` instead of falling through to the viewer's interest tiers; regression test
  seeds a name-lookalike post from an unrelated author and asserts it never appears.
- **Lightbox identity + comment UX** (owner): author/community names navigate and carry follow
  buttons (round-10 header treatment); the comment-author follow applies server truth and surfaces
  failures instead of silently reverting; the thread label shows the real loaded comment count.
- **Interest-based Groups panel** (owner feature): `GET /api/groups/suggested` maps
  `users.interests` to cached Lemmy/PieFed community search (ranked, deduped, migration 114) and the
  right rail renders suggestions with explicit one-click follow — never silent auto-following.
- Deployed to test (commits bb1c794, e10afb5, ea0d065, 767850b, dfe2a1d); server suite green
  (420/420 with the pds block-store fix), web 66/66.

## What's missing (honest gaps)

- **Automated coverage of the interaction flows.** The server carries 420 tests and the
  web app has a vitest suite (feed merge/window, comment-count labels, markdown/XSS
  sanitizing, token-refresh handling, community context, stories, suggested groups,
  sources panel), but nothing exercises the like / share / hover-card interaction flows.
  Extending that coverage is the top quality task.
- **Topic feed records aren't published yet.** The service works and serves the feeds,
  but the "business card" records that make feeds discoverable in Bluesky's own UI are
  one step away — the plumbing is built and waiting (your account is now authorized for
  it after the last re-link; `POST /api/feedgen/publish` writes `app.bsky.feed.generator`
  records and tracks them in `published_feeds`). Shelved with the feed freeze (2026-11-06).
- Small cleanups remain from the review (a shared emoji constant, a couple of
  duplicated code spots). None affect users.

## What we just fixed (2026-11-07) — feed & account lifecycle (frozen)

Final feed polish before the freeze, verified on test.bytescape.social and
bytescape.social:

- **Onboarding is account-scoped.** A server `users.onboarded` flag now drives
  the onboarding gate (was browser localStorage, which a re-created account
  inherited — onboarding was skipped and old interests leaked in). Fresh
  accounts route through Import → interests picker; saving interests marks the
  account onboarded. Returning logins no longer re-prompt onboarding after
  logout (the OAuth callback marks returning users; the client only resets
  state for new accounts).
- **Account deletion really deletes.** `delete_account` purges the Bytescape
  story (`com.bytescape.story`) and mirrored status from the AT Protocol repo
  for every account, and wipes the whole repo for native accounts (Bluesky-
  linked accounts keep their standard Bluesky records, per policy). A broken
  query (the stories table has no `rkey` column) had silently swallowed the
  purge; it now parses rkeys from record URIs. Covered by a regression test.
- **The feed shows only your content.** The global-recent "approximation" that
  injected up to 30 random network posts (no provenance) is deleted outright,
  along with the discover fallbacks and stale snapshot cache. Missing snapshot
  → real personalized pipeline runs and a terminal-style loader scrolls your
  interests while it loads. Posts carry provenance chips (which feed/hashtag
  matched).
- **Hashtags survive onboarding.** Interest hashtags were deleted by the dead-
  platform purge (they share the legacy `mastodon:{tag}` key format); they are
  now exempt and appear immediately in the sidebar.

## What we just fixed (2026-11-12) — native PDS relay discovery + interactions

- **Native accounts can now be discovered on the network.** The PDS implements
  the full relay-facing sync surface (`describeServer`, `listRepos`, `getRepo`,
  `getLatestCommit`, `getRepoStatus`, `getBlocks`) and registers with
  `bsky.network`. `getRepo` exports a valid CAR (root CID == `getLatestCommit`,
  verified by hash) and `getBlocks` accepts both single-scalar and repeated
  `cids` query shapes. Handles are full domains in `describeRepo` and declared
  via `alsoKnownAs` in the DID documents. Verified live: `requestCrawl` 200, the
  relay holds open `subscribeRepos` connections (cursorless + `cursor=31` replay),
  and `getRepo`/`getBlocks`/`getRepoStatus` serve correct payloads. Bluesky's
  public AppView still reports `RepoNotSynchronized`/profile-not-found — the relay
  is consuming the firehose but the new `did:web` account has not yet finished
  network indexing (relay-side ingest lag, not a client defect); re-check
  `getProfile` after Bluesky's pipeline catches up. *(Corrected 2026-11-14: not
  ingest lag — `did:web` events are dropped by the AppView permanently
  (bluesky-social/atproto#4379). The account was re-identified to a per-user
  `did:plc` (091 runner, `REIDENTIFY_DID_WEB`) and the old identity tombstoned;
  see `DECISIONS.md` 2026-11-14.)*
- **The firehose speaks DAG-CBOR.** `#commit`/`#sync` frames were built through
  `serde_json` (text CIDs, integer-array blocks) and relays rejected them; they
  now use tag-42 CID links and byte-string blocks. Fresh `subscribeRepos`
  subscribers get a `#sync` snapshot per repo on connect, so a relay can
  establish an existing account's head instead of staying `RepoNotSynchronized`.
  Regressions in `pds::frame_tests` cover the frame contract and query parsing.
- **Likes write real network state.** Native reactions create/delete
  `app.bsky.feed.like` records on the user's PDS (verified live: like emitted a
  public record, unlike removed it) and surface failures to the client instead
  of local-only success. `reactions_require_and_use_a_real_at_identity` covers
  the native-write and missing-identity paths.
- Imported Mastodon history renders on profile and Home; wall display uses the
  archive-origin label (a stale test asserting raw action text was removed).
- **ActivityPub Phase A + B shipped (additive).** Every account
  can be a dual-protocol citizen (AP actor + AT identity cross-linked via
  `alsoKnownAs`, migration 080), sign-in expands to Mastodon OAuth, and AP
  content (Mastodon/Pixelfed Notes + Stories) ingests into the feed. Phase C
  (outbound interactions: inbox/outbox, Follow/Like/Announce/Accept/Undo,
  delivery) has shipped as part of the integrated surface. Federation is
  integrated and live, not feature-flagged; suite green.

## What we just fixed (2026-11-11) — imported Mastodon history

- Imported archive posts are exempt from stale-network retention pruning; all 16
  re-imported Mastodon rows survived repeated live prune cycles on the test server.
- Profile and Home now resolve a linked account's actor URL to its stored identity,
  so the existing archive is returned instead of an empty feed. Home includes this
  history in both seed and full responses, and the default platform filter no longer
  hides Mastodon posts in the browser.
- Verified live on `test.bytescape.social`: the profile renders the archive and Home
  visibly includes the imported posts under "Imported history". Focused server
  regressions cover the profile lookup and both Home response phases.

## Retired

- **Software Factory** (session-tracking tooling) — decommissioned 2026-10-16. It never
  touched the Bytescape app itself.
- **ActivityPub / Mastodon support** — removed 2026-10-11 on purpose, then re-added
  2026-11-02 as the dual-protocol pivot: ActivityPub is a native second protocol
  (actor documents, WebFinger, shared inbox,
  Mastodon follows/likes/comments/reposts, fediverse ingest). See `DECISIONS.md`
  2026-11-02 and `wiki/architecture/decisions.md`. (Before the re-add, posts from
  Mastodon users could still appear via the official bridge — normal AT Protocol
  traffic.)

## Next actions

The feed is frozen at MVP (2026-11-06, final polish 2026-11-07) — no further feed
development; reopening it is a deliberate call. The remaining work is elsewhere:

1. **Events: AT-native-first shipped (2026-11-08); ActivityPub ingest next.**
   The standalone site is live on `events.test.bytescape.social` (records +
   atmo.rsvp/OpenMeet interop, 223-event backfill, shared-cookie SSO) —
   decision recorded in `DECISIONS.md`. Remaining: **prod deploy of the events
   site** (owner: apply the `deploy/Caddyfile` block on the shared box, rsync
   `npm run build:events` output to `/srv/bytescape/events`, ship the server
   binary, run `ops/backfill-*` against the prod DB) and the AP leg
   (Mobilizon/Gancio → index `source` column) per the dual-protocol model in
   `wiki/architecture/decisions.md`.
2. **Import pipeline (partially verified).** Instagram fully verified (photos +
   videos + origin badge). Facebook and Threads archives still unverified
   against real exports — test with a real Facebook export end to end.
3. Extend the web test suite to the like / share / hover-card interaction flows.
4. Backlog from earlier planning: cut dead code (~6.5k lines), tighten security
   stubs, real migration tooling.
5. Federation expansion continues (outbound AP delivery keeps broadening —
   see `DECISIONS.md` 2026-11-12/13 and `wiki/architecture/decisions.md`).
6. **`add-identity-model` (workstream A, 2026-11-21).** Owner decisions encoded
   in the openspec change (validated `--strict`); OQ-5 manual-migration guard +
   both regression tests landed in `bytescape-server/src/api/settings.rs`
   (commit `e0a2620`). Remaining: switch-account backend (tasks 6.1/6.2 —
   quick-switch via existing session/token endpoints, logout revokes the
   presented refresh family) + integration tests, then the bottom-right
   switcher UI in `apps/web/` once that lane goes green.

## Open forks

All product forks were resolved on 2026-10-10 (see
`docs/plans/2026-10-10-0935-feat-open-forks-resolution-plan.md`): no listing fees,
messaging rolled out in phases, community-run moderation, web first. One research item
remains open: the "Roomy" lexicon model, which the messaging spaces phase depends on.

## Standing rules

- **Always keep a working invite code active on `test.bytescape.social`.** The
  assistant must maintain a fresh, unused invite code and include it in
  replies on request, so the owner is never locked out of the test server.
  Generate with: `openssl rand -hex 8 | tr 'a-z' 'A-Z'`, insert into
  `invite_codes (code, max_uses=1, is_active=true)`.
  - **Active code:** [REDACTED] (redacted from docs; request a fresh code from the owner).

---
updated: 2026-11-11
---

# Status

**In one line:** Bytescape works — sign in with Bluesky, see your feed, like and share,
follow people, chat (DMs and groups), and browse a growing catalog of real topic feeds.
The basics are solid; testing is the biggest gap.

## What Bytescape is

An open social app built on the AT Protocol (the tech behind Bluesky). The idea: people
leaving Facebook and Instagram get a home where they keep their history, find their
friends, and control their feed. It connects to the whole Bluesky network — over 40
million people.

## Where it runs

- **Live site:** bytescape.social (a rented server in Germany). It works and is up to
  date with the latest code.
- **Topic feed service:** feeds.bytescape.social — publishes real, followable feeds.
- **Local development:** run the Rust backend (`cargo run`) and the React frontend
  (`npm run dev`), then open localhost:1420.

## What works today

- **Sign in with Bluesky** (OAuth). Your account is linked securely; we never see your
  password.
- **Home feed** — a mix of posts from people you follow, your topic feeds, hashtags you
  subscribed to, and discovery. Loads in a few seconds (was 23 seconds a week ago).
- **Topic feeds done right.** "Feeds" are now real AT Protocol feeds — anything from
  punk and ska to hockey and curling to photography and cats (about 113 topics). Anyone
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
Pixelfed/AP compatibility documented in
`wiki/architecture/stories-cross-protocol.md`.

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

## What's missing (honest gaps)

- **No automated tests for the interface.** Nothing catches regressions in the like /
  share / hover logic. Standing up a test setup is the top quality task.
- **Topic feed records aren't published yet.** The service works and serves the feeds,
  but the "business card" records that make feeds discoverable in Bluesky's own UI are
  one step away — the plumbing is built and waiting (your account is now authorized for
  it after the last re-link). Shelved with the feed freeze (2026-11-06).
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
- **ActivityPub / Mastodon support** — removed 2026-10-11 on purpose. The app is
  AT-Protocol only. (Posts from Mastodon users can still appear via the official
  bridge — that's normal AT Protocol traffic.)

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
   (Mobilizon/Gancio → index `source` column) per
   `wiki/architecture/ap-pivot-plan.md`.
2. **Import pipeline (partially verified).** Instagram fully verified (photos +
   videos + origin badge). Facebook and Threads archives still unverified
   against real exports — test with a real Facebook export end to end.
3. Stand up the test setup; add tests for likes, shares, and the hover card.
4. Backlog from earlier planning: cut dead code (~6.5k lines), tighten security
   stubs, real migration tooling.
5. Stories/federation continues (the dual-protocol plan in
   `wiki/architecture/ap-pivot-plan.md` is still a plan).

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
  - **Active code (2026-11-08):** `REDACTED-INVITE-CODE` (single-use).

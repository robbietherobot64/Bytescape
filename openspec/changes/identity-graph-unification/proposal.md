# Proposal — identity-graph-unification

## Why

The cross-protocol follow/identity pipeline is broken end to end. Inbound
ActivityPub never reaches the backend (Caddy only routes `/@*` to the server
when `Accept` contains `activity+json`; Mastodon's delivery worker sends only
`Content-Type`, so every Follow/Accept/Undo POST is swallowed by the SPA —
prod DBs show **0** inbound Follows, **0** `followers` rows). Our AP actor
advertises `followers`/`following` URLs we never serve (404) → Mastodon marks
the account `hide_collections` and shows the owner "This user has chosen to
not make this information available". Follow *writes* work only Bsky→Bsky;
Mastodon-linked accounts have no write path at all (`no AP actor issued for
this account`), profile-page Follow is local-users-only, and nothing displays
or counts inbound followers. Full matrix, root causes, and evidence:
`/tmp/follow-pipeline-report.md` (the diagnosis this change builds on, cited
below as "the diagnosis"). The owner's decision: **Option A as Phase 0/1
(unblock the pipes) then Option B (unified `FollowService` + merged read
model); Option C rejected** (its asymmetry contradicts "one account, one
person" and would strand Mastodon users from the AP surfaces we just fixed).

## What Changes

- **Phase 0 — proxy + actor surface repair (kills both owner-reported bugs,
  shippable as an early hotfix slice):**
  - `deploy/Caddyfile`: route **all methods** on `/@*` and `/inbox` to the
    backend; keep content negotiation (SPA fallback) for **GET only**. Must
    land on **both** `bytescape.social` and `test.bytescape.social` (live site
    currently has `AP_ACTORS_ENABLED` unset — see Owner-Reviewable Defaults).
  - Actor doc gains `endpoints.sharedInbox`, explicit
    `manuallyApprovesFollowers: false`; collections route repair follows in
    Phase 1.
- **Phase 1 — serve AP collections + visibility column:**
  - Serve `/{actor}/followers` and `/{actor}/following` as paginated
    `OrderedCollection` + `OrderedCollectionPage` with `first` on **both**
    collections (Mastodon hides both otherwise — mastodon/mastodon#35311).
  - Migration `users.graph_visibility TEXT` (`public|private`, per the
    diagnosis §10.2/§10.3); private mode serves the actor without those URLs
    (or without `first`) so Mastodon renders its native hidden state, omitting
    `totalItems` so counts don't leak.
- **Phase 2 — unblock follow writes (Option B write routing):**
  - `FollowService` with adapters: AT target → `createRecord`; AP target →
    home-REST follow for Mastodon-linked callers, AP `Follow` for minted-actor
    callers; local target → `follows` row. Profile follow accepts
    `handle@host`. Home-REST writes need an instruction-focused **re-link**
    with `write:follows` (and `write:accounts` for visibility PATCH —
    surfaced in Phase 6). `feed_follow_status` wired or deleted; AP posts get
    `is_following` in `enrich_with_follow_status`.
- **Phase 3 — unified graph read + follower management:**
  - Merged read model (`GET /api/profile/{u}/followers|following`): local
    `follows` + inbound `followers` (+ `ap_remote_actors` join) + live Bluesky
    graph + optional home-REST proxy for Mastodon-linked, each row tagged
    `network` + `identity_used`. Followers tab widget (the nav item already
    exists and renders nothing today); counts include inbound followers.
- **Phase 4 — follow requests / locked accounts** (owner default: in scope):
  `users.manually_approves_followers` toggle, `follow_requests` table,
  inbox Follow queues instead of auto-accept, Approve→Accept / Deny→Reject,
  actor doc `manuallyApprovesFollowers` reflects the flag.
- **Phase 5 — notifications:** writers for inbound follow, like/Announce/Note
  reply, local replies/comments (the `notifications` table and read API exist
  but only import writes them today); notification types + filters; a
  Notifications section (the owner explicitly requested: follow-request
  approve/deny, comments, likes, replies) with approve/deny inline.
- **Phase 6 — Mastodon-side visibility parity:** read + display the home
  instance's `hide_collections`; deep link or proxied `PATCH
  update_credentials` after the Phase 2 scope re-link; Bluesky UI-only toggle
  with disclosed caveat ("public on the AT Protocol network").
- **One-per-network connection rule** already spec'd in
  `settings-account-ia` (`account/connections`) — referenced, not duplicated.

## Owner-Reviewable Defaults

Each is encoded as a default in the specs/design/tasks; the owner may
override any in review.

1. **Enable `AP_ACTORS_ENABLED` on live `bytescape.social` as part of Phase 0**
   — **DEFAULT: YES.** The fediverse surface is the product; the live site's
   actor surface is currently off entirely. (Diagnosis §12 risk + open Q1.)
2. **Single visibility toggle** — **DEFAULT: single `users.graph_visibility`
   enum** (`public|private`), not separate followers/following columns. (Q2.)
3. **Follower lists public by default** for Bytescape AP actors, matching
   Bluesky norms, changeable via the setting — **DEFAULT: public.** (Q3.)
4. **M-linked accounts: merged read model with home-instance proxy for writes
   after scope re-link** — **DEFAULT: proxy**, with an instruction-focused
   re-link prompt (`write:follows`, `write:accounts`). (Q4.)
5. **Locked accounts ship as Phase 4 per-user toggle** — **DEFAULT: in
   scope.** Bluesky/AT side has no protocol support → request handling is
   UI-only on our ingest, disclosed. (Q5.)

## Capabilities

### New Capabilities

- `follow-visibility`: the `graph_visibility` preference and its per-network
  enforcement matrix (Bytescape AP serve/hide, Mastodon surfaced-or-proxied,
  Bluesky UI-only with caveat).
- `graph-service`: unified follow write routing (per-network adapters) and the
  merged graph read model (followers/following lists, counts, `network` +
  `identity_used` provenance).
- `notifications`: follow/like/reply/comment notification events, the
  Notifications surface, and follow-request approve/deny actions.

### Modified Capabilities

- `identity`: extends the dual-protocol account with the cross-protocol
  follow/identity unification semantics (M-linked write path, one-person
  graph convergence) and the locked-account state.
- `actors`: AP actor surface repair — collection serving, `endpoints.sharedInbox`,
  `manuallyApprovesFollowers` flag, and the visibility-driven collection
  rendering.
- `follows`: extends beyond feed population to follow writes (any network
  target from any surface) and follow-request/approval semantics.

## Impact

- **Deploy/config:** `deploy/Caddyfile` on **both** hosts (Phase 0 is
  config-first; live site also flips `AP_ACTORS_ENABLED` per default #1).
- **Backend (bytescape-server):** new `FollowService` module + adapters
  (`oauth/bluesky.rs` createRecord path reused; `oauth/mastodon.rs` gains
  `POST /api/v1/accounts/:id/follow|unfollow` + `hide_collections` read/PATCH;
  `ap/bridge.rs` minted-actor path reused); migrations
  (`users.graph_visibility`, `users.manually_approves_followers`,
  `follow_requests`); `ap/actor.rs` doc fields; `ap/mod.rs` collection routes;
  `ap/inbox.rs` follow-request queue + notification writers;
  `api/profile.rs` merged followers/following + remote-handle follow;
  `api/feed/mod.rs` `feed_follow_status` routing + `is_following` for AP posts;
  `api/notifications.rs` filters/actions.
- **Frontend (apps/web):** Followers tab widget (exists as a nav item with no
  widget today), network-aware follow buttons on profile pages
  (`ProfileScreen.tsx` currently local-only), Notifications section (the
  existing 60s poll in `App.tsx` only badges Events), follow-request
  approve/deny UI, graph-visibility setting (surface placement: Settings →
  Moderation & content owns preferences per `settings-account-ia`; the
  visibility toggle lives there), re-link prompt for Mastodon-linked accounts.
- **Data:** `users.graph_visibility` (default `public`), `users.manually_approves_followers`
  (default `false`), `follow_requests` table; no AT/PDS writes for settings.
- **Docs/coordination:** builds on `/tmp/follow-pipeline-report.md` verbatim
  where cited; references `settings-account-ia` for the one-per-network rule
  and the Settings IA seam; supersedes nothing.

# Design — identity-graph-unification

## Context

See proposal.md — Why. The complete diagnosis (`/tmp/follow-pipeline-report.md`,
read-only, 2026-11-15) is the source of truth for every root cause, code anchor,
and prod datum cited here; this design builds on it verbatim where cited.

Current state that shapes the approach (all anchors from the diagnosis):

- **Inbound AP is unreachable at the proxy.** `deploy/Caddyfile:27-36` routes
  `/@*` to the backend only when `Accept` matches `*activity+json*`; Mastodon's
  `ActivityPub::DeliveryWorker` sends `Content-Type: application/activity+json`
  and **no Accept** → every inbound Follow/Accept/Undo POST gets `200 text/html`
  from the SPA. Prod: 0 inbound Follows, 0 `followers` rows. `/inbox` (shared)
  is not in the `@backend` matcher at all.
- **Collections are advertised but never served** (`ap/mod.rs:57-87` has no
  `/@{user}/followers|following` route; `ap/actor.rs:66-95` advertises both
  URLs) → 404 → Mastodon sets `hide_collections` (mastodon/mastodon#35311:
  requires `first` on BOTH collections) → the owner's "chosen not to make this
  information available" string, which is Mastodon's, not ours. Likewise
  "pending approval" is Mastodon waiting for the `Accept` that the swallowed
  inbox POST never triggers — our `ap/inbox.rs:330-393` auto-accepts correctly
  but never receives the Follow.
- **Follow writes are one-and-a-half paths.** B→B works
  (`api/feed/mod.rs:4560-4598` → `oauth/bluesky.rs:1769-1794` createRecord
  `app.bsky.graph.follow`, mirrored as `follows(follow_type='bluesky_import')`).
  AP follows only exist for minted-actor accounts
  (`ap/bridge.rs:691 actor_for_user` errors `no AP actor issued for this
  account` for Mastodon-linked users); `oauth/mastodon.rs` has no
  `/api/v1/accounts/:id/follow` (only `favourite_status`/`unfavourite_status`
  `:359-390`). Profile-page Follow resolves local users only
  (`api/profile.rs:1518-1536`), so remote profiles 404. `feed_follow_status`
  exists (`feed/mod.rs:4778`) but is **not routed** (`routes()` `:498-509`);
  `enrich_with_follow_status` (`:616-687`) skips AP posts; the status handler's
  URL guess mismatches the canonical `users/{user}` form `resolve_handle`
  stores.
- **`followers` table is write-only for display purposes** — read by audience
  expansion (`ap/store.rs:110`), retirement, export; never counted
  (`profile.rs:374-399` counts only local `follows` + linked-Bluesky stats).
  Followers nav item exists in `ProfileScreen.tsx:30` but has no widget case.
- **No follow-request state machine** (no `follow_requests` table, no
  `manuallyApprovesFollowers`, no per-user lock flag); **notifications** table
  + read API exist (`migrations/031_notifications.sql`,
  `api/notifications.rs`) but only import writes them (prod: 0 rows).
- **Scope:** `oauth/mastodon.rs:35` `OAUTH_SCOPE = "read write:favourites"`
  (fallback `read write`) — insufficient for follow (`write:follows`) and
  visibility proxy (`write:accounts`); `read` is broad enough to read the home
  graph and `hide_collections` today.
- **Visibility:** nothing in the code sets or honours a visibility flag today.
  Bluesky follow records are public protocol data (verified unauthenticated
  `listRecords`/`getFollows`).

Existing conventions to reuse: `settings-account-ia` defines the one-per-network
rule (`account/connections`) and the Settings IA seam (Settings → Moderation &
content owns preference surfaces); `identity` spec pins "one account, one
person" and the Mastodon-reuses-home-actor semantics; `actors` spec pins actor
doc shape and retirement; `follows` spec covers feed population (imported
contacts + interests), which this change extends (does not replace).

## Goals / Non-Goals

**Goals:**
- Kill the two owner-reported bugs in Phase 0/1 (proxy + collections) as a
  self-contained, early-shippable slice.
- One `FollowService` write path and one merged graph read model (Option B)
  on top of the working plumbing (Option A).
- Per-network visibility enforcement matrix (diagnosis §10.3) behind one
  setting.
- Follower management + Notifications section (follow-request approve/deny,
  comments, likes, replies) — owner-requested, in scope.

**Non-Goals:**
- Option C (read-through proxy for everything) — rejected by owner.
- Separate followers/following visibility toggles (owner-reviewable default:
  one enum; the alternative `hidden_followers`/`hidden_following` columns are
  an implementation detail if the owner overrides).
- Enforcing Bluesky-side hiding — impossible; disclosed as UI-only.
- Reworking the feed's Following tier or the AT read path (unchanged).
- The one-per-network rule (already spec'd in `settings-account-ia`).

## Decisions

1. **Two-phase architecture: Option A (Phase 0/1) then Option B (Phase 2+).**
   The owner's bugs are proxy/collection bugs, not model bugs — fix them first
   and cheaply; then build the merged graph on working plumbing. Option C
   rejected (asymmetric account shapes, strands Mastodon users from the AP
   surfaces we just fixed).

2. **Phase 0 proxy rule: content negotiation for GET only.** All methods on
   `/@*` and `/inbox` route to the backend; the SPA `try_files` fallback runs
   only for GET with non-AP `Accept`. This is a `deploy/Caddyfile` change
   (versioned in-repo + applied on **both** hosts). Must also land on
   `bytescape.social`, where `AP_ACTORS_ENABLED` is currently unset —
   **DEFAULT: enable it there in Phase 0** (owner-reviewable).

3. **`users.graph_visibility TEXT` single enum (`public|private`), default
   `public`.** Mirrors the `nsfw_pref` pattern from `settings-account-ia`.
   Separate followers/following toggles rejected for v1 (owner-reviewable
   default: single enum). Follower lists **public by default** for Bytescape AP
   actors, matching Bluesky norms (owner-reviewable default).

4. **Visibility enforcement matrix (diagnosis §10.3), verbatim:**
   | Network | Enforced | Disclosure |
   |---|---|---|
   | Bytescape AP actor | Yes — serve/hide paginated collections (`first` on both; no `totalItems` when hidden) | n/a |
   | Mastodon home actor | Yes on the home instance; we surface or proxy | "Managed on `<instance>`" + link |
   | Bluesky | No — impossible | "Your follow list is still public on Bluesky" caveat |
   Mastodon proxy writes need `write:accounts` → **instruction-focused re-link**
   (owner-reviewable default: proxy). Read-back via `verify_credentials` (already
   implemented); never silently diverge — display home value as authoritative.

5. **M-linked write path: home-REST proxy after scope re-link** (owner-reviewable
   default). `oauth/mastodon.rs` gains `POST /api/v1/accounts/:id/follow|unfollow`
   + `PATCH /api/v1/accounts/update_credentials` (`hide_collections`) and
   graph reads (`GET /api/v1/accounts/:id/followers|following`). Re-link requests
   `read write:favourites write:follows write:accounts` (fallback `read write`),
   with the existing `ensure_favourites_scope` pattern extended. Read-only
   mirror + link (Option C-lite) is the fallback if the owner overrides.

6. **`FollowService` with adapters keyed by (caller identity, target network)**
   (Option B). AT target → existing `createRecord` path; AP target →
   `ap/bridge.rs` minted-actor path OR home-REST proxy (per caller); local
   target → `follows` row. Every write records `network` + `identity_used` so
   undo routes back through the same adapter and the merged read model can
   dedupe per target identity.

7. **Merged read model** merges `follows` + `followers` (joined
   `ap_remote_actors` for name/avatar) + live Bluesky graph (`get_viewer_follows`,
   existing 5-min cache) + optional home-REST proxy for M-linked. Each row
   carries `network` + `identity_used`; dedupe by target identity (same person
   on both networks appears once). Profile counts include inbound `followers`.
   Pagination is offset-based per source then merged (schema detail for
   implementation; consistent page size).

8. **Follow requests: `users.manually_approves_followers` (default `false`) +
   `follow_requests` table** (Phase 4, owner default: in scope). Inbox `Follow`
   on a locked account queues instead of auto-accepting; Approve → one
   deterministic `Accept` (existing inbox pattern); Deny → `Reject` (new
   handler). Actor doc `manuallyApprovesFollowers` mirrors the flag. AT-side
   approval is UI-only on our ingest (no protocol support) and disclosed.

9. **Notifications: writers on the existing `notifications` table**
   (`type`, `data` JSONB already there) for inbound Follow, Like/Announce,
   Create-with-`inReplyTo` (AP inbox dispatch), local replies/comments, and AT
   interactions. The Notifications section (owner-requested: follow-request
   approve/deny, comments, likes, replies) filters by type and carries inline
   approve/deny. The current 60s `App.tsx` poll that badges only Events
   extends to the new types. Dedupe federated events by activity id.

10. **`feed_follow_status` is wired or deleted** (no dangling handler):
    route it in `routes()` and fix its URL guess to the canonical actor form, or
    fold it into the merged model. `enrich_with_follow_status` gains the AP
    branch so fediverse posts show `is_following` from the merged model.

## Risks / Trade-offs

- **Phase 0 touches deploy on two hosts** and flips `AP_ACTORS_ENABLED` on
  live (owner default: yes). → Mitigation: it is config-only + a small actor-doc
  addition; shippable as an early hotfix slice independently of Phase 2+;
  revert is a Caddyfile revert and flag flip.
- **Scope re-link is an owner-facing migration prompt** (Phase 2/6 writes need
  `write:follows`/`write:accounts`). → Mitigation: instruction-focused prompt
  ("to follow from your Mastodon account, re-link to grant follow permission");
  reads work today without re-link; never silently fall back to another
  identity.
- **Merged read model perf** (live Bluesky fetch + home-REST proxy per
  request). → Mitigation: reuse the existing 5-min Bluesky cache; cache home
  graph reads similarly; per-source pagination then merge.
- **Dedupe ambiguity** (same human on two networks — we cannot always know).
  → Mitigation: dedupe only when identities are cross-linked (our own users'
  `alsoKnownAs`; otherwise show both rows with network badges).
- **Phase 5 comment/reply detection**: AP `Create` with `inReplyTo` exists in
  ingest but has no notification writer; local `api/feed/comments`
  `create_reply` needs instrumentation. → Mitigation: writers are additive
  (one insert per event) behind the existing table.
- **Bluesky visibility is unenforceable** → Mitigation: mandated caveat copy in
  spec (`follow-visibility`); no UI claim of hiding.

## Migration Plan

1. **Phase 0 (config + minimal code):** Caddyfile on both hosts (all methods
   to backend for `/@*` + `/inbox`; GET-only SPA fallback), `AP_ACTORS_ENABLED=true`
   on live (owner default), actor doc `endpoints.sharedInbox` +
   `manuallyApprovesFollowers:false`. Rollback: revert Caddyfile + flag.
2. **Phase 1 (collections + visibility):** migration
   `users.graph_visibility TEXT NOT NULL DEFAULT 'public'` (CHECK
   `public|private`); collection routes with `first` on both; hidden-mode
   rendering (omit URLs / no `first` / no `totalItems`). Rollback: drop column,
   revert routes.
3. **Phase 2 (writes):** `FollowService` + adapters, home-REST follow/unfollow
   + re-link scope prompt, profile remote-handle follow, `feed_follow_status`
   wiring, AP `is_following`. Rollback: per-adapter feature gate (the AT path
   is unchanged; AP writes revert to minted-only).
4. **Phase 3 (merged read + follower UI):** merged model endpoints + Followers
   widget + counts. Rollback: endpoints removed, old lists unchanged.
5. **Phase 4 (requests/locked):** migration `users.manually_approves_followers`
   + `follow_requests` table; inbox queue + Approve/Deny; actor flag. Rollback:
   drop table/column; inbox returns to auto-accept.
6. **Phase 5 (notifications):** writers + types + Notifications surface.
   Rollback: writers behind insert-only code, removed with the surface.
7. **Phase 6 (Mastodon visibility parity):** read + display `hide_collections`;
   proxied PATCH after re-link; Bluesky caveat copy. Rollback: display-only
   removal; home setting untouched.

## Open Questions

None blocking — the five strategic decisions are encoded as owner-reviewable
defaults in proposal.md ("Owner-Reviewable Defaults") and mirrored in the
specs. If the owner overrides any during review, the affected delta wording is
the only thing that changes (each default is called out at its requirement).
Implementation details not affecting specs: merged-pagination scheme (offset
per source), exact `follow_requests` column shape, and notification `type`
string vocabulary.

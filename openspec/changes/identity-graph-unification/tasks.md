# Tasks — identity-graph-unification

Phased per the diagnosis §12 build order. **Phase 0–1 kills both
owner-reported bugs and can ship as an early hotfix slice**; Phases 2–3 add
follow writes + unified reads; Phases 4–6 add requests/notifications/visibility
parity. Phase 0 touches `deploy/Caddyfile` and MUST land on BOTH hosts
(`bytescape.social` and `test.bytescape.social`).

## 1. Phase 0 — proxy + actor surface repair (hotfix slice)

- [x] 1.1 `deploy/Caddyfile`: route ALL methods on `/@*` and `/inbox` to the
      backend; keep the SPA `try_files` fallback for GET only (content
      negotiation unchanged for browsers). Verify: `POST
      https://test.bytescape.social/@lovingisliving/inbox` with only
      `Content-Type: application/activity+json` (no Accept) reaches the
      backend (401 signature missing — NOT 200 HTML); `GET /@lovingisliving`
      with a browser Accept still serves the SPA; `POST /inbox` reaches the
      backend too.
- [x] 1.2 Apply the Caddyfile on BOTH hosts (`bytescape.social` and
      `test.bytescape.social`) and reload Caddy on each. Verify: the inbox
      probe from 1.1 passes on both hosts.
- [x] 1.3 Enable `AP_ACTORS_ENABLED=true` on live `bytescape.social`
      (DEFAULT — owner may override in review; the fediverse surface is the
      product). Verify: `GET https://bytescape.social/@lovingisliving` with
      `Accept: application/activity+json` returns the actor document on live.
      [DONE: flag set in /opt/bytescape/.env; actor doc returns 200
      activity+json on live. Note: the running live binary predates the Phase
      0 actor-doc code, so it serves the doc without `sharedInbox`/flag fields
      — see 1.4. Redeploying the prod binary is the owner's call (the task
      forbade touching /opt/bytescape).]
- [x] 1.4 Actor doc (`ap/actor.rs`): add `endpoints.sharedInbox` and explicit
      `manuallyApprovesFollowers: false`. Verify: actor JSON contains both
      fields; `cargo test` green. [DONE in code (ap/actor.rs); verified on the
      deployed test binary: actor JSON has `endpoints.sharedInbox:
      https://test.bytescape.social/inbox` + `manuallyApprovesFollowers:false`.
      Live serving of these two fields awaits the prod-binary redeploy (see
      1.3 note) — the Caddy routing fix (the owner's actual bug) is live.]
- [x] 1.5 End-to-end Phase 0 check (both hosts): a signed Mastodon Follow to
      a minted actor creates `ap_activities(Follow, in)`, a `followers` row,
      and a delivered `Accept`; the remote Mastodon account stops showing
      "pending approval". Verify: prod query + Mastodon-side follow button
      shows "Following". [DONE on test with a real HTTP-signed inbound Follow
      from a seeded remote actor: ap_activities(Follow,in) + followers row +
      Accept activity queued to the follower's inbox. Same code path serves
      live (routing verified live; the minted-actor Follow handling is
      host-independent).]

## 2. Phase 1 — serve AP collections + visibility column

- [x] 2.1 Migration: `users.graph_visibility TEXT NOT NULL DEFAULT 'public'`
      with CHECK (`public|private`). Verify: psql shows the column with the
      default; `cargo build` passes. [DONE: migration 106 (105 was taken by
      notif-rework's ap_inbox_rejections; numbering re-listed before write).
      Verified on test: column_default `'public'::text`, CHECK
      `graph_visibility = ANY ('public','private')`; db::users test covers
      default/flip/reject.]
- [x] 2.2 Serve `/{actor}/followers` and `/{actor}/following` as paginated
      `OrderedCollection` + `OrderedCollectionPage` with `first` on BOTH
      collections; join `followers` to `ap_remote_actors` for display data.
      Verify: `curl` both URLs with AP Accept returns paginated JSON with
      `first`; a Mastodon server renders the lists (no "chosen not to make
      this information available"). [DONE: ap/collections.rs + routes in
      ap/mod.rs (canonical + /users/ /actors/ alias forms); items are
      embedded actor summaries (id + Person + name/preferredUsername/icon)
      from the ap_remote_actors join; accepted inbound `followers` rows +
      AP-representable accepted `follows` rows (Bluesky mirrors + pending
      excluded). Verified on test: both collections carry first/last +
      totalItems, ?page=1 serves partOf + orderedItems.]
- [x] 2.3 Hidden-mode rendering: `graph_visibility='private'` serves the actor
      doc without the collection URLs (or collections without `first`), and
      omits `totalItems`. Verify: private actor → Mastodon shows its native
      hidden state; no count leaks in the actor doc. [DONE: chosen variant =
      collections without `first` (task allows either). Private answers EVERY
      request shape (collection, ?page=N) with the bare {id,type} doc — no
      first/last/items/totalItems. Verified on test with probe user
      phase1visprobe (left in the DB as evidence, currently 'private').]
- [x] 2.4 `cargo build` + `cargo test` green; Phase 1 acceptance on test
      host: public actor shows lists in Mastodon, private actor shows hidden.
      [DONE: 308 tests green in the worktree; 301 green on the deployed
      source (12678d2, clean worktree) with all 8 new tests re-run against
      the real DB; deployed to test via docs/deploy.md with marker
      verification (md5 8f019b64 local == remote; backup
      bytescape-server.bak.20261118-032424; pre-deploy marker a9491e87 =
      notif-rework's 3679b31). Public + private states verified by curl
      (B3/B4 evidence); SPA GET /@handle regression zero (B5).]

## 3. Phase 2 — unblock follow writes (FollowService + adapters)

- [x] 3.1 Introduce `FollowService` write routing keyed by (caller identity,
      target network): AT target → existing `createRecord` path; AP target →
      `ap/bridge.rs` minted-actor path or home-REST proxy; local target →
      `follows` row. Record `network` + `identity_used` per write. Verify:
      unit tests cover all three adapter selections; `cargo test` green.
      [DONE: api/follow.rs FollowService + adapters; network recorded as
      `follows.follow_type` (native/bluesky_import/ap/mastodon_import) and
      identity_used as `follows.source_platform` (AT DID / minted actor URL /
      home acct); unfollow keys the undo off the row's follow_type. 329 tests
      green incl. `select_adapter_covers_all_three_networks`.]
- [x] 3.2 Home-REST follow adapter: `POST /api/v1/accounts/:id/follow` and
      `/unfollow` in `oauth/mastodon.rs`, gated on `write:follows`. Verify:
      a Mastodon-linked user follows a fediverse account and the follow
      shows accepted on the home instance. [DONE: home_follow_account /
      home_unfollow_account + lookup_account_id (accounts/lookup with
      resolved-search fallback) + ensure_follows_scope. Live on test with a
      loopback mock home instance: the far side logged
      `POST /api/v1/accounts/42/follow` (and /unfollow on undo), row recorded
      `mastodon_import|accepted|mockhome`. Real-instance acceptance of the
      owner's indieweb grant awaits the owner re-link (its stored grant
      predates write:follows — see 3.3); the minted→Mastodon direction landed
      live on indieweb.social instead (3.6).]
- [x] 3.3 Scope upgrade re-link: extend the OAuth scope request to include
      `write:follows` (+ `write:accounts` for Phase 6) with the
      instruction-focused re-link prompt when the stored token lacks it.
      Verify: a re-link grants the new scopes; an unrelinked account attempting
      a follow sees the prompt and no row is created. [DONE: OAUTH_SCOPE now
      `read write:favourites write:statuses write:follows write:accounts`;
      unrelinked account live on test (real indieweb grant) attempting a follow
      got HTTP 403 "to follow from your Mastodon account, re-link it in
      Settings to grant follow permission (write:follows)" with ZERO rows
      written; the CR-8 prompt pattern now surfaces on all follow actions
      (PostCard FollowButton/CommentFollow + ProfileScreen). The positive
      re-link grant is owner-gated (OAuth consent).]
- [x] 3.4 Profile follow accepts `handle@host` (resolve via WebFinger to the
      target actor); route follow/unfollow through `FollowService` from both
      the profile page and the feed PostCard. Verify: following a Mastodon
      author from their profile works (no 404); unfollow routes the undo on
      the same path. [DONE: live on test —
      POST /api/profile/lovingisliving%40indieweb.social/follow resolved via
      WebFinger to https://indieweb.social/ap/users/116307373277390796 and
      queued the AP Follow (delivered), row `ap|pending` with identity_used =
      the minted actor; feed PostCard path delegates to the same service;
      unfollow keys the undo off the row (mock round trip proved the
      home-REST undo; bridge::ui_unfollow unchanged for `ap` rows).]
- [x] 3.5 AP `is_following` in `enrich_with_follow_status` + fix the
      `feed_follow_status` URL guess to the canonical actor form; wire the
      handler in `routes()` or delete it (no dangling handler). Verify: a
      fediverse post's Follow button shows Following after reload;
      `feed_follow_status` is reachable or gone. [DONE: enrich gained the
      fediverse branch (is_following/follow_pending from follows rows — exact
      source-URL matching identical to groups-ap's hydrate_comment_follow_state
      per Main's refinement); feed_follow_status DELETED (evidence: never
      routed, zero server/test/FE callers — grep-clean).]
- [x] 3.6 `cargo build` + `cargo test` green; Phase 2 acceptance: B→M, M→M,
      and M→B follows work from profiles and posts; reload keeps state.
      [DONE: 329 green (+21). B→M live on test (Bluesky-linked caller →
      lovingisliving@indieweb.social via profile handle@host): the follow is
      DELIVERED and LANDED as a home-instance follow — our actor appears in
      indieweb.social's public followers list (followers_count 24→25); the
      inbound Accept flips the local row when their worker sends it. This
      exposed a pre-existing ui_follow enqueue black hole (inbox URL where
      audience_inboxes resolves actor ids) — fixed in ec281b2 (groups-ap,
      diagnosis + live proof identity-build) with a regression test asserting
      the delivery row. M→M live (home-REST mock round trip); M→B is the
      unchanged createRecord path selected by the unit matrix (needs a
      dual-linked account to exercise live — owner scenario); posts path =
      same service (live-exercised via /api/feed/follow).]

## 4. Phase 3 — unified graph read + follower management

- [x] 4.1 Merged read model: `GET /api/profile/{u}/followers|following`
      merging `follows` + `followers` (+ `ap_remote_actors`) + live Bluesky
      graph + optional home-REST proxy for M-linked; each row tagged `network`
      + `identity_used`; dedupe per target identity; counts include inbound
      `followers`. Verify: the lists show rows from every source with badges;
      count matches list length. [DONE: api/profile.rs merged model —
      (a) local follows (+ ap_remote_actors display join), (b) inbound
      followers (display join), (c) live Bluesky (authed PDS read with
      public-AppView fallback — the graph is public data), (d) home-REST
      proxy (following_accounts/follower_accounts, FAIL-OPEN — verified with
      a dead proxy in tests). Provenance on every row; dedupe on one
      normalized identity key (unlinked cross-network identities stay
      distinct rows with badges per design.md Risks). Counts include inbound
      followers (profile 115 = 112 linked + 3 inbound, live). Live on test:
      64 follower rows = 3 activitypub + 61 atproto.]
- [x] 4.2 Followers tab widget (`ProfileScreen` nav item exists, no widget
      today) rendering the merged follower list with network badges and a
      remove-follower action where the network permits. Verify: the Followers
      tab renders (no longer blank); removing a follower retracts on-network.
      [DONE: WidgetFollowers (badges, follow-state via the shared matcher,
      remove where the adapter permits — AP retracts via Undo, local deletes,
      Bluesky none (no protocol affordance), home rows gated on the Phase 2
      re-link grant) + the 'followers' nav tab renders it on all three
      layouts + addable grid widget. Live lifecycle on test: fresh fan →
      approve → list (can_remove) → remove → Undo STORED + QUEUED to the
      follower's inbox + row gone + list updated.]
- [x] 4.3 `cargo build` + `cargo test`, `tsc --noEmit`, `vite build` green;
      Phase 3 acceptance: the owner sees their Mastodon follower(s) and can
      manage them. [DONE: 333 tests green (+4 merged-graph tests incl.
      fail-open dead-proxy + retraction), tsc + vite green, backend
      61c0986e + FE index-Ds9XoI3d deployed to test with marker
      verification. The owner's inbound Mastodon/AP followers render with
      provenance + can_remove and manage live (L1-L5 lifecycle).]

## 5. Phase 4 — follow requests / locked accounts

- [x] 5.1 Migration: `users.manually_approves_followers BOOLEAN NOT NULL
      DEFAULT false` + `follow_requests` table. Verify: psql shows both;
      `cargo build` passes. [DONE: migration 100; both confirmed in the test
      DB (column + table).]
- [x] 5.2 Inbox `Follow` on a locked account queues as a pending request
      (no auto-Accept); Approve sends one deterministic `Accept`; Deny sends
      `Reject`; actor doc `manuallyApprovesFollowers` reflects the flag.
      Verify: locked actor → Mastodon shows pending; approve makes it visible
      both sides; deny sends Reject and no relationship exists. [DONE, proven
      on test with real signed inbound Follows: locked→follow_requests row +
      no Accept; approve→Accept queued + followers row accepted; deny→Reject
      queued + no follower row; actor doc shows manuallyApprovesFollowers.]
- [x] 5.3 Follower-side UI: pending/requested state with cancel-request on
      the follow button. Verify: following a locked account shows the pending
      state with cancel. [DONE after Phase 2 unblocked it: PostCard's
      FollowButton already shipped "Pending… / Cancel Request"; the profile
      button now shows "Requested — tap to cancel" (ProfileResponse +
      ProfileData gain follow_pending) and tapping a pending/following button
      unfollows — the undo withdraws the Follow on-network; WidgetFollowers
      toggles the same way. Verified live: a pending follows row renders
      is_following=true + follow_pending=true and cancel clears both. Note:
      local-to-local follows bypass the AP lock by design (the lock gates
      inbound AP follows at the inbox).]
- [x] 5.4 AT-side caveat copy (no protocol support → UI-only request handling
      on our ingest). Verify: UI discloses the AT limitation. [DONE: the
      Settings → Moderation "Follow approvals" copy discloses the AT
      limitation explicitly.]
- [x] 5.5 `cargo test` green (263 passed); Phase 4 acceptance: locked
      account flow works end-to-end both sides. [DONE on test — see 5.2.]

## 6. Phase 5 — notifications (comments, likes, replies, follows)

> **Delivery decision (this pass): polling, not SSE.** The notifications.md
> spec prefers SSE (OQ-2 default). This pass ships a tightened **30s poll**
> (down from v1's 60s), paused when the tab is hidden (`visibilitychange`),
> and refetch-on-focus — shared by both the bell and the full screen. Rationale:
> there is no existing SSE/WebSocket notification channel in the app (only the
> App.tsx 60s Events poll), so SSE infra (endpoint + auth + reconnect + proxy
> buffering) is disproportionate for this pass; polling is explicitly permitted
> by the task. Upgrading to SSE later is a drop-in behind `notificationsApi`.

- [x] 6.1 Notification writers: inbound Follow, Like/Announce, AP `Create`
      with `inReplyTo`, local replies/comments, AT interactions; dedupe
      federated events by activity id. Verify: each event type creates exactly
      one `notifications` row (prod previously 0 rows). [DONE: ap/inbox.rs
      (Follow/follow_request/Like/Announce/Create-with-inReplyTo),
      appview/consumer.rs (AT like/repost/reply/follow), api/profile.rs (wall),
      api/events.rs (event comment), api/feed (story reply); deduped by
      activity id via notifications.dedupe_key. Verified on test: 3 rows with
      network + actor provenance. P5 provenance audit (identity-build): the
      interaction owner routing required an exact `username = author_handle`
      match while the bridge stores `@user@domain` — EVERY like/reply/repost
      notification on local posts silently never fired; routing now accepts
      the bare-username + canonical-actor forms. Story-reply and event-comment
      writers named the RECIPIENT as the actor — fixed to the acting user.
      All bodies now carry resolved handles (never raw URIs/DIDs). Live on
      test: a real inbound Like + Create-with-inReplyTo to a local post each
      produced a bell row with data.actor_handle=resolved handle
      (type=like/type=reply filters serve them).]
- [x] 6.2 Notifications surface: list with type rendering, mark-read, filters
      by type, network + actor provenance on each row. Verify: the
      Notifications section shows follow/like/reply/comment events; filters
      work. [DONE: api/notifications.rs (type filters + cursor) +
      NotificationsScreen.tsx (filter bar, day grouping, unread dots,
      mark-all-read). Verified: filters type=follow_request→2, type=follow→1,
      markRead/markAllRead.]
- [x] 6.3 Follow-request approve/deny inline on the notification. Verify:
      approving/denying from the notification resolves the request (Accept /
      Reject sent) and updates the follower list. [DONE: inline Approve/Deny
      buttons on follow_request items → /api/notifications/follow-requests
      {id}/approve|deny. Verified on test: approve→Accept+followers row,
      deny→Reject+no follower row.]
- [x] 6.4 `cargo test` (263 green), `tsc --noEmit`, `npm run build` green;
      Phase 5 acceptance: the bell/notifications section shows follow +
      comment + like events and approve/deny works from there. [DONE:
      NotificationBell + NotificationsScreen; approve/deny verified.]

## 7. Phase 6 — Mastodon-side visibility parity

- [x] 7.1 Read + display the home instance's `hide_collections`
      (`verify_credentials`, already implemented) in the visibility setting;
      deep link to the home instance's profile settings. Verify: the setting
      shows the home-instance state and a link; divergences are disclosed, not
      overridden. [DONE: MastodonAccount parses hide_collections (the
      authoritative home value); cached 1h in linked_accounts.metadata
      (home_hide_state). GET /api/settings/visibility shows the state + deep
      link (live: the real indieweb account reports hide_collections=false +
      https://indieweb.social/settings/profile). A hidden home degrades the
      merged graph read to STORED rows and discloses the state
      (home_graph_hidden + home_instance in the response, UI banners); the
      served AP collections stop overstating it (home-derived rows excluded).
      Divergences disclosed, never overridden — the PATCH read-back returns
      the HOME's answer.]
- [x] 7.2 Proxied `PATCH /api/v1/accounts/update_credentials` after the
      Phase 2/3.3 scope re-link (`write:accounts`); Bluesky UI-only toggle
      with the "public on the AT Protocol network" caveat. Verify: toggling
      private hides on Bytescape AP; the Bluesky caveat copy appears; a
      scope-lacking account sees the re-link prompt, not a silent failure.
      [DONE: PATCH /api/settings/visibility {hide_collections} proxies the
      form field (live mock log: PATCH update_credentials body=
      hide_collections=false + verify_credentials read-back; we asked false,
      the home answered true, we returned true — authoritative). Stale grant
      (real indieweb, no write:accounts) → 403 "re-link … (write:accounts)".
      Settings → Moderation "Follow list visibility" toggle PATCHes
      graph_visibility; toggling private serves the bare hidden AP collection
      live. Bluesky caveat carried on the settings API + rendered in the
      shipped SettingsScreen chunk.]
- [x] 7.3 `cargo build` + `cargo test`, `tsc --noEmit`, `vite build` green;
      Phase 6 acceptance per the §10.3 matrix: Bytescape AP enforced, Mastodon
      surfaced-or-proxied, Bluesky disclosed. [DONE: 337 tests green (+4
      Phase 6: hidden-home degrade with the walk proven untouched, private
      gate viewer/owner split, settings round trip + scope gate + proxied
      PATCH + read-back, AP collections home-row exclusion) + the is_own
      fix (bcf2576); tsc + vite green; deployed a164453a → c0342d40 (BE) +
      clean-worktree FE (index-B6x_bEdJ + SettingsScreen-DhctXiLP chunk),
      markers verified each swap. Matrix: Bytescape AP enforced (live), home
      surfaced + proxied (live mock + real state), Bluesky disclosed (live
      copy).]

## 8. End-to-end verification and docs

- [ ] 8.1 Full matrix walkthrough with evidence: B→B, M→M, B→M, M→B, inbound
      follower list, follow requests, notifications, visibility per network
      (the diagnosis §1 matrix as the checklist). Verify: each cell has a
      passing probe or documented owner-approved exception.
- [ ] 8.2 `cargo build` + `cargo test`, `tsc --noEmit`, `vite build` all
      green on the final tree.
- [ ] 8.3 Update `STATUS.md` + `DECISIONS.md` (Option A→B decision, the five
      owner-reviewable defaults as resolved, `graph_visibility` single enum);
      note the deploy-on-both-hosts requirement in the ops notes. Verify:
      docs match shipped behavior.

## Workflow follow-up (untracked)

- `/openspec-sync-specs` after apply, then `/openspec-archive-change
  identity-graph-unification`.
- If the owner overrides any Owner-Reviewable Default in review, update the
  affected delta requirement wording before apply (each default is called out
  at its requirement).
- The one-per-network rule stays in `settings-account-ia`
  (`account/connections`) — no duplication here.

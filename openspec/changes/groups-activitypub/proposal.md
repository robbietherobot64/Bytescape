# Groups on the ActivityPub route

## Why

The fediverse ingest (commits b4d1b96…1374abd) already pulls Lemmy/PieFed
`post_view` rows and folds them into `appview_posts`, but the community
identity — the `community {name, actor_id}` carried on every `post_view` — is
thrown away except for a `kw:<name>` tag row. Users cannot browse group
content as groups, cannot follow a group, and the vote counts the fetchers
already receive (`counts {upvotes, downvotes, comments}`) are discarded. This
change makes groups a first-class surface on the AP route: a group registry, a
group post card with a real vote ratio, a Subscriptions feed source, follow
controls, and group search — with group identity kept as the canonical AP
actor id so a later AT "spaces" layer can coexist.

## What Changes

- **Group registry** (`ap_groups`): one row per community actor, populated at
  fetch time from `post_view.community`; `appview_posts.group_actor_id` links
  each post to its group.
- **Vote counts at ingest**: `post_view.counts` (`upvotes`/`downvotes`/
  `comments`) are stored on `appview_posts` and surfaced on the group post
  card as a ratio (upvotes ÷ total) with up/down buttons.
- **Vote buttons = real federated votes**: outbound signed AP `Like`/`Dislike`
  to the post's inbox, reusing the existing `ap::bridge` + `ap::delivery`
  pipeline (POST signing already ships — see design.md D2). Buttons are
  honest: a user's standing vote is read from `ap_activities`; removal is an
  `Undo`.
- **Group subscriptions** (`subscriptions`, `source='ap_group'`,
  `category='groups'`): follow/unfollow endpoints on the group header; the
  "Subscriptions" feed source filters `appview_posts` by subscribed group actor
  ids. Outbound AP `Follow` to the community inbox reuses `ui_follow` —
  already signed and queued (D2). A local-only fallback exists when the
  account has no AP actor yet.
- **Groups feed source** (`groups:<actor_id>` and the aggregate `Groups` tab
  content) in `/api/feed/sources`, plus a `GET /api/groups` directory/search
  endpoint wired into the upper-right global search.
- **Group post card** (`GroupPostCard`): header (group name + instance +
  follow control), body, vote ratio + buttons, reactions, comments (read from
  the existing AP reply rows via `reply_parent`; outbound comment posting is
  the one deferred gap — see D5).

## Non-Goals (this pass)

- No ATProto `space.bytescape.*` groups (owner: AP route for now; the registry
  keys on AP actor id so the AT layer can coexist later).
- No outbound AP `Create{Note}` comment from the group card (deferred; the
  plumbing exists in `bridge.rs`/`delivery.rs` and is documented).
- No backfill of `group_actor_id` for historical rows from `kw:` tags —
  they stay unlinked and simply don't appear in group views (D4).

## Impact

- Affected specs: new `groups`, `group-votes`, `group-subscriptions`,
  `group-search` capabilities.
- Affected code: `bytescape-server/migrations/097_ap_groups.sql`,
  `src/ap/{ingest,public_feed,bridge}.rs`, `src/api/feed/{sources,mod}.rs`,
  `src/api/groups.rs`, `src/db/subscriptions.rs`;
  `apps/web/src/{App.tsx,components/tabs.ts,components/PostCard.tsx,utils/api.ts,styles.css}`,
  new `apps/web/src/components/GroupPostCard.tsx` + `screens/GroupsScreen.tsx`,
  `packages/events-ui/src/{sourceTypes.ts,SourcesPanel.tsx}`.

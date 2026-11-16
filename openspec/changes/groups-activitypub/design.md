# Groups on the ActivityPub route — design decisions

All decisions are recorded as what actually ships. Owner reviews shipped
behavior + this doc.

## D1 — Group registry: `ap_groups` keyed on the canonical AP actor id

`post_view.community {name, actor_id}` is captured at fetch time in
`post_view_to_activity` (`ap/public_feed.rs`) and threaded through the ingest
into a new `ap_groups` table (migration 097):

| column | source |
|---|---|
| `actor_id` TEXT PK | `community.actor_id` (e.g. `https://lemmy.world/c/technology`) |
| `name` | `community.name` (`technology`) |
| `title` | `community.title` when the fetcher sends it, else `name` |
| `instance` | host of `actor_id` (`lemmy.world`) |
| `kind` | `'lemmy'` / `'piefed'` (from the fetcher that ingested it) |
| `nsfw` | `community.nsfw` / `post_view.community` flag when present |
| `description` | `community.description` when present |
| `discovered_at`/`updated_at` | TIMESTAMPTZ |

`appview_posts` gains `group_actor_id TEXT NULL` — set for every post ingested
from a Lemmy/PieFed `post_view`, NULL for Mastodon/Mobilizon/generic posts.
**Decision: no backfill** of historical rows from `kw:` community tags — the
tags were never authoritative (they are lowercased keyword matches, can collide
with real keywords, and carry no actor id). Historical group posts therefore
only appear in group views once re-ingested (the poller re-fetches recent
posts continuously). This is documented as the honest gap rather than a
guessing backfill (D4 in proposal).

## D2 — Votes and follows are FEDERATED, not local-only

Assessment of outbound signed AP POST: **feasible and already built.** The
codebase has a full outbound signed-POST pipeline:

- `ap/http_sig.rs`: draft-cavage rsa-sha256 signing over
  `(request-target) host date digest` — `sign_request` (409–445) covers POST
  bodies via `digest_header` (185–197). The same code path signs the inbox's
  inbound verification, so digest semantics are proven.
- `ap/delivery.rs`: durable `ap_delivery_queue` + worker that POSTs exact
  bytes as `application/activity+json` with the prebuilt `Digest`/`Date`/
  `Host`/`Signature` headers (70–129, 215–252).
- `ap/bridge.rs`: `ui_like`/`ui_unlike`/`ui_follow`/`ui_unfollow` (737–856)
  already construct `Like`/`Follow`/`Undo` activities, store them in
  `ap_activities` (idempotent, exactly-once Undo semantics), and enqueue to
  the resolved audience inboxes.

Therefore the group vote buttons ship **federated**:

- **Upvote** → `bridge::ui_like(post_uri)` (a real AP `Like` to the post's
  author/instance inbox).
- **Downvote** → a new `bridge::ui_dislike(post_uri)` — an AP `Dislike`
  activity (`@context` AS, `type: "Dislike"`, `object: post_uri`), stored and
  delivered through the exact same `store_and_index` + `enqueue_audience`
  path. Mastodon-family servers ignore unknown activity types gracefully
  (the same is true of Lemmy's own `Dislike`), so no fake local state is
  ever presented as federated. The user's standing vote is read back from
  `ap_activities` (most recent non-undone `Like`/`Dislike` by this actor on
  this object).
- **Group follow** → `bridge::ui_follow(user, group_actor_id)` — a signed AP
  `Follow` to the community's inbox; the remote Accept activates the
  `follows` row. `subscriptions` row (`source='ap_group'`) is written in the
  same request so the Subscriptions feed works even before the Accept lands.
  Accounts with no AP actor (not yet minted) fall back to a local-only
  subscription with the honest flag `federated:false` in the API response and
  a tooltip on the UI control ("Follows locally — no ActivityPub identity on
  this account yet").

No local-only vote is ever displayed as if federated: the card's ratio is
always the server's ingested `upvotes/downvotes`, and a user's own vote state
is only shown when `ap_activities` has a standing row.

## D3 — Vote ratio math

`ratio = upvotes / max(1, upvotes + downvotes)` — a plain division, rounded to
2 decimals for display (`0.73`). Zero total votes renders `—` (no ratio),
never `0.00` (which would imply data). Unit-tested (`ratio` helper in
`api/groups.rs`).

## D4 — Subscriptions table

Reuse the existing `subscriptions` table (`user_id, source, source_id, label,
icon, category`) rather than inventing a second table — the constraint "reuse
existing code patterns". `source='ap_group'`, `source_id=<group actor_id>`,
`category='groups'`, `label=<group name>`, `icon='👥'`. `ON CONFLICT
(user_id, source, source_id) DO UPDATE SET enabled=true` gives idempotent
re-follow. The `Subscriptions` feed source resolves the user's enabled
`ap_group` rows and filters `appview_posts.group_actor_id = ANY(...)`.

## D5 — Comments: read-only this pass

Comment threads below a group post reuse the existing AP reply rows
(`appview_posts.reply_parent = post_uri`) and the existing
`GET /api/feed/comments?post_id=<uri>&source=ap` path — extended to answer for
`https://` post ids the same way the `at://` branch already does (one shared
SELECT on `reply_parent`). **Outbound comment posting (`Create{Note}` with
`inReplyTo`) is deferred**: the pipeline exists (`bridge.rs` has
`store_and_index`/`enqueue_audience`; `ingest_note` handles `reply_parent`)
but wiring a composer → activity construction → audience resolution → queue
is real surface area beyond this pass's budget. The UI ships the comment
section read-only with an honest disabled composer + tooltip
("Posting comments to groups is coming soon"), never a fake post. This is the
one named deferred gap.

## D6 — Feed sources

- New source `groups:<actor_id>` in `/api/feed/sources` → posts from one
  group (by `group_actor_id`).
- New aggregate `subscriptions` source → all posts whose `group_actor_id` is
  in the user's `ap_group` subscriptions ("Subscriptions" feed source in the
  spec).
- The Groups screen's tabs ("All groups" / "Subscribed") call these sources
  through the same `feedApi.combined`/`sources` API shape the Feed screen
  uses, so the PostCard rendering path is shared.

## D7 — Search

`GET /api/groups?q=` returns `{actor_id, name, title, instance, kind,
subscriber_hint, post_count}` matching `name`/`title` against `ap_groups`
(ILIKE, trigram index via the existing `pg_trgm` extension). The existing
upper-right global search (`FeedLayout.handleGlobalSearch`) gains a `groups`
mode that calls this endpoint and renders results; clicking one opens the
Groups screen scoped to that group (`groups:<actor_id>` source).

## D8 — Layout conventions

The Groups screen mirrors Feed/Events: tabs up top (`feed-tabstrip`/
`feed-tab` classes), reading column with `GroupPostCard`, right rail
(`sources-column` classes) with a groups directory (by instance / by kind) and
the user's subscribed groups. No new layout framework; all existing classes
from `styles.css` / `packages/events-ui` styles are reused, with a small
`groups-` prefix block added for the new card header and vote controls.

## D9 — Deterministic tests

New unit tests (no DB): `post_view` community extraction
(`public_feed.rs`), `ratio()` (`api/groups.rs`), group search SQL shaping,
subscription category mapping (`db/subscriptions.rs` has an existing test
module — added there). DB-backed tests follow the existing
`ap::testutil::connect_pool` pattern (skip when `DATABASE_URL` unset) and
cover: `ap_groups` upsert at ingest, `group_actor_id` linkage, subscription
follow/unfollow endpoints, Subscriptions feed filtering.

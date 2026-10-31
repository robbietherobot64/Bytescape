# Proposal — add-stories

## Why

Instagram-style stories are the one major social surface Bytescape lacks, and the
Atmosphere has no stories implementation to reuse: a 6-minute firehose census
(154k ops, 60 custom collections) found zero story records and one protocol-native
ephemeral type (`app.bsky.actor.status`, ~50k updates/day). Whoever defines the
story record first defines the convention. Cold start is the hard part — most
people on the Atmosphere are not posting stories — so the design must be honest
(no permanent posts dressed up as stories) and keep the rail alive with genuinely
ephemeral content (the status ring) while real stories grow.

## What Changes

- New custom lexicon `com.bytescape.story`: flat record — `createdAt`,
  `expiresAt` (nullable), optional `text`, media blob refs — written to the
  author's PDS (Exchange precedent).
- Flexible lifetimes at composition: 24h / 7d / Never. Deadline stories are
  hidden by read filter past expiry AND auto-deleted from the repo by a
  background job; Never stories persist (highlights).
- AppView ingestion: one new firehose consumer arm per collection
  (`com.bytescape.story`, `app.bsky.actor.status`) into flat derived tables
  (`appview_stories`, `appview_status`) mirroring `appview_posts` conventions —
  sortable, parseable, indexed columns; no speculative adapters for story
  collections that do not exist yet.
- Scope-bound stories rail in the feed column, below the Home/Following/Feeds/
  Hashtags tab row, bound to the active scope, with sub-chips (All · People ·
  Live) and a full-screen story viewer.
- **BREAKING (UX):** nothing removed — the rail is additive chrome above the feed
  content. (Coordination note: the pending `feed-refocus` change reshapes the
  same column; the rail placement is defined here and must be reconciled at
  apply time.)
- Composer: camera-first story creation with lifetime picker and optional
  "also post to feed" is **out of scope** (stories are stories; posts are posts).
- Global Stories explorer: sort by recency/author, filter by person and status
  (active/expired), see own stories — the flexible sorting surface.

## Decision points — require confirmation before apply

1. **Expiry deletion is real**: deadline-expired story records are deleted from
   the user's PDS repo by our background job (user granted us write access).
   Relays may have journaled expired records; we disclose this, we do not
   promise Snapchat-grade ephemerality. Confirm auto-delete is acceptable vs
   hide-only.
2. **Presence ring scope**: which statuses the rail shows — followed users only
   (recommended) vs all active statuses.
3. **Viewer reactions**: tap-through response affordance in v1 — none
   (recommended, smallest) vs quick emoji reaction sent as a like/reply. Chat
   replies are already covered by FR-19 chat.

## Capabilities

### New Capabilities

- `stories/records` — what a story is: `com.bytescape.story` schema, PDS
  storage, lifetime semantics (24h/7d/Never), portability.
- `stories/ingestion` — how stories enter and leave the index: firehose consumer
  arms, flat derived tables, expiry enforcement (read filter + repo deletion).
- `stories/surface` — the user-facing surfaces: scope-bound rail, sub-chips,
  composer, full-screen viewer, presence status ring.
- `stories/explorer` — the global sorting/filtering surface over stories.

### Modified Capabilities

None. The feed screen composition changes are owned by the pending
`feed-refocus` change; reconciliation happens at apply time.

## Impact

- **Server:** `com.bytescape.story` lexicon; consumer dispatch arms;
  `appview_stories` + `appview_status` tables + migrations; stories read APIs
  (scoped + explorer); expiry deletion job. The consumer's per-collection
  dispatch makes the new arms small and isolated.
- **Frontend:** stories rail component, viewer, composer, explorer screen,
  routing. No changes to existing feed rendering.
- **Cold start:** day-one rail population = status ring (real, ephemeral,
  ~50k/day) + real stories as they appear; empty states invite creation and
  friend invites. No synthetic content — posts are never presented as stories.
- **Data/parse discipline:** every sortable key is a flat indexed column;
  media uses the same blob-ref shape `extract_embeds` already parses; timestamps
  RFC 3339. No JSONB-only query paths.

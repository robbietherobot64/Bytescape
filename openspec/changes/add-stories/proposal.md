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
  author's PDS (Exchange precedent). For cross-protocol fidelity with
  Pixelfed's ActivityPub Story vocabulary (PAE-06 / upcoming FEP): optional
  per-item `duration` and `canReact`/`canReply` flags (default true); a
  documented bidirectional mapping keeps a future AP adapter mechanical.
- Flexible lifetimes at composition with **no mandatory expiry window**:
  presets (24h / 7d), "Until date…" (any end date — a flyer can live until
  the show), an optional scheduled start (hidden until go-live), and Never;
  plus **pin-to-front** so long-lived stories don't sink behind newer ones.
  Deadline expiry is a **transition, not destruction**: the story leaves every
  social surface and becomes a **private Vault archive item** — reshareable
  later. Only explicit user deletion destroys content. Never-stories persist
  as highlights.
- Private-after-expiry is real, not cosmetic: on expiry the public record is
  removed from the PDS (a hidden record is still publicly listable) and the
  content is preserved in app-controlled private storage, served owner-only.
  Atproto Spaces (permissioned data) is the protocol-native future home for
  this model and is tracked as an experiment, not a v1 dependency.
- Story interactions are full-featured, like regular posts: **emoji reactions,
  reshare, comments** — same mechanisms, targeted at the story record.
- AppView ingestion: one new firehose consumer arm per collection
  (`com.bytescape.story`, `app.bsky.actor.status`) into flat derived tables
  (`appview_stories`, `appview_status`) mirroring `appview_posts` conventions —
  sortable, parseable, indexed columns; interaction ops (reaction, repost,
  reply) targeting story URIs are indexed and counted like post interactions.
  No speculative adapters for story collections that do not exist yet.
- Scope-bound stories rail in the feed column, below the Home/Following/Feeds/
  Hashtags tab row, with a full-screen story viewer carrying the full
  interaction bar. Kind filtering (Media / Text / Both) lives in the Stories
  explorer — the rail itself has one unified card format, no sub-chips.
- Presence ring is replaced by **statuses-as-stories**: active
  `app.bsky.actor.status` records render as plain-text story cards in the same
  rail and viewer as media stories (followed users only — never the whole
  network, never interest-sourced). A minimal **text-mode composer** ("set
  status": prompt chips like "Listening to…", duration 1h/4h/24h) writes the
  native status record — visible on Bluesky profiles too, and any status set
  in other apps appears here as a card. **Rich status cards**: backgrounds
  (color presets, image presets, uploaded images) and music embedding —
  SoundCloud/Bandcamp links become an inline player here and ride the record's
  official `embed` field so other apps show the link card. **Posting a media
  story also mirrors its caption into a status** (24h, default phrase when
  caption-less) for cross-app visibility; the mirror is suppressed in our rail
  when an identical-text active story exists. Text cards carry the full
  interaction bar like every card.
- **BREAKING (UX):** nothing removed — the rail is additive chrome above the feed
  content. (Coordination note: the pending `feed-refocus` change reshapes the
  same column; the rail placement is reconciled at apply time.)
- Global Stories explorer: sort by recency/author, filter by person and kind;
  own-stories view covers active, Never, and archived (expired) stories with
  reshare-from-archive.
- Out of scope: "also post to feed" from the composer; topic-scoped story rails
  (topic tagging deferred); ranking/engagement surfaces.

## Resolved decision points (2026-11-01)

1. **Expiry = archive to private Vault, not erase.** Expired stories stop
   showing on timelines but remain owner-viewable in the Vault and reshareable
   later. User-initiated deletion is real deletion (record + archive copy).
   The "timed public data that expires to private" Vault is the designated test
   case for Atproto Spaces once it is usable; until then app-controlled storage
   provides the privacy guarantee.
2. **Status visibility: followed users only** — statuses appear as text story
   cards for people you follow (and matched friends), never the whole network,
   never interest-sourced.
3. **Story interactions: full post parity** — emoji reactions, reshare,
   comment.
4. **Statuses are stories (2026-11-01):** statuses render as plain-text story
   cards in the rail/viewer (replacing the presence-ring concept); text-mode
   composer writes `app.bsky.actor.status` (1h/4h/24h, self-replacing);
   media-story captions mirror into statuses for cross-app visibility with
   same-text dedupe in our own rail. Full interaction parity on text cards.
5. **Rich status cards (2026-11-01):** status cards support background
   selection (color presets, image presets, uploaded images) and music
   embedding/linking (SoundCloud/Bandcamp). Music links travel in the official
   `embed` field (portable); backgrounds are Bytescape-side presentation
   (app-controlled, profile-customization precedent).
6. **Flexible lifetimes (2026-11-01):** no mandatory 24h expiry — presets,
   "Until date…", optional scheduled start, and Never, plus pin-to-front. A
   show flyer can live until the show and lead the ring; lifetime is the
   author's call, not Instagram policy.

## Capabilities

### New Capabilities

- `stories/records` — what a story is: `com.bytescape.story` schema, PDS
  storage, lifetime semantics (24h/7d/Never), portability.
- `stories/ingestion` — how stories enter and leave the index: firehose consumer
  arms, flat derived tables, interaction indexing, expiry transition.
- `stories/surface` — the user-facing surfaces: scope-bound rail, composer
  (media + text modes), full-screen viewer over one unified card format with
  full interactions, status text cards.
- `stories/explorer` — the global sorting/filtering surface over stories.
- `stories/archive` — the expiry-to-private model: Vault archive items,
  owner-only visibility, reshare-from-archive, real deletion.

### Modified Capabilities

None. (No synced main specs exist; the Vault screen gains a stories section
under `stories/archive`'s contract. Feed composition changes are owned by the
pending `feed-refocus` change; reconciliation happens at apply time.)

## Impact

- **Server:** `com.bytescape.story` lexicon; consumer dispatch arms (stories,
  statuses, interaction subjects); `appview_stories` + `appview_status` tables;
  stories read APIs (scoped + explorer + archive); expiry-archive job (media
  copy + record deletion); interaction count plumbing reusing existing
  reaction/repost/reply machinery.
- **Frontend:** stories rail, viewer with interaction bar (reactions, comments,
  reshare), composer, explorer screen, Vault stories archive section.
- **Cold start:** day-one rail population = status ring (real, ephemeral,
  ~50k/day, followed-only) + real stories as they appear; empty states invite
  creation and friend invites. No synthetic content — posts are never presented
  as stories.
- **Privacy:** post-expiry content is unreachable from public endpoints; media
  copy lives in app-controlled storage until the user reshares or deletes.
  Disclosure copy stays honest: active stories are public network records.
- **Data/parse discipline:** every sortable key is a flat indexed column; media
  uses the same blob-ref shape `extract_embeds` already parses; timestamps RFC
  3339. No JSONB-only query paths.

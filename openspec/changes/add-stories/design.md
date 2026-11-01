# Design — add-stories

## Context

The AppView consumer (`bytescape-server/src/appview/consumer.rs`) dispatches
firehose commit ops per collection path (`app.bsky.feed.post/`, `like/`,
`repost/`) and indexes into flat Postgres tables (`appview_posts` with flat
indexed columns + `embeds`/`labels` JSONB for payload blobs). Custom records in
authors' PDSes are already an established pattern here (Exchange:
`com.bytescape.exchange.listing` + derived index per
`wiki/design/screens/exchange.md`). Writes to user repos go through the user's
OAuth authorization (`AtProtoClient::apply_writes`, AD-08); refresh-token infra
exists. See proposal.md — Why for the ecosystem survey (firehose census) and
the cold-start reasoning.

## Goals / Non-Goals

**Goals:**
- Story and status records parse and sort entirely from flat columns; every
  sortable key (author, created_at, expires_at) is an indexed column.
- One new consumer dispatch arm per collection; no new frameworks, no
  speculative format layering.
- Expiry is enforced twice: hidden at read time (the guarantee) and
  transitioned into the private archive with the public record deleted (the
  hygiene).
- The rail is honest: only real stories and real statuses; the empty state is a
  design surface, never substitute content.

**Non-Goals:**
- Topic-tagging stories or topic-scoped rails (cut for simplicity; future work).
- Adapters for foreign story collections (none exist today).
- Story insights/analytics (view counts for authors beyond basic counts).
- "Also post to feed" cross-posting from the composer.
- Snapshotted/global story feeds, ranking algorithms, or engagement surfaces.

## Decisions

1. **Record schema is flat with standard blob refs.** `com.bytescape.story` =
   `createdAt`, `expiresAt` (nullable), `text?`, `items[1..6]` with blobs in the
   standard AT Protocol blob shape. *Why:* the consumer's blob extraction
   (`extract_embeds`-style ref parsing) applies unchanged; flat records are
   trivially parseable by any future adopter — we are publishing a convention.
   *Alternative:* nested media objects mirroring embed variants — rejected:
   parse surface grows for zero capability.

2. **Derived tables mirror `appview_posts` conventions.** `appview_stories`:
   `uri` PK, `cid`, `author_did`, `created_at`, `expires_at` (nullable),
   `text`, `media` JSONB (blob list payload only — never a sort key),
   indexes on `(author_did, created_at DESC)` and a partial index on active
   stories. `appview_status`: `author_did` PK (`literal:self` upsert), `status`,
   `expires_at` (computed `created_at + duration_minutes` at ingest), `updated_at`.
   *Why:* sorting/parsing = plain SQL over flat columns, per the "cleanly
   integrated, easily sorted" requirement. *Alternative:* JSONB-first storage —
   rejected: sorting would require client-side or expression-index parsing.

3. **Status expiry is computed at ingest.** `app.bsky.actor.status` carries
   `durationMinutes`, not a timestamp; the index stores `expires_at =
   created_at + duration_minutes`. A missing `durationMinutes` is treated as
   active for 24h (records are self-keyed and overwritten; staleness is bounded).
   Status cards filter on the computed column like stories.

4. **Catch-up via bounded repo listing.** On rail load, for followed authors the
   index lacks active stories for, resolve `com.atproto.repo.listRecords` per
   author (bounded to circle size, short-TTL cached) and upsert. *Why:* the
   firehose is not a history API; new users must see friends' stories regardless
   of index coverage. *Alternative:* network-wide backfill scans — infeasible
   and unnecessary.

5. **Expiry is a transition to private; hiding is the guarantee; deletion is
   explicit.** A background job (existing `spawn_*` pattern) transitions
   expired-deadline stories: copy media to app-controlled private storage →
   persist owner-only archive item → `com.atproto.repo.deleteRecord` the public
   record where we hold write authorization → mark the index row archived.
   Failures retry with backoff; read-time expiry filtering runs on every social
   query regardless. Explicit user deletion destroys record + archive copy.
   *Why this shape:* a story record left in a PDS is publicly listable —
   "hidden" records are not private; real post-expiry privacy requires the
   record to leave the public repo. Keeping only the app-side copy keeps the
   private-content boundary in one place (design decision 10).
   *Alternatives:* keep record + app-level hiding — rejected: `listRecords`
   leaks content. Encrypt blobs — rejected: key management complexity for no
   user value at this stage.

6. **Rail is circle-based and constant across tabs (v1).** Placement is fixed
   chrome below the tab row; content = followed + matched users' stories and
   status cards; status cards are **followed-users-only**. *Why:* topic-tagging
   was cut; binding a rail to topic tabs without topic data would fake
   scoping. The explorer carries filtering flexibility. *Note:* the pending
   `feed-refocus` change reshapes this column — rail placement is reconciled
   at apply time.

7. **Media rendering reuses existing post media paths.** Story items use the
   same blob/CDN resolution as `PostCard` media (incl. HLS for video) inside the
   full-screen viewer. No new media pipeline.

8. **Interactions reuse post machinery via strongRefs.** Emoji reactions
   (`db/reactions.rs` machinery), reshare (`app.bsky.feed.repost` with
   `subject` = story strongRef), and comments (reply posts with parent = story
   strongRef) target the story record; the consumer counts them onto
   `appview_stories` like post counts. The feed renders a reshared story as a
   story-preview card linking to the viewer. *Why:* post parity with zero new
   interaction formats — anything that speaks strongRefs can interact.
   *Alternative:* story-specific reaction records — rejected: fragments
   interaction semantics and needs its own API surface.

9. **Comments on expired stories.** When a story expires, commenters' reply
   posts remain their own public records (we cannot delete other authors'
   posts); the archive snapshot preserves counts and thread refs. The viewer
   stops serving the story; the replies remain ordinary posts on the network.
   Disclosed limitation, not solvable within the current protocol.

10. **One private-content boundary, Spaces-ready.** Archive content access goes
    through a single storage/access path (app-controlled storage + owner auth).
    Atproto Spaces (permissioned data, alpha) is the protocol-native future
    backend for exactly this "timed public → private" model; swapping the
    backend must not change user-visible behavior. A Spaces experiment task
    (untracked, experimental) prototypes the swap when Spaces is usable.

11. **Statuses are text story cards; the presence ring is dropped.** Statuses
    render inside the story rail/viewer as full-bleed text cards (one unified
    card format); the text-mode composer writes `app.bsky.actor.status`
    directly (1h/4h/24h, self-keyed — a new status replaces the old). Media
    stories mirror their caption into a status for cross-app visibility, and
    same-text status cards are suppressed in our own rail (dedupe).
    *Why:* the ring concept (badge + hover preview + separate status card)
    would have shipped two visual languages in one strip and hover-only
    affordances that die on mobile; the viewer already handles tap-through.
    *Trade-off:* losing glanceable multi-status previews — accepted, the rail
    covers the circle with one tap per group. *Bonus:* because the record is
    the official `app.bsky.actor.status`, statuses set in the Bluesky client
    become text cards here for free, and statuses set here appear on Bluesky
    profiles — the ecosystem loop closes without an adapter.

12. **Status card richness: music travels, background stays home.** Music
    links (SoundCloud/Bandcamp) go in the official `app.bsky.actor.status`
    `embed` field (an external link card) — portable across apps and reusing
    the existing profile music-embed machinery (Bandcamp/SoundCloud/Spotify
    detection) for inline playback. Backgrounds (color presets, image presets,
    uploads) are Bytescape-side presentation stored app-side per author
    (profile-customization precedent: `users.*` JSONB), overwritten with each
    status publish. *Why:* the official record has no room for presentation,
    and stuffing custom fields into a foreign record is a compat trap.
    *Disclosed loss:* backgrounds don't export; other apps show text + link
    card. *Alternative considered:* companion record for presentation —
    rejected as overkill until cross-app backgrounds are actually needed.

13. **Flexible lifetimes; no mandatory expiry window.** Stories carry
    `activeFrom` (optional scheduled start) and `expiresAt` (nullable end);
    the composer offers presets (24h / 7d), "Until date…", an optional
    scheduled start, and Never — plus a `pinned` flag that keeps a story at
    the front of its group. *Why:* the tool bends to real uses (a show flyer
    lives until the show, a photo lives a day) — a mandatory 24h is Instagram
    policy, not a property of stories. *Trade-off:* long-lived "stories" blur
    into posts — accepted deliberately: lifetime is the author's call.
    *Compat:* `activeFrom` maps to ActivityPub `startTime`; `pinned` is
    presentation-only (adapter ignores it outbound).

## Cross-protocol compatibility (Pixelfed / ActivityPub)

Pixelfed is the reference stories implementation on the fediverse: stories
federate as `Add` activities carrying a `Story` object (PAE-06; a FEP for
Ephemeral Stories is in preparation and is the future target). We are not
implementing ActivityPub, but the story record is designed so a future adapter
layer maps both directions without schema change. The mapping (verified against
`pixelfed/pixelfed` dev sources — `StoryValidator`, `CreateStory`, `StoryExpire`):

| Semantic | Pixelfed AP `Story` | `com.bytescape.story` | Notes |
|---|---|---|---|
| Author | `attributedTo` | repo DID | adapter maps DID ↔ actor URI |
| Created | `published` | `createdAt` | direct |
| Scheduled start | `startTime` | `activeFrom` (optional) | direct |
| Expiry | `expiresAt` (required) | `expiresAt` nullable | Never-stories excluded from federation or mapped per documented policy — never a fake expiry |
| Pin ordering | absent | `pinned` (optional) | presentation-only; adapter ignores outbound |
| Item display length | `duration` (1–300s) | `items[].duration` (optional) | added for fidelity |
| Interaction flags | `can_react`, `can_reply` | `canReact`, `canReply` (optional, default true) | added for fidelity |
| Media | one `attachment` per record | `items[1..6]` | outbound: N Story objects; inbound: attachments grouped into one record |
| Reactions | `StoryReaction` (federated) | emoji reactions via strongRef | semantics match |
| Replies | federated story replies | reply posts, story parent | semantics match |
| Reshare | absent | repost strongRef | our superset; adapter ignores outbound |
| Audience | `to: followers` + bear-cap fetch URLs | active records are public | adapter sets audience; bear-cap equivalent is adapter-side |

Expiry semantics align in direction: Pixelfed deactivates the story, rotates
media paths to kill old URLs, and federates a `Delete` (retaining an
`is_archived` copy); our expiry copies media to private storage and deletes the
public record. Both end public access; both keep an owner-side archive.

The adapter itself is out of scope for this change; the record's job is to make
the adapter mechanical when the time comes (and to follow the FEP once
published).

## Risks / Trade-offs

- [Relays journal records; "expired" is not erasure] → Disclose in UI copy and
  docs; active stories are public network records. Deletion at expiry reduces
  future exposure but cannot recall past copies.
- [Commenters' replies to an expired story remain public posts] → Decision 9:
  unsolvable within the protocol today; the archive snapshot preserves the
  thread refs; disclosed as a limitation.
- [Transition failures accumulate (expired tokens, revoked auth, storage
  errors)] → Read-filter is the guarantee; the transition job logs and retries;
  no partial state serves content publicly; a periodic report lists stuck
  expiries for follow-up.
- [Blob GC ordering: PDS may GC media when the record is deleted] → Copy media
  to private storage **before** `deleteRecord`; verify copy integrity first.
- [Private archive storage grows unbounded] → Archiving is bounded by each
  user's own story volume; permanent deletion exists; retention policy is a
  later knob, not a v1 need.
- [Cold start leaves rails thin] → Status cards supply real day-one content
  (followed-only); honest empty states do friend-invite and first-story nudges;
  no synthetic content, per product decision.
- [`app.bsky.actor.status` is young and may change] → It is an official
  `app.bsky.*` lexicon (least-likely to vanish), and our exposure is one
  consumer arm + one table; a schema change is a contained fix.
- [Circle-wide repo catch-up could stampede PDSes] → Bound per-author listing,
  short-TTL cache, and only for followed/matched authors.
- [feed-refocus column reshuffle] → Reconcile rail placement at apply time;
  specs deliberately describe placement as "below the tab row" without
  hard-coding the surrounding layout.
- [Spaces alpha changes shape before it is usable] → The private-content
  boundary (decision 10) isolates the storage swap; the Spaces work is an
  experiment task, never a v1 dependency.

## Migration Plan

1. Migration 069: `appview_stories` + `appview_status` (additive; no changes to
   existing tables). Registered like 068. Private archive storage is a new
   app-controlled area (upload-store pattern), no table changes to Vault data.
2. Deploy server: consumer arms + read APIs + archive-transition job behind the
   new endpoints; rail absent from UI → zero user impact if rolled back.
3. Deploy frontend: rail, viewer with interactions, composer, explorer entry,
   Vault stories archive section.
4. Rollback: remove frontend entry point; tables/arms are inert without UI.
   Records already written to PDSes are user-owned and portable regardless;
   archive items are deletable by the owner at any time.

## Open Questions

- Story media upload limits (count/size) — reuse post upload limits unless the
  composer needs a distinct cap; decide at implement, does not change specs.
- Whether `durationMinutes`-less statuses should default to 24h or hide
  immediately after session; 24h chosen as working default, tunable.

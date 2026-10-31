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
- Expiry is enforced twice: hidden at read time (the guarantee) and deleted from
  repos opportunistically (the hygiene).
- The rail is honest: only real stories and real statuses; the empty state is a
  design surface, never substitute content.

**Non-Goals:**
- Topic-tagging stories or topic-scoped rails (cut for simplicity; future work).
- Adapters for foreign story collections (none exist today).
- Story reactions/replies (viewer is view-only in v1; chat covers replies).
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
   The presence ring filters on the computed column like stories.

4. **Catch-up via bounded repo listing.** On rail load, for followed authors the
   index lacks active stories for, resolve `com.atproto.repo.listRecords` per
   author (bounded to circle size, short-TTL cached) and upsert. *Why:* the
   firehose is not a history API; new users must see friends' stories regardless
   of index coverage. *Alternative:* network-wide backfill scans — infeasible
   and unnecessary.

5. **Deletion is best-effort; hiding is the guarantee.** A background job
   (existing `spawn_*` pattern in `main.rs`) marks expired-deadline stories and
   issues `com.atproto.repo.deleteRecord` where we hold valid write
   authorization; failures retry with backoff. Read-time expiry filtering runs
   on every query regardless. *Why:* tokens expire and users revoke; the product
   promise (expired stories are not shown) must not depend on deletion success.

6. **Rail is circle-based and constant across tabs (v1).** Placement is fixed
   chrome below the tab row; content = followed + matched users' stories and
   statuses. *Why:* topic-tagging was cut; binding a rail to topic tabs without
   topic data would fake scoping. The explorer carries filtering flexibility.
   *Note:* the pending `feed-refocus` change reshapes this column — rail
   placement is reconciled at apply time, not designed around in advance.

7. **Media rendering reuses existing post media paths.** Story items use the
   same blob/CDN resolution as `PostCard` media (incl. HLS for video) inside the
   full-screen viewer. No new media pipeline.

## Risks / Trade-offs

- [Relays journal records; "expired" is not erasure] → Disclose in UI copy and
  docs; never market as secure ephemerality. Deletion reduces footprint only.
- [Deletion failures accumulate (expired tokens, revoked auth)] → Read-filter is
  the guarantee; the deleter logs and retries; a periodic report lists
  undeletable expiries for follow-up.
- [Cold start leaves rails thin] → Status ring supplies real day-one content;
  honest empty states do friend-invite and first-story nudges; no synthetic
  content, per product decision.
- [`app.bsky.actor.status` is young and may change] → It is an official
  `app.bsky.*` lexicon (least-likely to vanish), and our exposure is one
  consumer arm + one table; a schema change is a contained fix.
- [Circle-wide repo catch-up could stampede PDSes] → Bound per-author listing,
  short-TTL cache, and only for followed/matched authors (≤ 200+ authors worst
  case, listing is cheap per repo).
- [feed-refocus column reshuffle] → Reconcile rail placement at apply time;
  specs deliberately describe placement as "below the tab row" without
  hard-coding the surrounding layout.

## Migration Plan

1. Migration 069: `appview_stories` + `appview_status` (additive; no changes to
   existing tables). Registered like 068.
2. Deploy server: consumer arms + read APIs + deleter job behind the new
   endpoints; rail absent from UI → zero user impact if rolled back.
3. Deploy frontend: rail, viewer, composer, explorer entry.
4. Rollback: remove frontend entry point; tables/arms are inert without UI.
   Records already written to PDSes are user-owned and portable regardless.

## Open Questions

- Story media upload limits (count/size) — reuse post upload limits unless the
  composer needs a distinct cap; decide at implement, does not change specs.
- Whether `durationMinutes`-less statuses should default to 24h or hide
  immediately after session; 24h chosen as working default, tunable.

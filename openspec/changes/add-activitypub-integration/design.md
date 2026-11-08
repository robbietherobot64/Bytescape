# Design — add-activitypub-integration

## Context

See `proposal.md` for motivation and the decision points. The facts that shape this
design:

- **Current identity is AT-only.** Accounts carry a `did` (`did:plc` from Bluesky OAuth, or
  native `did:web`). Sign-in is "Sign in with Bluesky" (OAuth) or email+password. There is
  no AP actor, no WebFinger, no HTTP-signature machinery today (AP tables were dropped by
  migration 053; `posts.ap_object_id` / `find_by_ap_object_id` remain as dormant remnants,
  as does `import_mastodon`'s Note→post parsing at `source:'mastodon'`).
- **Wafrn is the reference** (`wiki/architecture/ap-pivot-plan.md`): both protocols in one
  codebase; one account row carries `remoteId`/inbox/RSA keypair (AP) + `bskyDid` (AT),
  cross-linked via `alsoKnownAs`; the official Bluesky PDS is a sidecar, never
  reimplemented. Phase A here mirrors that account model.
- **Feed reads `appview_posts` only** (`api/feed/*` never reads `pds_indexed_records`). AP
  content must land in `appview_posts` (Mastodon Note), `appview_stories` (Pixelfed Story),
  `appview_did_handle` (AP actor). `appview_posts.uri` is TEXT and already indexes
  `https://` rows for free (`idx_appview_posts_generic_created`); `appview_stories.uri`/
  `author_did` are TEXT and accept `https://`/actor URIs. The hashtag trigger is
  uri-scheme-agnostic. So AP rows fit the existing tables with **no read-path change**.
- **`FeedPost.source` is hardcoded per read site** — `normalize.rs:333` (shared,
  7 call sites) + 5 inline literals in `feed/mod.rs` (`:2290,2456,2654,3131,3222`) all say
  `"bluesky"`. A uri-scheme helper replaces these to emit `mastodon`/`pixelfed`.
- **Known gotchas (from audit)**: `FeedColumn` default platform set hides `source=mastodon`;
  `storyMediaUrl` only builds CID `getBlob` URLs (AP media black-screens without a `url`
  fallback); `run_story_transitions`'s `split_at_uri(strip_prefix("at://"))` silently skips
  `https://` URIs and would wedge the 20-row batch; `author_handle` must be non-NULL or the
  Bluesky handle-resolver starves.

## Goals / Non-Goals

**Goals (Phase A):**
- One dual-protocol account (AT + AP actor, cross-linked via `alsoKnownAs`), non-destructive
  for existing accounts.
- Three sign-in paths (Bluesky / Mastodon / email) → the same account type.
- AP actor issuance: WebFinger, actor docs, per-user RSA keypairs, remote actor resolution.
- Everything behind `AP_ACTORS_ENABLED`; the shipped AT app is the default and unchanged
  when the flag is off.

**Goals (Phase B):**
- AP content (Mastodon `Note`, Pixelfed `Story`) into the existing feed/stories as an
  additive source; follow surface = imported contacts + interest hashtags; `source` +
  provenance rendering; the gotcha fixes above. Behind `AP_INGEST_ENABLED`.

**Non-Goals:**
- Outbound publishing (Phase C), events/classifieds/groups federation (later changes),
  full AP activity parity (Like/Announce/Undo) — all build on this later.
- Replacing the AT surface — AT remains first-class; AP is additive.
- Reimplementing the Bluesky PDS — per Wafrn, the official PDS stays a sidecar.

## Key decisions

### D1. Unified account row (Wafrn), not two accounts
One account carries `ap_actor_id`, `ap_inbox`, `ap_outbox`, `ap_keypair` (AP) alongside the
existing AT `did`. `alsoKnownAs` = `[at://did:...]`. Rejected: separate AP account table
joined by hand (double-identity bug class) and AP-only accounts (breaks the AT surface).
The migration is **additive** — new nullable columns/sidecar table; existing `did`, posts,
follows, stories untouched.

### D2. Actor issuance is additive and flag-gated
WebFinger + actor docs + keypairs are minted only when `AP_ACTORS_ENABLED`. The AT
sign-in/feed/stories code paths are not modified to depend on AP — when the flag is off,
nothing AP is served and the build is behaviorally identical to pre-change. This is the
"bail" seam: disable the flag, and the shipped app is exactly as it was.

### D3. Three sign-in paths converge on one account
Bluesky OAuth (existing, mints AP actor + links `did:plc`), Mastodon OAuth (instance-
agnostic, retains the user's AP actor + mints `did:web`), email+password (mints both).
Link-existing-account guard keys on email / DID / actor so one person never becomes two
accounts. The sign-in UI grows a "Sign in with Mastodon" + email option; with the flag off
it's Bluesky + email as today.

### D4. AP feed rows go in `appview_posts`/`appview_stories`, not a parallel store
The feed reads these tables already; AP rows use `https://` URIs (free recency index,
uri-agnostic hashtag trigger). The only feed change is a **uri-scheme → source** helper
replacing the 6 hardcoded `source:"bluesky"` sites, so AP rows render as
`mastodon`/`pixelfed`. Rejected: a separate AP post table (would fork the feed read path).

### D5. Ingestion = inbox receiver + poller, behind `AP_INGEST_ENABLED`
Owner prefers a real AP inbox (pushed activities) for real-time; a poller backfills
followed accounts' outboxes. Both write through the same Note/Story → `appview_*` mappers.
Inbox needs HTTP-signature verification (RSA crate re-added — it was removed in the AP
subtraction). Feature-gated so it can be disabled without touching the AT feed.

### D6. Follow surface = imported contacts + interest hashtags
Per the owner: imported Mastodon/Pixelfed contacts populate the feed, AND interest
subscriptions (`#cats`) pull cross-protocol `#cats` content (AT + AP) without requiring a
follow. `follows.source_platform` (already in the schema, currently read by zero Rust code)
tags AP follow targets.

## Additive surface (Phase A = 1.1–3.6, Phase B = 4–6)

- **New `ap` module** (server): WebFinger, actor docs, RSA keypairs, remote actor
  resolution, inbox receiver, Note/Story mappers. No edits to the AT consumer's frame
  handling.
- **Migration:** AP actor columns/sidecar table (additive). Reuse `appview_posts` /
  `appview_stories` / `appview_did_handle` for ingested rows (no schema change needed —
  `https://` URIs already fit).
- **Feed change:** one uri-scheme source helper replacing 6 hardcoded `source:"bluesky"`
  sites (`normalize.rs:333`, `mod.rs:2290,2456,2654,3131,3222`) + the co-located
  `author_url` literal; `FeedColumn` default platform set gains `mastodon`/`pixelfed`.
- **Stories change:** media `url` fallback, `https://` handling in transitions, AP actor in
  the rail circle.
- **Flags:** `AP_ACTORS_ENABLED`, `AP_INGEST_ENABLED` (mirroring `APPVIEW_CONSUMER`).

## Non-regression verification

Full test suite green in **both** configurations (flags off = pre-change AT behavior; flags
on = AP additive). The AT feed/stories/sign-in tests must pass unchanged with flags off —
that is the bail guarantee made concrete.

# Tasks — add-activitypub-integration

Phase A (identity + sign-in + actors) is the owner's chosen first deliverable. Phase B
(feed population) follows. Phase C (outbound) is a later change. Every AP surface is
feature-flagged (`AP_ACTORS_ENABLED`, `AP_INGEST_ENABLED`) and additive — non-regression
is a hard requirement.

## Phase A — Identity foundation (FIRST)

### 1. Unified account model
- [x] 1.1 Migration: add AP actor columns to `users` (or a sidecar `ap_actors` table):
  `ap_actor_id` (stable actor URL), `ap_inbox`, `ap_outbox`, `ap_keypair` (RSA), and an
  `also_known_as` list carrying the AT identity. Do NOT touch existing AT `did`/posts/
  follows/stories columns. Verify: `cargo build` passes; existing rows keep their AT data.
- [x] 1.2 `identity` spec: one account resolves as one person across both protocols.
  Verify: unit test that an account with both identities resolves follows/posts to one.
- [x] 1.3 Migration path: existing AT-only accounts gain an AP actor non-destructively
  (behind `AP_ACTORS_ENABLED`). Verify: an upgraded account's `did`, posts, follows,
  stories are unchanged and it additionally has an AP actor.

### 2. Sign-in expansion
- [x] 2.1 Keep "Sign in with Bluesky" working unchanged. Verify: existing OAuth flow
  still lands on the account.
- [x] 2.2 "Sign in with Mastodon" (instance-agnostic OAuth): accept `@user@instance`,
  run OAuth against that server, link the existing AP actor, mint an AT identity. Verify:
  sign in from a test instance lands on a dual-protocol account.
  > **Correction (superseded 2026-11-14 by the identity-realignment):** for Mastodon
  > signups no local AP actor is minted — they act via their home instance's REST API
  > as their existing home actor (see `openspec/specs/signin/spec.md`); the "link the
  > existing AP actor, mint an AT identity" wording above is inverted by that later
  > change. Box left checked: this clause's verify passed as written at the time.
- [x] 2.3 Email + password sign-up mints both an AT identity and an AP actor. Verify:
  email sign-up produces a dual-protocol account.
- [x] 2.4 Link-existing-account guard: same person via two sign-in methods reaches one
  account. Verify: no duplicate account for a matching email/DID/actor.
- [x] 2.5 Flag gating: with `AP_ACTORS_ENABLED` off, the sign-in surface is Bluesky +
  email only (no Mastodon), matching today. Verify: flag off hides Mastodon option.

### 3. AP actor issuance (feature-flagged)
- [x] 3.1 RSA keypair per AP actor (server-side, never exposed). Verify: keypair present
  on actor creation; public key in actor doc.
- [x] 3.2 WebFinger (`/.well-known/webfinger`) resolves `user@domain` → actor `self`.
  Verify: remote lookup returns a JRD with the actor `self` link.
- [x] 3.3 AP actor document (`application/activity+json`): `id`, `inbox`, `outbox`,
  `preferredUsername`, `alsoKnownAs` (contains `at://did:...`), public key. Verify: actor
  `id` dereferences to a valid document.
- [x] 3.4 `alsoKnownAs` cross-link to the AT identity. Verify: actor doc lists the `at://`
  identity.
- [x] 3.5 Remote actor resolution (WebFinger) for `@user@instance` (Mastodon/Pixelfed) —
  needed by Phase B. Verify: resolving a Mastodon handle yields its actor doc (inbox,
  outbox, key).
- [x] 3.6 Flag gating: `AP_ACTORS_ENABLED` off serves no WebFinger/actor endpoints and
  mints no keypairs; AT surface unchanged. Verify: flag off behaves as pre-change build.

## Phase B — AP feed population (SECOND)

### 4. Ingestion (feature-flagged)
- [x] 4.1 AP inbox receiver: accept pushed `Create(Note)` / `Create(Story)` activities.
  Verify: pushed activity indexes a note that appears in the feed.
- [x] 4.2 Poller backfill over followed accounts' outboxes. Verify: poll adds recent
  notes/stories not yet indexed.
- [x] 4.3 Note → `appview_posts` mapper (`source=mastodon`, `https://` uri, non-NULL
  `author_handle` so the Bluesky handle-resolver doesn't starve). Verify: ingested note
  surfaces with `source=mastodon`.
- [x] 4.4 Story → `appview_stories` mapper (`https://` uri, `author_did`=AP actor URI).
  Verify: ingested Pixelfed story appears in the rail.
- [x] 4.5 AP actor → `appview_did_handle` row (for author attribution). Verify: author
  renders with correct remote handle/name.
- [x] 4.6 Flag gating + bail: `AP_INGEST_ENABLED` off leaves the AT feed/stories
  identical; disabling removes AP content without data loss. Verify: flag off = pre-change
  behavior.

### 5. Follow surface
- [x] 5.1 Imported Mastodon/Pixelfed contacts (archive / linked identity) become AP feed
  sources. Verify: archive with Mastodon contacts populates the feed.
- [x] 5.2 Interest hashtags surface AP content (`#cats` → Mastodon/Pixelfed `#cats`),
  cross-protocol with AT. Verify: `#cats` interest pulls both AT and AP content.

### 6. Render + hardening
- [x] 6.1 Feed platform filter includes `mastodon`/`pixelfed` (default set no longer hides
  them). Verify: AP posts visible under default filter.
- [x] 6.2 Provenance chips show AP origin (account + hashtag), distinct from native posts.
- [x] 6.3 Story-media URL fallback for AP media (no CID `getBlob` path). Verify: Pixelfed
  story media renders.
- [x] 6.4 Story transitions handle `https://` URIs (don't wedge the batch). Verify: ≥20
  expired AP stories don't stall transitions.
- [x] 6.5 Handle-resolver non-starvation for AP rows. Verify: AP rows don't block the
  Bluesky handle backfill.

## Cross-cutting
- [x] 7.1 Non-regression suite: AT feed/stories/sign-in tests pass with both flags off AND
  on. Verify: full test suite green in both configurations.
- [x] 7.2 Docs: STATUS/DECISIONS updated; `add-events-standalone-site` Phase 3 note —
  events ride this actor foundation (dual-write AT + AP).

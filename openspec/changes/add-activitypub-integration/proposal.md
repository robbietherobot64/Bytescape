# Proposal — add-activitypub-integration

## Why

Bytescape is currently AT-Protocol-only (Bluesky). But the fediverse is where the
content networks for our four unique sections live (Pixelfed stories, Mobilizon/Gancio
events, Lemmy groups) — and where a large migration audience (Mastodon users, and the
"walled-garden refugees" our vision targets) already exists. Being AT-Protocol-only
means building every content niche ourselves against zero audience.

The pivot decision (2026-11-02, `wiki/architecture/ap-pivot-plan.md`) is that Bytescape
becomes a **dual-protocol platform** — native ActivityPub alongside AT Protocol,
following the Wafrn model (both protocols in one codebase, not a bridge). This change
is the concrete build of that pivot's early phases, scoped to the **feed first**:
ingest ActivityPub content (Mastodon `Note` posts, Pixelfed `Story` objects) into the
existing feed and stories rail, and establish the identity model that makes every
Bytescape account a citizen of both networks.

The owner's constraints (2026-11-08): add ActivityPub **sooner rather than later**, but
**seamlessly and without regressing** the shipped app (which works well). If AP regresses
the app, we bail on it. So every AP surface here is **feature-flagged and additive** — it
can be switched off without changing the existing AT experience.

## What Changes

Phased, in the owner's chosen order (identity foundation first):

- **Phase A — Identity (this change's primary deliverable).** Every Bytescape account
  becomes **both** an ActivityPub actor and an AT Protocol actor, cross-linked via
  `alsoKnownAs` (the Wafrn unified-account model). Sign-in expands from "Sign in with
  Bluesky" to **three paths** — Bluesky (OAuth), Mastodon (OAuth), and email+password
  (native) — all reaching the same account type:
  - *Bluesky sign-in* mints an AP actor cross-linked to their existing `did:plc`.
  - *Mastodon sign-in* reuses the user's existing AP actor and mints an AT identity
    (native `did:web`) so they can also participate on the AT side.
  - *Email/password* (the Facebook-migrator path) mints both an AT identity and an AP
    actor.
  AP actors are issued with WebFinger + actor documents + a per-user RSA keypair (for
  later signed delivery). This is the heaviest and most regression-sensitive surface,
  so it ships behind `AP_ACTORS_ENABLED`.

- **Phase B — AP feed population.** Ingest AP content into the existing feed and stories
  rail as an additive source: Mastodon `Note` posts → `appview_posts`, Pixelfed `Story`
  objects → `appview_stories`. **Follow surface:** (1) imported Mastodon/Pixelfed contacts
  (from the user's archive / linked identity) and (2) **interest hashtags** — a user
  subscribed to `#cats` sees Mastodon `Note`s and Pixelfed posts/stories tagged `#cats`.
  Ingestion uses a real AP **inbox receiver** (owner's preference) backed by a poller,
  behind `AP_INGEST_ENABLED`. Render fixes: `source=mastodon/pixelfed`, provenance chips,
  platform filter, story-media URL, story-transition `https://` handling, handle-resolver
  non-starvation. (Full detail in `design.md` + `feed-ingestion`/`follows` specs.)

- **Phase C — Outbound (later change).** Our users publish posts/stories to the fediverse
  (dual-write), and events/classifieds/groups federation rides the same AP actor
  foundation. Out of scope here.

**Non-regression / bail guarantee:** Phase A and Phase B are gated by `AP_ACTORS_ENABLED`
and `AP_INGEST_ENABLED`. The AT-Protocol surface (feed, stories, sign-in) is untouched by
default; any regression is resolved by disabling the flag. The shipped AT app continues to
work throughout.

## Resolved decision points (2026-11-08)

1. **Identity model: every account = AP + AT actor** (Wafrn unified account, cross-linked
   via `alsoKnownAs`). Not "AT-native, AP read-only" (would deny our users a fediverse
   presence) and not "AT-native, opt-in AP actor" (would cap reach).
2. **Sign-in: three paths** — Bluesky, Mastodon, email+password — all producing the same
   dual-protocol account. Not Bluesky-only.
3. **Follow surface for feed population: imported Mastodon/Pixelfed contacts + interest
   hashtags.** Not contacts-only (interests are a core feed signal the owner wants).
4. **Ingestion model: real AP inbox receiver** (owner preference), backed by a poller for
   backfill — not pure polling.
5. **Ordering: identity (Phase A) first, then feed population (Phase B).** The owner chose
   identity-foundation-first so AP content lands on real actors (cleaner attribution;
   follow-back and outbound are ready when B lands).
6. **Events protocol (cross-ref `add-events-standalone-site`): dual-write both networks**
   (AT `community.lexicon.calendar` + AP `Event`). Events ride this AP actor foundation in
   a later change.

## Capabilities

### New Capabilities

- `identity` — the unified dual-protocol account: one account carries an AT identity
  (`did:plc` / native `did:web`) and an AP actor (`remoteId`, inbox, RSA keypair),
  cross-linked via `alsoKnownAs`. Covers all three sign-up paths.
- `signin` — sign-in expansion: "Sign in with Bluesky", "Sign in with Mastodon" (OAuth),
  and email+password, each producing the same dual-protocol account. Existing Bluesky
  sign-in keeps working unchanged.
- `actors` — AP actor issuance and resolution: WebFinger, actor documents, `alsoKnownAs`
  cross-links, per-user RSA keypairs. Feature-flagged (`AP_ACTORS_ENABLED`).
- `feed-ingestion` — AP content into the feed/stories: inbox receiver + poller pull
  Mastodon `Note` → `appview_posts` and Pixelfed `Story` → `appview_stories`; render
  `source=mastodon/pixelfed` with provenance; feature-flagged (`AP_INGEST_ENABLED`).
- `follows` — how AP sources enter the feed: imported Mastodon/Pixelfed contacts +
  interest hashtags (`#cats` → Mastodon/Pixelfed `#cats` content).

### Modified Capabilities

None. (The AT feed/stories/sign-in surface is untouched by default; AP is additive and
flag-gated.)

## Impact

- **Server:** new AP module (WebFinger, actor docs, RSA keypairs, inbox receiver,
  Note/Story mappers); unified account columns (AP `remoteId`/inbox/keypair + existing AT
  `did`), `alsoKnownAs` cross-link; two feature flags; new migrations for AP actor columns.
  The existing AT consumer/feed read path is unchanged (AP rows land in the same
  `appview_posts`/`appview_stories`/`appview_did_handle` tables the feed already reads).
- **Frontend:** sign-in screen gains "Sign in with Mastodon" + email; feed platform filter
  and provenance chips handle `mastodon`/`pixelfed`; story-media URL fallback for AP media.
- **Regression surface:** contained behind `AP_ACTORS_ENABLED` / `AP_INGEST_ENABLED`; the
  shipped AT app is the default and is unaffected when flags are off.
- **Interop:** our users gain a fediverse identity (Phase A) and the feed shows
  Mastodon/Pixelfed content (Phase B); events/classifieds/groups federation and outbound
  publishing build on this later.

## Out of scope

- Outbound publishing (our users' posts/stories to the fediverse) — Phase C, later change.
- Events/Classifieds/Groups federation — later changes, riding this actor foundation.
- Full AP activity-processing parity (Like/Announce/Undo across the fediverse) — Phase C+.
- Replacing the AT surface — AT remains first-class; AP is additive.

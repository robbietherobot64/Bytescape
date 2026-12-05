---
title: Bytescape MVP Scope + Phase-2 Shelf
created: 2026-10-04
status: active — supersedes PRD §1 "Launch scope" for v1 sequencing
---

# MVP Scope + Phase-2 Shelf

**Precedence:** `VISION.md` (vision) > this document (ship gates) >
`wiki/product/prd.md` (archived reference). Decisions: `DECISIONS.md`.

This document is the scope police. `VISION.md` is the vision (see precedence above);
the PRD remains the archived phase-2 feature reference. **Nothing ships before its
shelf gate below.**
When a feature is requested, check this page first.

**State note (2026-11-19):** the gates below are still the canon, but the shelf
has moved — Events, Chat/DMs, and Stories have shipped (verdicts updated in the
table) and the classifieds listings board is in build. What is live vs in
progress: `wiki/developers/status.md`.

**State note (2026-11-30):** sign-in has widened beyond Bluesky — Mastodon/fediverse
OAuth (`bytescape-server/src/oauth/mastodon.rs`, routes `POST /api/auth/mastodon/start`
+ `/api/auth/mastodon/callback` at `api/oauth.rs:36-37`) and invite-gated email/password
(`api/auth.rs`) are both live (`apps/web/src/screens/LoginScreen.tsx:315-343` FediverseForm).
The dual-protocol pivot (2026-11-02) landed: ActivityPub federation shipped via
`openspec/changes/archive/2026-11-14-add-activitypub-integration`. Groups are now
building on the ActivityPub route (`openspec/changes/groups-activitypub`, active),
not gated solely on Atproto Spaces. The v0 classifieds board is live
(`apps/web/src/screens/ExchangeScreen.tsx`, `api/classifieds.rs`) while
`openspec/changes/add-classifieds` remains active (10/28 tasks open — checkout,
feed typing, federation pending).

## The pitch

**Your corner of the open web: rescue your archive, find your friends, build a
page that's actually yours.**

Media-first: the UI is made of images and videos, with or without accompanying
text. Fun is the growth engine — a profile worth showing is what recruits the
next user (no marketing budget required).

## The demo — front to back (defines the MVP)

1. **Sign up** — Bluesky OAuth, Mastodon/fediverse sign-in
   (`/api/auth/mastodon/start` + callback, `LoginScreen.tsx:315-343`), or
   invite-gated email/password (`api/auth.rs`).
2. **Import** — upload the FB/IG GDPR archive; streamed, painless, progress visible.
3. **Find friends** — imported contacts matched against the network; one-click
   follow. *(Demo seeds: two preloaded Instagram contact lists.)*
4. **Profile populates** — imported posts and media become the page.
5. **Customize** — drag/resize tiles; simple widgets: links, music player
   (Bandcamp/SoundCloud embeds), uploaded/linked GIFs; preset themes.
6. **Feed** — interest picker → automatic hashtag follows → personalized
   media-first feed that works **even when nobody you know has joined**.

If the demo runs front to back on a fresh account in under 10 minutes, the MVP is
done. If a step needs an admin tool, it isn't.

## MVP surface (the only build/finish list)

- Auth: Bluesky OAuth + Mastodon/fediverse sign-in + email/password
  (invite-gated) — evidence: `oauth/mastodon.rs`, `api/oauth.rs:36-37`,
  `api/auth.rs`, `LoginScreen.tsx:315-343`
- Import: Facebook + Instagram archive parsing (existing work: finish, don't expand)
- Friend matching (mutual-archive + handle matching; existing work)
- Profile: tile grid (drag/resize), widget set from step 5, preset themes,
  imported gallery/timeline
- Feed: interest picker, hashtag follows, media-first rendering, per-source filter
- Post composer: **answered — shipped.** `ComposerModal` is mounted at
  `App.tsx:610` and `ProfileFeed.tsx:263` (import `App.tsx:11`); the MVP-scope
  open question is closed.

Everything else is hidden behind "coming soon" tiles at most. Zero build cost.

## Phase-2 shelf — unlock gates (not dates)

Unlock depends on the density each feature needs, not on enthusiasm.

| Feature | Gate | Verdict / notes |
|---|---|---|
| **Circles / groups** | **T1** — originally gated on Atproto Spaces 1.0 | **In build on the ActivityPub route (2026-11-30):** `openspec/changes/groups-activitypub` is active; Groups UI ships (`apps/web/src/screens/GroupsScreen.tsx`, `CommunityScreen.tsx`, nav in `App.tsx`) and backend groups exist (`bytescape-server/src/api/groups.rs:509` cross-posts, fediverse ingest of Lemmy/PieFed per change proposal). Atproto Spaces itself is still alpha (breaking changes, no security review as of 2026-08-20); the `space.bytescape.*` lexicon design in the PRD (FR-20) is **not built** — zero `space.bytescape` hits in `bytescape-server/src` and `apps/web/src`. Bluesky group chats (`chat.bsky.*`) remain an alternate. |
| **Events** | **T1** — index before create | **Shipped (2026-11-08), gate met.** Browse/RSVP to existing `community.lexicon.calendar.event` records from the network (Smoke Signal / atmo.rsvp interop) came first — aggregation solved cold-start — then native creation, comments, and the standalone Events site. |
| **Marketplace** | **T2+** — needs scale + safety work | Trust-economy feature: fraud, scams, payments, disputes. The one feature that can get users hurt. v0, if ever, is a listings board scoped to circles (no payments, no strangers). Likely needs funding/partnership before this is real. **v0 board live, change still active (2026-11-30):** listings screen ships (`apps/web/src/screens/ExchangeScreen.tsx`, lazy-imported `App.tsx:31`, in nav `App.tsx:640`) and backend routes merge in `api/mod.rs` from `api/classifieds.rs`; but `openspec/changes/add-classifieds` still has 10/28 tasks open (checkout, feed typing, publish/delivery, federation, favorites, expiry sweep). The safety gates above stand before it opens to strangers. |
| **Chat / DMs** | T1–T2 | **Shipped.** Bluesky DMs (`chat.bsky.*`) and group chat are live (AD-01d). |
| **Stories, RSS, custom CSS, games directory** | T2+ | **Stories shipped (2026-11-02)** — `com.bytescape.story` records plus `app.bsky.actor.status` text cards. **RSS partially shipped (2026-11-30):** profile-feed generation + subscription/discovery UI are live (`bytescape-server/src/api/rss.rs:272` `rss_feed`, `:97` `is_profile_url`, routes merged in `api/mod.rs`; frontend `rssApi` used in `FeedLayout.tsx:703` and `ImportResults.tsx:92`) — scheduled sync started in prod 2026-12-05 — `start_rss_sync` (`rss_sync.rs`) is now called from `main.rs` (spawned supervised). Preset themes ship with the profile (`readPresetEffectiveValues` in `utils/api.ts:1306`, consumed by `SettingsScreen.tsx:12,68-69` and `WidgetThemeEditor.tsx:3,32`); the custom CSS editor has no UI and the games directory has no implementation (no game feature code under `apps/`; only an internal demo at `homepage/source/src/game/`) — both remain on the shelf. Shiny. Follow retention, never lead it. |

## Definition of done

- Demo runs front to back, fresh account, <10 min, no admin tools.
- Performance bar: feed interactive in <2s; import progress always visible.
- 10 people who are not you complete the demo unprompted.

## Success ladder (what "not a waste" means)

- **L0 — mission:** data liberation + friend reconnection actually works. This is
  success independent of user counts (stated goal, 2026-10-04).
- **L1 — ~100** non-friend users, weekly actives among them.
- **L2 — ~1,000+:** the Pixelfed-shaped trajectory (relatable hero product,
  compounding visibility via shareable profile pages and SEO). Contributor
  inbound is the signal to open the shelf; investor conversations only if wanted.

Friendica-scale (a few thousand loyal users) is the floor worth having, not a
failure. But the design targets the L2 path: profile pages as shareable,
SEO-visible artifacts; import as the acquisition pitch; fun as the engine.

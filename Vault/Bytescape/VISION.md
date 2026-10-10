---
title: Bytescape VISION
created: 2026-10-10
status: canonical — highest-precedence product document
---

# Bytescape — Vision

**Precedence:** This document > `wiki/product/mvp-scope.md` (ship gates + shelf) >
`wiki/product/prd.md` (archived reference). `docs/brainstorm.md` is the source material
this distills — direction-setting input, not canon. Decisions are logged one line at a
time in `DECISIONS.md`; current phase and next actions live in `STATUS.md`.

## What Bytescape is

A social platform on **AT Protocol** for people leaving walled gardens, differentiated
on three axes:

1. **Migration** — GDPR archive import (Instagram first) with two-way social-graph
   matching. The cold-start wedge; nobody else on AT Protocol does it.
2. **Identity portability** — sign in with an existing ATProto account (bring your own
   PDS). *Phase 1: existing credentials only; no-account users are directed to Bluesky.
   Native bytescape.social signups are deferred to the mass-market phase.*
3. **User-controlled feeds** — blend by default, filter on demand; truthful provenance;
   no black-box algorithm.

**Explicitly not designed to be addictive.** Utility over habit.

**Structure:** three sections — **Profile / Feed / Community** (be / consume / participate).

## Why it exists (prioritization context)

Decentralization alone doesn't retain users: Bluesky DAU −40% YoY, Mastodon −70%
post-peak, Farcaster/Lens never reached viral growth. The recurring causes: cold-start
(empty room), culture shock, no revenue certainty, fragmented feed UX. Bytescape attacks
cold-start with migration, fragmentation with a blended feed, and "why stay" with
expressive ownership (profiles).

## Core product decisions (distilled)

### Feed — blend by default, filter on demand
- One blended **Home**: chronological default, all formats, all subscribed sources.
- **Source chips** on every post: truthful provenance, subscribed sources only, ordered
  by specificity (niche → hashtag → following). Tap a chip → **ephemeral tab** (all
  content types matching that source); pin → **saved lens** (persistent, shareable).
- Three tab tiers: Home (always) / Saved lenses / Ephemeral (transient, light, closing).
- **Stars, not sliders** — starred sources skip the queue; sliders deferred to power users.
- Per-source caps in the initial feed; dedup with combined chips.
- Terminology lock-in still open (max two words; "feed" + "lens" suggested).
- *Design session pending: map chips/lenses/stars onto the existing implementation
  (two-phase loading, dedup, media-first PostCard, source plumbing survive; category
  sidebar + Popular/New tabs are replaced).*

### Onboarding & interests
- Purpose questionnaire ("What are you here for?"), max three questions — not migration origin.
- Two-tier interest selector (8–12 categories × 6–10 sub-interests). Interests are
  **bundles**: tags + feeds + suggested accounts + community categories.
- Show example content per interest; skippable and re-editable.
- **Suggest users, never auto-follow.** Auto-subscribing feeds/tags is fine.

### Migration
- One source first (**Instagram**); media pipeline scoping gates volume (STATUS open item).
- Two-way archive matching as a **ritual**, not a feature — "I found you here!": both
  sides import → mutual notification → suggested follow. Stronger than starter packs
  (up to 43% of Bluesky follows came from packs; this reconnects *known people*).

### Community — a hub, not a stream
- Four top-level types: **Classifieds, Events, Groups, Local** (Local may become a lens);
  everything else is a category *within* one — prevents Facebook's junk-drawer failure.
- **Classifieds, not marketplace**: no payments at launch (leaning), status button instead
  of "is this available?" comments, category-dependent comments, self-expiring listings.
  First category: **Band Finder**, seeded in ONE city + ONE genre.
- **Events**: read existing `community.lexicon.calendar.event`/`.rsvp` records (interop
  with Smoke Signal, atmo.rsvp); index the network before creating our own.
- **Groups: last** — hardest moderation surface, blocked on ATProto Spaces (alpha).
- **Dating: separate app** on the same protocol (audience, register, business model, and
  moderation profiles all mismatch).
- Dual surfaces: every Community record is browsable in Community and consumable in Feed.

### Moderation & legal (gate before public launch)
- Moderation layer precedes commerce; validate on tagged community posts → classifieds →
  events → groups. Classifieds are enumerable/bounded/expiring — groups are norms-based,
  persistent, contested. Groups are never "done."
- On AT Protocol, moderation = **labels** + presentation-layer filtering (records can't be
  deleted from others' repos).
- Legal: Section 230 shield; position as **facilitator** — "neutral party" is the wrong
  test: facilitate, don't sell; moderate proactively; notice-based takedown processes.
  Processing payments triggers marketplace-facilitator tax duties (45 states) — a strong
  structural reason not to process payments early. ToS, privacy policy, and DMCA agent
  required before public launch.

## Acquisition loops — product-embedded, no campaign dependency

Distribution must live in the product (the owner runs no marketing campaigns):

1. **Shareable profile pages** — public, decorated, indexable; "firstname lastname"
   searches land on personal pages. Compounds via SEO while asleep.
2. **The rescue ritual** — a completed import + friend-find is inherently showable
   ("I found you here!"); shareable links; the press story writes itself.
3. **Fun as engine** — a profile worth showing recruits the next user by word of mouth
   (MySpace's growth mechanic, zero ad budget).
4. **Matching flywheel** — every archive import improves friend-finding for everyone:
   the design's one true network effect.

## Success ladder (retention without addiction)

- **L0 — mission:** data liberation + friend reconnection works end-to-end. Success
  regardless of user counts.
- **L1 — ~100** non-friend users with weekly activity.
- **L2 — ~1,000+** compounding via the loops above (Pixelfed-shaped trajectory);
  contributor inbound is the signal to open the shelf.
- Friendica-scale (a few thousand loyal users) is the floor worth having, not failure.
- Per-feature ship gates: density gates in `mvp-scope.md`.

## Sequence (corrected)

1. Migration loop (importer + matching) — *prototype working*
2. Home feed — *built; needs refocus toward "where migrated life and matched friends converge"*
3. Auto-generated profile from import — *semi-working widget prototype*
4. Moderation layer — reports, labels, queues, appeals
5. Classifieds infrastructure → 6. Band Finder → 7. Events → 8. Groups (Spaces-stable)

Rejected/deferred inventory: `docs/brainstorm.md` §12. Open forks: `STATUS.md`.

## Design principles

Chronological default = trust. Transparency about *why* content appears. Legibility over
cleverness. User-defined algorithms, not corporate ones. Utility over habit. Community
over scale.

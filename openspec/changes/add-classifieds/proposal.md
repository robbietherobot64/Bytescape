# Proposal — add-classifieds

## Why

Classifieds is the fifth surface in the VISION sequence and the first Community section that is
*ours*: nothing in the fediverse or on the AT Protocol supplies a classifieds content network we
can merely index (events solved cold-start that way; classifieds cannot). Three generations of
half-work exist today:

- A **live but unreachable v1**: `api/exchange.rs` is mounted at `/api/exchange/*`, `ExchangeScreen.tsx`
  is fully wired (499 lines), but the desktop rail entry is `disabled: true`
  (`SidebarNav.tsx:25`) and the only entry is the mobile More menu (`App.tsx:515`). It is local-DB
  only: no PDS record, no lexicon, no expiry, no reports, no images pipeline, no search/sort, and
  the category filter is broken (`db/exchange.rs:81-101` builds the `category = $N` placeholder but
  never binds it).
- A **v2 design spec** (`wiki/design/screens/exchange.md`, 2026-08-12) that is PDS-first and
  detailed (7 categories, modal detail, favorites, expiry) but predates the dual-protocol pivot and
  leaves OQ-1…OQ-6 open.
- The **AP pivot plan**, which marks classifieds as the only unique section with no fediverse source
  and defers its vocabulary (`wiki/architecture/ap-pivot-plan.md:54-55,101-104`).

That gap is now closed by evidence: **flohmarkt federates listings as ActivityPub `Note`s carrying a
FEP-0837 `Proposal` attachment** (`flohmarkt/routes/activitypub.py: item_to_note`; `convert_to_proposal`
in `flohmarkt/routes/fep0837.py`), and **FEP-0837 “Federated Marketplace”** is a published draft that
already defines `Proposal` / `Intent` / `Agreement` semantics. On the AT Protocol there is no
consensus classifieds lexicon, but live apps exist: `app.openmkt.marketplace.listing` (openmkt.app,
local buy/sell), `community.gifthood.listing` (free-items gifting, geohash-6 privacy floor),
`community.buynothing.listing`, `us.off-the-clock.listing`, `camera.swap.listing`, and
`org.swappulse.tradeListing`. We can therefore read a real marketplace network on both protocols
from day one while owning the write record.

The alpha needs a classifieds section that is honest about what it is: a **listing board**, not a
storefront. Bytescape charges for some postings — a flat, Craigslist-style posting fee on paid
categories — but it does not process the transaction between buyer and seller: no checkout for goods,
no escrow, no buyer protection, no shipping. That split (platform fee yes, transaction money no) is
the safety and liability posture, and it is now the owner's decision.

## What Changes

- **Retire the v1 exchange as a shipped surface.** Remove the desktop-disabled/mobile-hidden legacy
  screen, its `/api/exchange/*` routes, its `exchange_*` tables and its bespoke messaging once the
  replacement is live. The data is a nav-hidden beta cohort with no user-visible history; export the
  rows once, then drop. **BREAKING (internal only).**
- **New section: Classifieds** (name and flat navigation confirmed by the owner, 2026-11-17). It
  keeps the rail's `Classifieds` slot and becomes reachable on desktop and mobile.
- **PDS-first record model.** Listings are `com.bytescape.exchange.listing` records written to the
  author's PDS through the same dual write path events use (native local PDS or linked-Bluesky
  `repo_write`), indexed by the AppView from the firehose, the local PDS arm, and write-through.
- **Taxonomy: nine intent-first categories** — For Sale, Free, Housing, Jobs, Gigs, Services,
  Community, Musicians, ISO (In Search Of) — in an admin-extendable `classified_categories` table
  seeded with those nine. Product detail rides tags/subcategories, never a top-level product tree.
- **Adaptive post types:** every listing is an `offer` (selling, giving away, offering a service or
  housing) or a `request` (wanted/ISO, looking for housing, hiring for a job or gig, looking for
  musicians/collaborators). The composer starts from that choice, then asks only the fields that
  category needs; cards and detail labels change with it (“For sale”, “Free”, “Wanted”, “Hiring”,
  “Gig available”, “Looking for musicians”). **Jobs, Gigs, Musicians, Free, Community and ISO carry
  no price field at all** — a fee-bearing Jobs/Gigs post still pays the posting fee, but no
  compensation/price is collected or displayed.
- **Lifecycle:** draft (unpaid, local only) → pending payment → active → sold / withdrawn / expired.
  Auto-expire at 90 days, one-click renewal from My Listings, a 7-day-before notice, and no silent
  deletion on the server (expiry is a record transition plus index status, mirroring stories). A
  listing is written to the author's repo only after its posting fee is confirmed.
- **Feed-shell UI:** the same shell as Events/Groups (source tabs Home / Following / Feeds /
  Hashtags / My listings, 600px column + sources rail), listing cards in-column, detail as a modal,
  search + filters (category, intent, distance when location exists, sort).
- **Home-feed eligibility:** a listing enters the unified Home feed only when the viewer's own
  sources match it (followed author, subscribed feed topic, or subscribed hashtag) — the same
  source-only rule events adopted on 2026-11-12. No network fallback, no promoted placement in
  Home. Promoted placements stay inside Classifieds and are not in this change.
- **Federate in and out with FEP-0837.** Ingest AP `Note` + `Proposal` listings from flohmarkt and
  other FEP-0837 software (legacy `flohmarkt:data` fallback), and publish our listings as
  `Create{Note}` with a `Proposal` attachment so flohmarkt/Mitra users can read and contact the
  author. Agreement negotiation (`OfferAgreement`/`AcceptAgreement`) is explicitly out of scope;
  contact is DM/AP direct message.
- **AT Protocol read-index adapters:** index openmkt listings, gifthood/buynothing free listings,
  and the long-tail lexicons listed above as read-only sources with provenance labels and links to
  the canonical record. Bytescape never writes foreign-namespace records.
- **Contact without a parallel inbox:** inquiries ride the existing chat surface with the listing
  URI as context; the bespoke `exchange_messages` inbox dies with v1.
- **Flat posting fee on paid categories** (owner, 2026-11-17, revised): categories are marked
  `requires_fee`; a paid posting costs a flat fee (default $5 USD, per-category configurable) and
  free categories never prompt payment. Payment is collected through a hosted checkout provider
  (Stripe Checkout in the design) with no card data on Bytescape infrastructure; the listing is
  written to the author's repo only after the provider confirms payment. This supersedes the
  VISION/DECISIONS formula (max($1, 5%), cap $25) and the earlier “free during alpha” default. The
  transaction between buyer and seller remains off-platform.
- **Safety from day one:** report on every listing and seller (uses the `trust-safety` capability
  from `harden-for-public-alpha`), muted/blocked sellers excluded from browse, NSFW preference
  respected, and a plain-language “no buyer protection / meet safely” notice on every priced
  listing.

## Decisions (owner, 2026-11-17)

1. **Name:** “Classifieds”, flat navigation. “Community” stays reserved for the umbrella hub and
   does not collide with `CommunityScreen`, which today means one AP group.
2. **Taxonomy:** the 2026-08-12 seed set **plus Gigs and Musicians**.
3. **Network scope:** FEP-0837 ingest **and** publish, plus read-only AT Protocol marketplace
   adapters.
4. **Fee (revised 2026-11-17):** flat posting fee on paid categories only, Craigslist-style. Default
   paid categories: For Sale, Housing, Jobs, Gigs, Services; free: Free, Community, Musicians, ISO.
   Default amount $5 USD, configurable per category. No fee on the buyer/seller transaction.
5. **UI:** feed-shell section, with Home-feed eligibility for source-matched listings.
6. **Post types (2026-11-17):** two-mode adaptive composer (`offer` vs `request`) with category-specific
   fields. Gigs behaves like Jobs and Musicians like ISO; neither carries a price. Price appears only
   for For Sale, Housing, and Services.

## Capabilities

### New Capabilities

- `classifieds` — the section's behavior: record model and write path, nine-category taxonomy,
  lifecycle/expiry/renewal, browse and detail surfaces, creation form, favorites, view counts,
  contact routing, safety notices, and the retirement of v1.
- `classifieds/federation` — cross-network behavior: FEP-0837 mapping in both directions
  (`Note` + `Proposal`/`Intent`, `flohmarkt:data` fallback), local-actor publishing and retraction,
  and the read-only AT Protocol marketplace adapters with provenance.

### Modified Capabilities

- `feed-ingestion` — a classified listing must classify as `market` on both protocols (AT lexicon
  NSIDs and an AP `Proposal` attachment, not just embed shape), and source-matched listings become
  eligible for the Home feed. AP rows carrying a `Proposal` must never fall into the generic image
  bucket again.

## Impact

- **Backend (`bytescape-server`):** new `api/classifieds` + `db/classifieds` modules; migration for
  `classified_listings`, `classified_categories`, favorites, reports linkage and geo columns (geo
  columns owned by `add-location-maps`); AP ingest branch for `Proposal` attachments in
  `ap/ingest.rs` + `api/feed/normalize.rs`; outbound `Create/Update/Delete` for local listings
  through the existing `ap/outbox.rs` and delivery queue; ATProto adapter indexers fed by the
  firehose consumer; a payment module (hosted checkout session, signed webhook, payment ledger,
  refunds, reconciliation) for paid categories; removal of `api/exchange.rs`, `db/exchange.rs`,
  migration 023 tables and `exchange_*` references from export.
- **Frontend (`apps/web`):** replace `ExchangeScreen.tsx` with a feed-shell `ClassifiedsScreen`
  (reusing `@bytescape/events-ui` `SourcesPanel`/shell markup), enable the rail item, add
  create/detail components, listing cards, and remove `exchangeApi`; mobile More entry follows the
  rail.
- **Data:** new derived index tables; v1 `exchange_listings`/`exchange_messages` exported once then
  dropped. No user-visible data loss because v1 was unreachable on desktop and unlinked from the
  feed.
- **Collaboration:** `add-location-maps` supplies the `location` capability this spec consumes;
  `harden-for-public-alpha` supplies `trust-safety` reporting/queue behavior; `notifications`
  (in flight in `identity-graph-unification`) supplies inquiry/expiry notices. This change does not
  duplicate any of them.

## Non-goals

- Buyer–seller transaction payments, checkout for goods, escrow, buyer protection, shipping labels,
  or marketplace-facilitator handling of the underlying sale.
- Promoted listings or paid boosts (Classifieds-only promotion is a later change).
- Tax registration/remittance beyond the payment provider's configured tax treatment; counsel decides
  the seller-of-record and VAT/sales-tax posture for the posting fee.
- FEP-0837 agreement negotiation (`OfferAgreement`/`AcceptAgreement`), bidding, or auctions.
- Writing `app.openmkt.*`, `community.gifthood.*`, or any other foreign-namespace record.
- Groups, Local, or the Community hub IA (separate changes).
- Precise-address publication by default; location privacy is specified in `add-location-maps`.
- Native mobile apps.

## Owner-reviewable defaults

1. **Expiry = 90 days + one-click renew + 7-day notice** (OQ-1 default C). Alternative: no auto-
   expiry at alpha.
2. **Images = existing post-media pipeline limits**, up to 8, with card/detail renditions
   (OQ-6 default C). Alternative: 4 images at launch.
3. **Favorites are private** and ride the existing like machinery against the listing URI (OQ-3
   default B).
4. **Detail opens as a modal**, preserving browse scroll (spec-resolved).
5. **Price is free-form text**, not a validated currency field; the posting fee is a separate flat
   platform charge, so the listing never becomes a transaction-payment surface.
6. **ISO hides the price line** (OQ-5 default A).
7. **v1 data is exported once and dropped**, not migrated into PDS records (we cannot honestly
   attribute consent for records written on a user's behalf).
8. **Classifieds browse is public**; creating, favoriting, reporting and contacting require sign-in.
9. **Contact = existing chat**, listing URI as context; no separate inbox (spec-resolved).
10. **Promoted listings** stay out of this change; if enabled later they are labeled and confined to
    Classifieds surfaces (VISION).
11. **Fee mode defaults to provider test mode** until the tax/refund policy is signed off; flipping
    to live is a config change per category, not a code change.
12. **Renewal is a new publication:** renewing an expired listing charges the fee again; editing an
    active listing and marking it sold are free.
13. **Refund policy:** automatic refund for a failed publish or duplicate charge; change-of-mind and
    moderation removal are not automatically refunded (Craigslist norm), reviewed case by case.
14. **Fee display is tax-inclusive** with the provider's tax handling configurable; the receipt shows
    the platform fee separately from any goods price.
15. **Price-bearing categories: For Sale, Housing, Services only.** Free, Jobs, Gigs, Community,
    Musicians and ISO have no price field. ISO forces `intent=request`; all other categories allow
    both modes.
16. **Category-specific prompts stay out of the record schema:** Jobs/Gigs gather work mode
    (onsite/remote/hybrid) and Musicians gather instruments/genres as tags with suggested values, so
    the lexicon stays small and the UI can evolve without a record migration.

## Evidence base

- v1 state and the unbound category filter: `api/exchange.rs:69-75`, `db/exchange.rs:81-101`,
  `SidebarNav.tsx:25`, `App.tsx:515`.
- v2 design and open questions: `wiki/design/screens/exchange.md` §8 (OQ-1…OQ-6).
- flohmarkt federation shape: `flohmarkt/routes/activitypub.py` `item_to_note` (Note + attachments +
  `flohmarkt:data` + hashtags + replies) and `flohmarkt/routes/fep0837.py` (`Proposal`, `Intent`,
  `Place`).
- FEP-0837: `codeberg.org/fediverse/fep/src/branch/main/fep/0837/fep-0837.md`.
- ATProto market lexicons: lexicon.garden NSIDs `app.openmkt.marketplace.listing`,
  `community.gifthood.listing`, `community.buynothing.listing`, `us.off-the-clock.listing`,
  `camera.swap.listing`, `org.swappulse.tradeListing`; openmkt.app is live with local listings.
- Feed typing gap: `api/feed/normalize.rs:328-334` classifies by collection NSID for `at://` rows and
  by embed shape for `https://` rows, so a flohmarkt `Note` would read as an image post.
- Events precedent for source-only sections and PDS-first records: `apps/web/src/screens/GroupsScreen.tsx`,
  `api/feed/mod.rs` group scope queries, `calendar.rs` dual write path.
- Fee model: owner decision 2026-11-17 (flat fee on paid categories, Craigslist-style) supersedes the
  VISION/DECISIONS formula (max($1, 5%), cap $25) and the earlier free-alpha default; `DECISIONS.md:184`
  is the line to update when this change lands.

# Design — add-classifieds

## Context

Three generations of exchange code exist (local-DB v1, PDS-first v2 spec, AP-pivot open question).
This design picks the v2 record model, the events dual-write pattern, the groups/events feed shell,
and the now-evidenced cross-network transports. It is a new section, not a rescue of v1.

## Record model

`com.bytescape.exchange.listing` (record, key `tid`), written to the author's repo:

| Field | Type | Notes |
|---|---|---|
| `title` | string (1–200) | required |
| `description` | string (≤5000) | plain text; links are facets/rendered client-side |
| `category` | string | one of the active category rkeys (`for-sale`, `free`, `housing`, `jobs`, `gigs`, `services`, `community`, `musicians`, `iso`) |
| `intent` | `offer` \| `request` | ISO forces `request`; the field is authoritative for labels and fields |
| `price` | string (≤50), optional | only accepted for For Sale, Housing, Services; absent for Free/Jobs/Gigs/Community/Musicians/ISO |
| `currency` | string (≤8), optional | display hint for the item price only; the posting fee has its own currency config |
| `locations` | array | `community.lexicon.location.geo` and/or `.address`, per `location` capability |
| `images` | array of blobs | ≤8, `image/jpeg|png|webp`, pipeline limits |
| `tags` | array of string | ≤10; used for hashtag/feed matching |
| `status` | `active` \| `sold` \| `withdrawn` | owner-writable |
| `expiresAt` | datetime | written on create/renew = +90 days |
| `createdAt` | datetime | required |
| `contact` | union | `#chat` (default) or `#external` carrying the author's chosen phone/email/URL. External contact is opt-in and the form warns that a PDS/AP record is public and permanent; the index renders it only behind a “show contact” action. |

Ambiguity resolved: price is text, so “5” and “$5” both work and we never become a currency
authority. The public record holds no street address unless the author explicitly chooses an
`address`; `geo` defaults to a coarse point (see `add-location-maps`).

### Category × intent matrix

| Category | `offer` label/fields | `request` label/fields | Price |
|---|---|---|---|
| For Sale | “For sale” — title, desc, price, images, location | “Wanted” — title, desc, images, location | yes |
| Free | “Free” — title, desc, images, location | “Wanted (free)” — same, no price | no |
| Housing | “Housing offered” — price, location, images | “Looking for housing” — location, no price | offer yes / request no |
| Jobs | “Looking for work” — work mode, tags | “Hiring” — work mode, tags | no |
| Gigs | “Available for gigs” — work mode, tags | “Gig available” — work mode, tags | no |
| Services | “Offering a service” — price, location | “Looking for a service” — location | offer yes / request no |
| Community | “Offering to the community” | “Requesting from the community” | no |
| Musicians | “Musician available” — instruments/genres tags | “Looking for musicians” — instruments/genres tags | no |
| ISO | — (invalid) | “In search of” — title, desc, images, location | no |

The matrix is the client's presentation contract; the server enforces the hard rules (ISO ⇒ request;
price rejected for non-price categories). Work mode (`onsite|remote|hybrid`) and instruments/genres
are suggested **tags**, not new record fields.

## Derived index

Migration `classified_listings` (Postgres):

```
uri TEXT PK, cid TEXT NOT NULL, author_did TEXT NOT NULL, author_handle TEXT,
category TEXT NOT NULL, intent TEXT NOT NULL,
title TEXT NOT NULL, description TEXT, price_text TEXT, currency TEXT,
status TEXT NOT NULL, source TEXT NOT NULL,          -- bytescape|openmkt|gifthood|...
source_record TEXT,                                   -- canonical URI on the foreign app
lat DOUBLE PRECISION, lng DOUBLE PRECISION, geohash TEXT, location_text TEXT,
tags TEXT[], has_images BOOL, view_count INT NOT NULL DEFAULT 0,
record_created_at TIMESTAMPTZ, expires_at TIMESTAMPTZ, indexed_at TIMESTAMPTZ
```

Indexes: `(status, category, record_created_at DESC)`, `(author_did)`, GIN on `tags`,
`(lat, lng)` for bounded-box queries, GIN trigram on `title || ' ' || location_text` for search.
`classified_categories (rkey PK, label, sort_order, is_active, requires_fee, fee_cents, currency)`
seeded with the nine categories and admin-extendable.
`classified_favorites (user_id, listing_uri)` with a unique pair.
`classified_drafts (id, user_id, payload JSONB, category, status, created_at, updated_at)` for unpaid
listings, and `classified_payments (id, draft_id, user_id, provider, session_id, payment_intent,
amount_cents, currency, tax_cents, status, receipt_url, created_at, updated_at)` as the ledger.
`classified_payments.provider_event_id` is unique for webhook idempotency.

The index is derived: an `ops/` rebuild walks the firehose/appview tables for the record NSID. No
local-only writes except favorites, view counts and moderation state.

## Write path

Reuse the events dual-write (`calendar.rs`): native accounts write to the local PDS; Bluesky-linked
accounts use `repo_write`; write-through to the index after success so the author sees the listing
immediately. Validation happens before the record write. Expiry is evaluated by a startup sweep plus
a periodic job; it writes an `Update` to the record only when the author renews or changes status —
auto-expiry is an index/visibility transition, so we do not mutate a user's repo on a timer.

## Payments (paid categories)

Provider: **Stripe Checkout** (hosted) + signed webhooks. No card data touches our servers, keeping
PCI scope to SAQ-A.

1. `POST /api/classifieds/drafts` validates the listing and returns `{draft_id, requires_fee,
   fee_cents, currency, publish_token}`. Free categories publish immediately.
2. For paid categories, `POST /api/classifieds/drafts/{id}/checkout` creates a Checkout Session with
   `client_reference_id = draft_id`, metadata `{user_id, category}`, the configured fee, and the
   tax behavior. The response is the hosted URL.
3. `POST /api/classifieds/payments/webhook` verifies the Stripe signature, inserts
   `(provider_event_id, ...)` idempotently, and on `checkout.session.completed` (paid) publishes the
   draft: write the protocol record, insert the index row, mark the payment `paid`, and link the
   receipt.
4. Publication is retried on failure (`classified_drafts.status = publish_failed`); after the retry
   cap the payment is refunded automatically and the draft is left retryable.
5. `checkout.session.expired` marks the payment abandoned; the draft stays for retry. Unmatched
   payments are flagged in an operator reconciliation list.
6. Renewal of an expired listing uses the same flow (new publication). Editing an active listing and
   marking it sold never charges.

Config: `CLASSIFIED_FEE_MODE=off|test|live` (default `test` until tax/refund policy sign-off),
per-category `requires_fee`/`fee_cents`/`currency`, and tax handling delegated to the provider's tax
feature when enabled. Prices are displayed tax-inclusive to the buyer; the ledger keeps fee and tax
separate.

Failure modes: provider outage → no publish, draft retained; webhook replay → unique event id;
publish-after-payment failure → retry then refund; chargeback → ledger status plus manual review;
currency mismatch → reject before checkout.

## API

- `POST /api/classifieds/drafts` — validate + create a draft; free categories publish immediately.
- `POST /api/classifieds/drafts/{id}/checkout` — hosted checkout session for a fee-bearing category.
- `POST /api/classifieds/payments/webhook` — provider-signed, idempotent payment confirmation.
- `GET /api/classifieds/payments/mine` — receipts and payment state for the owner.
- `GET /api/classifieds/listings?scope=&category=&intent=&q=&sort=&cursor=&lat=&lng=&radius=`
  — viewer-aware; anonymous allowed for `home`/category browse.
- `GET /api/classifieds/listings/{uri}` — detail + view increment.
- `POST /api/classifieds/listings` — create (auth).
- `PATCH /api/classifieds/listings/{uri}` — status/renew/edit (owner only).
- `DELETE /api/classifieds/listings/{uri}` — owner withdrawal (record delete) .
- `POST/DELETE /api/classifieds/listings/{uri}/favorite`.
- `GET /api/classifieds/sources` — following/feeds/hashtags rail data (same shape as events).
- `POST /api/classifieds/listings/{uri}/report` — delegates to trust-safety.

No `/api/exchange/*` remains.

## Ingest

- **AP:** extend the `Create` handler in `ap/ingest.rs` and the public-feed puller. Detect a
  `Proposal` attachment (or `flohmarkt:data`); map per the federation spec; write a listing row and,
  where the content also belongs in the feed, a normal post row so the item is consumable in Home
  via source matching. `Update`/`Delete` activities mutate the row. Honor `endTime`/`validUntil` and
  hide stale rows after 90 days without an update. `OfferAgreement` is logged and ignored.
  Idempotency key: object id.
- **AT:** the firehose consumer gains allowlist branches for the external marketplace NSIDs. Each
  adapter is a small pure mapper producing the same row shape with `source` + `source_record`. No
  writes to foreign namespaces.
- **Feed typing:** `normalize::classify_content` gains a `market` rule for allowlisted NSIDs and for
  `https://` rows whose object carries `Proposal`/`flohmarkt:data`, before the embed-shape fallback.

## Outbound

Use `ap/outbox.rs` + `ap/delivery.rs`: `Create{Note}` with `Proposal`, `Document` images, `Hashtag`
tags, `flohmarkt:data` compatibility, `to: Public`, `cc: followers`. `Update` on edits/status,
`Delete` on withdrawal **and on expiry** — expiry deletes only the AP projection; the AT record stays
in the author's repo and renewal publishes again. Delivery failures follow the existing SKIP-LOCKED
retry/backoff and never block the user's write.

## Frontend

Replace `ExchangeScreen.tsx`/`exchangeApi` with:

- `ClassifiedsScreen` — imports `SourcesPanel`/`SourceSearch` from `@bytescape/events-ui`, reuses the
  feed tab strip and action bar markup; column of `ListingCard`; feed-width + rail.
- `ListingCreateForm` — step 1 post type (`offer` / `request`), step 2 category, step 3 the fields the
  category actually needs (price only for price-bearing categories; work-mode or
  instruments/genres suggestions as tags), image picker and location picker. Fee-bearing categories
  show the flat fee and continue to hosted checkout; free categories publish directly.
- `ListingCard`/`ListingDetailModal` — render the category×intent label, show a price line only when a
  price exists, and adapt metadata (work mode for Jobs/Gigs, instruments/genres for Musicians).
- `MyListings` — status controls, renew, edit, delete.
- Rail item `Classifieds` enabled on desktop and mobile; no orphan route.

## Migration and retirement

1. Ship the new section behind the existing app shell (no flag needed; the section is additive).
2. Export `exchange_listings`/`exchange_messages` once to an operator artifact.
3. Drop the v1 routes, DB module, screen, client API, and tables (migration is idempotent).
4. Remove `exchange_*` from the account export code and docs; update STATUS/DECISIONS.

## Risks and mitigations

| Risk | Mitigation |
|---|---|
| Scams/fraud between strangers | Bytescape never handles item payment; safety notice, report from day one, local-only meetup guidance; a future trust/reputation feature is a separate change |
| Payment webhook forgery/replay | Signature verification + unique provider event id; no publish without a verified event |
| Paid-but-unpublished listing | Retry publication, status `publish_failed`, automatic refund after the retry cap, operator reconciliation list |
| Tax/VAT on the posting fee | Provider-configured tax, tax-inclusive display, counsel decides seller-of-record; `CLASSIFIED_FEE_MODE=test` until signed off |
| Fee config drift between client and server | Category fee read from the server; client never computes the charge |
| Chargebacks | Ledger status + manual review; published listing is withdrawn only after the provider's dispute outcome |
| Federation shape drift (FEP-0837 is DRAFT) | Map by capability detection (`Proposal` then `flohmarkt:data`), tolerate unknown fields, pin tests to real flohmarkt fixtures |
| Foreign lexicons change | Adapters are pure mappers behind allowlist; a broken adapter hides its source, never blocks browse |
| Duplicate AP/AT content | Idempotency per object id; Bridgy-Fed-style duplicates are out of scope but the source label makes them visible |
| Expiry mutating repos | Auto-expiry is visibility-only; records change only on explicit owner actions |
| v1 data loss | One-time export before drop; v1 was unreachable on desktop |

## Alternatives considered

- **Keep and extend v1** — rejected: local-only rows cannot federate or be portable, and it keeps a
  second listing system alive.
- **Adopt `app.openmkt.marketplace.listing` as our write record** — rejected: foreign namespace
  authority and schema evolution; we would be a guest in another app's model. Read-only adapters
  instead.
- **ATProto-only (no AP)** — rejected by the owner: flohmarkt is the only live classifieds network
  and FEP-0837 is the bridge.
- **Full FEP-0837 agreements** — rejected for v1: adds a transaction workflow we deliberately do not
  settle.

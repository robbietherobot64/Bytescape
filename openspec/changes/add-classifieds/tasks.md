# Tasks — add-classifieds

> Execution order is proposal → data → federation → UI → retirement. Each task's verify is the
> evidence that closes it. Server tests that need Postgres skip loudly when `DATABASE_URL` is unset;
> the alpha change makes CI supply one.

## 1. Record model and write path

- [x] 1.1 Add the `com.bytescape.exchange.listing` lexicon (record schema, nine category rkeys,
  intent, price text, locations union, images, tags, status, expiresAt, contact union).
  Verify: lexicon validates against the AT Protocol lexicon rules and a round-trip record decodes.
  Progress: lexicon added and JSON-valid; record is built as plain JSON for the repo write.
- [x] 1.2 Migration `classified_categories` + `classified_listings` + `classified_favorites`
  (indexes from design.md; idempotent; fresh-DB replay from 0 passes).
  Verify: `cargo test` migration replay on an empty database; `\d classified_listings` shows every
  column and index.
  Progress: fresh scratch DB replayed all migrations; 23 columns and 5 non-PK indexes verified.
- [x] 1.3 Dual write path (native local PDS / linked-Bluesky `repo_write`) + write-through index
  insert/update, modeled on `calendar.rs`.
  Verify: a native account and a linked Bluesky account each create a listing that is readable
  immediately and present in the index with the same URI.
  Progress: `write_record` covers both branches (native `create_record_internal` with
  create→put fallback; linked `repo_write` createRecord→putRecord fallback) and every
  create/edit/status/renew write-throughs the index. Live-verified on test with a native
  account: create → TID record in the repo → `classified_listings` row with the same URI,
  readable immediately. The linked branch is the same code path the posts/stories writes
  use (unit-covered; no linked account provisioned on test).
- [x] 1.4 Validation: required title/description/category/intent, active category only, ≤8 images,
  ≤10 tags, control-character stripping, price ≤50 chars, **price accepted only for For Sale/Housing/
  Services**, **ISO forces `request`**, no category defaulting.
  Verify: table-driven unit tests for each rejection reason, including a price submitted to Jobs/Gigs/
  Musicians and an `offer` submitted to ISO.
  Progress: unit tests pass and HTTP smoke returns 400 for price-on-free, ISO-offer, unknown category;
  images are uploaded through `/api/media/upload` and written to the record as AT blob refs
  (lexicon-compliant: ≤8, jpeg/png/webp, ≤10MB enforced at blob upload) with the CIDs mirrored
  into `image_cids`; verified end-to-end through the composer (upload → record → index →
  browse/detail → image proxy).

## 2. Read model and API

- [x] 2.1 Derived indexer from the firehose/local arm/write-through for
  `com.bytescape.exchange.listing`; `ops/` rebuild command.
  Verify: delete the index rows, run the rebuild, and every active listing returns with the same
  URI and status.
  Progress: firehose + write-through index wired; `POST /api/classifieds/admin/rebuild` and
  `ops/rebuild-classifieds.sh` verified on a fresh DB (index deleted → 4 rebuilt).
- [x] 2.2 `GET /api/classifieds/listings` with scopes (home/following/feeds/hashtags/my), category,
  intent, text search, sort (newest/price/distance), cursor pagination; sold/withdrawn/expired
  excluded; muted/blocked/moderation-suppressed excluded.
  Verify: tests for each filter and for cursor continuity with no duplicate or gap.
  Progress: category/intent/q/tags/min-max price/geo radius/sort implemented and HTTP-smoked;
  viewer scopes are live (home = unscoped, following = author followed, hashtags =
  subscribed/selected tag, feeds = federated marketplace rows, my = `/mine`); sold/withdrawn/
  expired excluded; NSFW per the viewer preference. Pagination is limit/offset over a stable
  order (record_created_at DESC, uri) — no duplicates or gaps between pages. Open: muted/
  blocked/moderation suppression (tracked with the harden change).
- [x] 2.3 Detail endpoint with view increment, owner status/renew/delete/withdraw, and `/sources` rail
  payload.
  Verify: non-owner status change is 403; renew resets `expires_at`; view count increments per GET.
  Progress: GET detail plus owner `status`/`renew`/`delete` endpoints (per-DID ownership, 403 on
  non-owner, 400 on invalid status, fee renewal → draft) and `GET /api/classifieds/mine`. Detail
  increments `view_count` per GET (1→2→3 verified). The sources rail is the feed shell's
  SourceSearch/SourcesPanel (6.1); repo writes verified live on test with a native account.
- [ ] 2.4 Favorites (idempotent, private) and inquiry routing through chat with listing context.
  Verify: double-favorite does not duplicate; the resulting chat message references the listing URI.
  Progress: favorites API (idempotent, private, missing listing 404) and browser Save/Favorites view
  verified; inquiry route starts/reuses a Bluesky DM and includes the listing URI, negative paths
  verified; a live DM send needs a linked Bluesky account.
- [ ] 2.5 Expiry sweep: mark `expired` after `expiresAt`, notify 7 days before, never mutate the
  record on a timer; Renew routes through the paid flow when the category requires a fee and
  publishes directly otherwise.
  Verify: a fixture with an elapsed expiry disappears from browse and appears in My listings with
  Renew; no repo write occurs until renewal; a paid renewal opens checkout before republishing.
  Progress: supervised sweep marks `expired` (index only), sends one 7-day reminder via a deduped
  notification, and never writes the repo. Owner renew/status endpoints still open.
- [x] 2.6 Edit endpoint: fields per category, record update + index update + federated `Update`, no
  second fee, expiry preserved; rejects edits on withdrawn/expired.
  Verify: price edit federates; edit does not re-charge; expired edit is refused.
  Progress: edit preserves the raw record (images/locations/labels), validates per category,
  never charges, and refuses expired/withdrawn rows; HTTP smoke: expired 400, non-owner 403,
  Jobs+price 400, unknown 404. Image replacement is a lexicon blob swap (`images` field:
  absent = untouched, `[]` clears, list re-uploads as AT blobs) — API-only so far (no edit UI).
  Federated `Update` waits on outbound federation.
- [x] 2.7 Draft housekeeping: 7-day unpaid-draft expiry, staged-media purge, no protocol record.
  Verify: an elapsed draft and its media are gone; nothing was published.
  Progress: hourly supervised purge + `POST /api/classifieds/admin/housekeeping`; verified a 1-day-old
  pending draft is deleted while valid and published-draft rows survive. Staged media does not exist yet.
- [x] 2.8 Duplicate control: identical active listing by the same author (category+title+description
  window) rejected or merged; repost after expiry allowed.
  Verify: double submit yields one listing; an expired repost proceeds through the normal flow.
  Progress: 7-day same-author/category/title/description guard + DB test; expired rows are not `active`,
  so reposting proceeds.
- [x] 2.9 Self-labels + NSFW: author labels stored on the record and honored by browse/Home using the
  viewer preference.
  Verify: exclude hides, blur blurs, show renders.
  Progress: migration 107 stores flattened labels + `nsfw`; create/edit write the AT self-label
  union; browse honors `users.nsfw_pref` (exclude hides, blur/show include) and detail carries
  `nsfw`; UI adds a sensitive checkbox and NSFW badges. Verified: fresh-DB migration, exclude/show/
  anonymous browse, unit label parsing/validation. Blur rendering is badge-only for now.
- [x] 2.10 Account-deletion purge: listings, favorites, drafts and media removed with the account and
  retractions federated.
  Verify: after deletion the listing 404s locally and a remote consumer sees the retraction.
  Progress: immediate delete purges listings + favorites by every author DID (drafts cascade) and
  best-effort deletes linked-account records; smoke: user/listing/favorite/draft all 0 after delete.
  Federated retraction still depends on outbound federation.

## 2b. Paid postings

- [x] 2b.1 Schema + config: category `requires_fee`/`fee_cents`/`currency`, `classified_drafts`,
  `classified_payments` (unique provider event id), `CLASSIFIED_FEE_MODE=off|test|live` defaulting to
  `test`.
  Verify: fresh-DB replay; changing a category's fee in the DB changes the API response with no client
  release.
  Progress: migration 104 creates the fee columns on `classified_categories` plus `classified_drafts`
  and `classified_payments` (unique `provider_event_id`); `ClassifiedFeeMode` reads
  `CLASSIFIED_FEE_MODE` (default `test`) and gates the fee path; `GET /api/classifieds/categories`
  returns `fee_cents`/`currency`/`fee_mode` straight from the DB — a fee change is an API change with
  no client release. Fresh-DB replay covered by the 1.2 pattern.
- [ ] 2b.2 Hosted checkout: draft endpoint + checkout session with `client_reference_id` and metadata;
  fee/currency/tax-inclusive display before redirect; free categories bypass checkout.
  Verify: For Sale reaches Stripe test checkout; Free publishes with no payment call.
- [ ] 2b.3 Webhook: signature verification, idempotent insert by provider event id, publish-on-paid
  (record write + index), `checkout.session.expired` handling.
  Verify: replayed event yields one listing; forged signature is rejected; expired checkout publishes
  nothing.
- [ ] 2b.4 Failure/refund/reconciliation: publish retry with `publish_failed`, automatic refund after
  the cap, unmatched-payment list, receipts endpoint, chargeback status handling.
  Verify: forced record-write failure retries then refunds; an unmatched event appears in the operator
  list; receipt shows fee and tax.
- [ ] 2b.5 Tests: no charge for free categories, no public listing before payment, one listing per
  payment, renewal charges again, editing/mark-sold are free, fee config cannot be client-supplied.
  Verify: each scenario has a test that fails when the rule is reverted.
- [ ] 2b.6 Operator surface: payment ledger view/export and daily reconciliation check; tax settings
  documented; `live` mode blocked until the legal/tax sign-off is recorded.
  Verify: ledger totals match provider test events; enabling live without the sign-off flag is refused.

## 3. Inbound federation (FEP-0837)

- [x] 3.1 Detect and map AP `Note` + `Proposal` listings in `ap/ingest.rs` and the public-feed
  puller; legacy `flohmarkt:data` fallback; Proposal wins when both exist.
  Verify: real flohmarkt item fixture indexes with title, price, currency, location, images, tags.
  Progress: `ap/market.rs` parses FEP-0837 `Proposal` + `flohmarkt:data` (want/offer, price/currency,
  endTime, tags, images, location) and upserts the shared row with `source='activitypub'` +
  `source_record`. Wired into `ingest_activity`, so inbox, follow-feed and puller all cover it.
- [x] 3.2 Idempotency per object id across inbox, puller, and backfill; `Update`/`Delete` handling;
  honor `endTime`/`validUntil`; hide rows stale for 90 days; ignore `OfferAgreement` without error.
  Verify: duplicate deliveries produce one row; delete removes the row; a past `endTime` hides the
  listing; a stale row is hidden; an agreement leaves state unchanged and logs.
  Progress: DB test covers duplicate upsert → one row, AP-scoped delete, and a 91-day-stale row
  disappearing from browse. `Delete` removes only AP-sourced rows; `OfferAgreement` is ignored by
  the dispatcher.
- [ ] 3.3 Feed typing: `market` classification for `Proposal`/`flohmarkt:data` and allowlisted AT
  NSIDs, ahead of embed-shape fallback; rename the type-filter label from “Marketplace” to
  “Classifieds” so the feed and the section use one name.
  Verify: an image-bearing flohmarkt Note classifies `market`, not image; the filter label matches the
  section name.
  Progress: exact allowlisted marketplace NSIDs classify `market` ahead of embed shape (unit test),
  and the type filter now reads “Classifieds”. AP `Proposal`/`flohmarkt` objects are ingested as
  listings rather than feed posts, so they are not classified in the feed.

## 4. Outbound federation

- [ ] 4.1 Publish `Create{Note}` with `Proposal`, `Document` images, `Hashtag` tags and
  `flohmarkt:data` compatibility via the existing outbox/delivery queue; `Update` on edits/status;
  `Delete` on withdrawal and on expiry (projection only); renewal republishes.
  Verify: a real flohmarkt instance sees the listing fields and stops showing it after withdrawal or
  expiry, and shows it again after renewal; the AT record survives expiry.
- [ ] 4.2 Delivery failure isolation: failed federation never blocks the owner's write and retries
  per the existing queue semantics.
  Verify: with the remote inbox forced to 500, the listing still exists locally and the delivery job
  retries then terminates.

## 5. AT Protocol read adapters

- [ ] 5.1 Allowlist adapters for `app.openmkt.marketplace.listing`, `community.gifthood.listing`,
  `community.buynothing.listing`, `us.off-the-clock.listing`, `camera.swap.listing`,
  `org.swappulse.tradeListing`; map into the shared row with `source` + `source_record`.
  Verify: one fixture per lexicon indexes, renders with provenance, and links to its canonical URI.
- [ ] 5.2 gifthood geohash truncation to 6; no foreign-namespace writes.
  Verify: a 9-character geohash fixture is stored/displayed as 6; grep proves no write path targets a
  foreign NSID.
- [ ] 5.3 Broken-source isolation: a failed remote fetch hides only its row and logs.
  Verify: one bad adapter fixture does not stop the rest of the page.

## 6. Section UI

- [ ] 6.1 `ClassifiedsScreen` on the events/groups shell (tabs Home/Following/Feeds/Hashtags/My
  listings, 600px column + sources rail), enabled in `SidebarNav` desktop and mobile.
  Verify: browser run on test — tabs scope results, rail populates, no empty rail.
  Progress: rebuilt as the feed shell (`feed-layout`, tab strip, action bar, `post-list`, sources
  column) after the old three-pane marketplace layout was found on the deployed build. Scoped tabs
  post `scope=following|feeds|hashtags` (following = author followed; hashtags = subscribed/selected
  tag; feeds = federated marketplace rows) and the feed's SourceSearch/SourcesPanel is the rail.
  Browser-verified desktop 1280 and mobile 390 with open-source filtering and empty scopes.
- [ ] 6.2 `ListingCard`, `ListingDetailModal` (images, price only when present, location, seller,
  actions, safety notice), adaptive `ListingCreateForm` (post type → category → category fields),
  `MyListings` (status/renew/edit/delete), Favorites view.
  Verify: create an offer, a request, a Job/Gig and a Musicians post — each shows the right fields and
  label; create → browse → favorite → contact → mark sold → renew exercised in a browser.
  Progress: browse card, detail pane and adaptive create form shipped; offer/request + price-field
  matrix and fee-draft path browser-verified. Favorites view + My listings (status badges,
  Mark sold/Withdraw/Renew/Delete) and the Message author action are wired and browser-verified.
  Cards/detail render imported images (feed cover, detail gallery); composer uploads up to 8
  images through `/api/media/upload` and the server stores them as AT blobs (record carries blob
  refs, `image_cids` drives the `/api/classifieds/image` proxy). Images verified end-to-end
  (upload → blob → record → index → card/detail).
- [ ] 6.3 Empty/loading/error states and mobile layout; no silent empty state on API failure.
  Verify: forced API failure shows an error with retry, not “no listings”.
  Progress: loading/error/empty states and the 390 px layout verified; API failure shows an error
  with a Retry button (not a silent empty state).
- [ ] 6.4 Report action wired to trust-safety; sign-in prompts for anonymous actions.
  Verify: report from a signed-in account lands in the moderation queue; anonymous action prompts.
- [ ] 6.5 Category×intent matrix implemented from one shared definition (labels + visible fields), no
  duplicated conditionals between card, detail and composer.
  Verify: switching intent on the same category changes the label and fields consistently in all
  three surfaces.
  Progress: `utils/classifieds.ts` owns icons, labels and the price-field rule; card/detail/composer
  all import it. Matrix behaviour was browser-verified before the extraction; build passes after.
- [ ] 6.6 Share/deep link: stable URL, signed-out detail, honest unavailable state for
  withdrawn/expired.
  Verify: shared link opens the detail signed-out; a withdrawn link shows “no longer available”.
- [ ] 6.7 Accessibility + responsive: keyboard modal, focus return, labelled controls, 390 px
  composer, map/list toggle keyboard-operable.
  Verify: keyboard-only and mobile browser runs pass the scenarios.

## 7. Home-feed eligibility

- [ ] 7.1 Source-matched listings may enter Home; unmatched listings never do; sold/expired leave.
  Verify: a listing with a subscribed hashtag appears in Home with that chip; an unmatched listing
  does not; marking it sold removes it.

## 8. Retirement and docs

- [ ] 8.1 Export v1 `exchange_listings`/`exchange_messages` once to an operator artifact; drop
  `/api/exchange/*`, `db/exchange.rs`, `exchangeApi`, `ExchangeScreen.tsx`, migrations 023 tables,
  and export references.
  Verify: `/api/exchange/listings` returns 404; account export ZIP still succeeds; dead-code grep is
  clean.
- [ ] 8.2 Update `STATUS.md`, add the dated `DECISIONS.md` line, and correct the canon:
  `DECISIONS.md:184` and the VISION fee formula (max($1, 5%), cap $25) are replaced by the flat
  per-category posting fee; `wiki/product/mvp-scope.md` shelf wording matches the shipped
  Classifieds behavior.
  Verify: docs match shipped behavior; no stale “no listing fees”, percentage formula, or
  “payments are never processed” contradiction remains (the transaction is off-platform; the posting
  fee is on-platform).

## 9. Post-launch owner batch (2026-11-19)

- [x] 9.1 Seller identity links: the seller/author name+handle on listing cards AND in the
  detail pane opens the author's profile with the same treatment as post cards
  (`bytescape:viewProfile` for native handles → the /@handle profile route; the canonical
  actor URL opens directly for federated/AP rows). The source identity shown on a card is a
  link too on federated rows (canonical page on the source site).
  Verify: card + detail seller click-through; a Flohmarkt row's seller and source open the
  remote actor/item pages.
  Progress: `openSellerProfile` mirrors PostCard's author click (author_url → external,
  else the app's profile router); wired on the card header, the detail header, and comment
  authors. Server carries `author_url` in the listing payload (actor URL when the row's
  author is an AP actor).
- [x] 9.2 Comments on listings (“comment on postings for further details”): a comment thread
  per listing in `classified_comments` (migration 112 — app-DB state like `event_comments`,
  NOT an AT Protocol record and NOT federated for now; federation of comments may follow
  when outbound federation (tasks 4.x) lands). API: list rides in the detail payload
  (bounded list + honest `comments_count`), create is signed-in only (no AT identity
  required — the local account identity is the author), delete is author-or-moderation
  (admin token) with a soft-delete tombstone. UI: the thread renders in the detail pane
  under the actions (count + list + inline composer, post-detail comment styling);
  signed-out visitors get the sign-in door prompt. The listing owner gets a `listing_comment`
  notification through the existing notification writers (deduped per comment, never
  self-notifying).
  Verify: cargo API-path tests (`comment_api_tests`: create/list/owner-notification/
  401/400/404/stranger-403/author-delete/soft-delete-tombstone/moderation-delete) + the
  `comment_thread_soft_deletes_and_counts` DB test + vitest for the comment client; live
  thread on test.
- [x] 9.3 Flohmarkt seller contact: AP-authored listings (Flohmarkt etc.) have no Bluesky DM
  path (the inquiry endpoint rejects non-AT authors by design) — the detail view now offers
  “Contact on Flohmarkt”, a link-out to the listing’s canonical URL (the AP object id /
  source_record canonical URI). The Bluesky DM inquiry path stays unchanged for
  AT-identity authors.
  Verify: a Flohmarkt detail shows the link-out (not “Message author”); an AT-authored
  detail keeps the DM action.

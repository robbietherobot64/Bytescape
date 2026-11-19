# Spec Delta — classifieds

## Purpose

The Classifieds section: portable listing records, a nine-category intent-first taxonomy, a
listing lifecycle with paid postings, expiry and renewal, and a feed-shell browse surface. Bytescape
collects a flat posting fee on paid categories but never processes the buyer–seller transaction.

## ADDED Requirements

### Requirement: Listings are portable author-owned records
A listing SHALL be stored as a `com.bytescape.exchange.listing` record in the author's AT Protocol
repository (native local PDS or the linked Bluesky repo), and SHALL be indexed by Bytescape as a
derived read model. The index SHALL be reconstructible from the protocol records; deleting the
index MUST NOT be the only copy of a listing.

#### Scenario: Create a listing
- **WHEN** a signed-in user submits a valid listing
- **THEN** the record is written to their repo and appears in their My listings view without
  waiting for the firehose

#### Scenario: Index rebuild
- **WHEN** the derived index is rebuilt from protocol records
- **THEN** every active listing is restored with the same URI, author, category and status

### Requirement: Nine-category intent-first taxonomy
The section SHALL be organized by exactly nine top-level categories: For Sale, Free, Housing, Jobs,
Gigs, Services, Community, Musicians, and ISO (In Search Of). Categories SHALL live in an
admin-extendable table seeded with those nine, not in hardcoded client arrays. Each category SHALL
declare whether it requires a posting fee and its flat fee amount. A listing MUST carry exactly one
category.

#### Scenario: Category is required
- **WHEN** a user submits a listing without a category
- **THEN** the request is rejected and the form reports the missing category

#### Scenario: Unknown category is rejected
- **WHEN** a listing carries a category that is not active in the table
- **THEN** the server rejects it rather than silently writing “other”

#### Scenario: Scope boundary between Jobs, Gigs and Musicians
- **WHEN** a listing is ongoing employment
- **THEN** Jobs is the expected category; short-term or one-off paid work belongs in Gigs, and
  band-member/collaborator or musician-service listings belong in Musicians

#### Scenario: Category deactivated
- **WHEN** an operator deactivates a category that has existing listings
- **THEN** its existing listings stay readable and searchable by URL, new posts in it are rejected,
  and the UI no longer offers it in the composer

### Requirement: Listing content fields
A listing SHALL have a title, description, category, intent (`offer` or `request`), optional location,
optional tags, up to 8 images, and an optional price only where the category permits one. Images SHALL
use the existing post media pipeline and its size/format limits. Destructive content (null bytes,
control characters) MUST be stripped on write.

#### Scenario: Core fields required
- **WHEN** a user submits a listing without a title, description, category or intent
- **THEN** the request is rejected with the missing field identified

#### Scenario: Image limits
- **WHEN** a user attaches more images than the media pipeline permits
- **THEN** the create action rejects the excess with a per-image error and keeps the valid ones

### Requirement: Price applies only to price-bearing categories
A price SHALL be accepted only for For Sale, Housing and Services. For Housing and Services a price
applies only to the `offer` intent. Free, Jobs, Gigs, Community, Musicians and ISO MUST NOT accept or
display a price or compensation field. Where a price applies it SHALL be free-form text and MUST NOT
be required to be a number or a specific currency.

#### Scenario: Free listing
- **WHEN** a user posts in Free or ISO
- **THEN** no price input is offered, the listing is accepted, and the card omits the price line

#### Scenario: Jobs and Gigs have no price
- **WHEN** a user posts in Jobs or Gigs
- **THEN** the composer offers no price or salary field, and the API rejects a submitted price

#### Scenario: Looking for housing
- **WHEN** a user posts Housing with `request`
- **THEN** no price field is offered and the listing is labeled as looking for housing

#### Scenario: Musicians has no price
- **WHEN** a user posts in Musicians
- **THEN** the listing is treated like an ISO post with no price field

### Requirement: Adaptive post types
The composer SHALL begin with a post-type choice — `offer` (selling, giving, offering) or `request`
(wanted, looking for, hiring) — then request only the fields the chosen category needs. The
category-and-intent pair SHALL determine card and detail labels. ISO SHALL accept only `request`.
Work-mode and instrument/genre guidance MAY be expressed as suggested tags.

#### Scenario: ISO rejects offer
- **WHEN** an `offer` is submitted for ISO
- **THEN** the request is rejected and the composer keeps the post type as `request`

#### Scenario: Selling an item
- **WHEN** the user chooses “I'm selling” and For Sale
- **THEN** the composer asks for title, description, price, location, images and tags, and the card
  label reads as a sale

#### Scenario: Wanted item
- **WHEN** the user chooses “I'm looking for” and ISO
- **THEN** the composer offers no price field and the card label reads as wanted/ISO

#### Scenario: Hiring
- **WHEN** the user chooses “I'm hiring” and Jobs or Gigs
- **THEN** the composer offers no price/salary field, offers work-mode guidance, and the label reads
  as hiring/a gig

#### Scenario: Looking for musicians
- **WHEN** the user chooses Musicians with `request`
- **THEN** the composer offers instrument/genre guidance, no price field, and the label reads as
  looking for musicians/collaborators

#### Scenario: Label adapts to intent
- **WHEN** the same category is used with the other intent
- **THEN** the card and detail labels change accordingly rather than showing a misleading price or
  “for sale” wording

### Requirement: Listing lifecycle
A published listing SHALL be in one of `active`, `sold`, `withdrawn`, or `expired`. The owner SHALL
be able to mark it sold or withdraw it, and a request from anyone else MUST be rejected. Drafts are
local pre-publication state and MUST NOT be written as protocol records.

#### Scenario: Mark sold
- **WHEN** the owner marks a listing sold
- **THEN** it disappears from browse and from the Home feed, and remains visible in My listings

#### Scenario: Withdraw
- **WHEN** the owner withdraws a listing
- **THEN** it is removed from browse and the record is deleted from the author's repository

#### Scenario: Non-owner status change
- **WHEN** a user who is not the owner attempts to mark a listing sold or withdraw it
- **THEN** the request is rejected

### Requirement: Expiry and renewal
Active listings SHALL auto-expire 90 days after publication. Expiry MUST NOT delete the record or its
media; it changes status and index visibility. The owner SHALL be able to renew in one action, and a
renewal is a new publication subject to the category's posting fee. A notice SHALL be sent 7 days
before expiry.

#### Scenario: Auto-expiry
- **WHEN** 90 days pass without renewal
- **THEN** the listing is no longer browsable but the owner still sees it with a Renew action

#### Scenario: Renew
- **WHEN** the owner renews an expired listing
- **THEN** it becomes active again with a fresh 90-day window and returns to browse, subject to the
  same posting fee as a new publication

### Requirement: Expiry is federated for remote viewers
Because ActivityPub consumers keep their own copy, expiry SHALL publish a retraction of the AP
projection (a `Delete` of the published Note) while the AT Protocol record remains. Renewal SHALL
publish the listing again. Remote AT indexers derive visibility from the record's status/expiry, so
the record itself is not mutated on a timer.

#### Scenario: Expiry on the fediverse
- **WHEN** an active, federated listing expires
- **THEN** remote AP consumers receive a `Delete` for the Note and stop showing it, while the AT
  record remains in the author's repo

#### Scenario: Renewal re-publishes
- **WHEN** the owner renews
- **THEN** a new AP publication is delivered and the listing is visible again remotely

### Requirement: Derived-index visibility
Browse and search SHALL include only `active` listings whose author is not muted or blocked by the
viewer and whose content is not suppressed by moderation. Sold, withdrawn and expired listings
MUST NOT appear in browse or search, and MUST remain reachable by the owner in My listings.

#### Scenario: Sold listings are hidden
- **WHEN** a listing is sold and a visitor browses its category
- **THEN** the listing is absent from the results

#### Scenario: Muted seller
- **WHEN** the viewer has muted the seller
- **THEN** that seller's listings are excluded from the viewer's browse results

#### Scenario: Moderation suppression
- **WHEN** a moderator suppresses a listing
- **THEN** it is removed from browse, search and Home while its record remains in the author's repo
  and the author sees that it was suppressed

### Requirement: Feed-shell browse surface
Classifieds SHALL render as a section using the same shell as Events and Groups: a 600px reading
column, a sources rail, and source tabs `Home`, `Following`, `Feeds`, `Hashtags`, and `My listings`.
Home SHALL be the union of the viewer's source-matched listings. The section SHALL provide text
search, category filters, intent filters, sort (newest, price ascending, price descending, distance
when a reference location is available), and cursor pagination.

#### Scenario: Source-only Home
- **WHEN** the viewer opens Classifieds → Home
- **THEN** only listings matched by a followed author, a subscribed feed topic, or a subscribed
  hashtag are listed, and no unmatched network listings appear

#### Scenario: Signed-out browse
- **WHEN** a signed-out visitor opens Classifieds
- **THEN** active public listings are browsable and creating, favoriting, reporting and contacting
  prompt sign-in

#### Scenario: Empty state is honest
- **WHEN** no listings match the active scope or filters
- **THEN** the UI shows a distinct empty state and never falls back to unrelated network listings

#### Scenario: Pagination has no overlap
- **WHEN** the viewer scrolls past the first page
- **THEN** the next page continues without duplicates or gaps

### Requirement: Listing detail
Selecting a listing SHALL open a detail view with images, description, price (when present),
category, location (when present), seller identity, and actions to contact, favorite, share, report,
and (for the owner) manage status. The detail view SHALL preserve browse scroll position.

#### Scenario: Detail opens in place
- **WHEN** a visitor selects a card
- **THEN** the detail opens over the browse surface and closing it returns to the same scroll
  position and filters

#### Scenario: Deep link
- **WHEN** a listing URL is opened directly
- **THEN** the listing detail renders for a signed-out visitor with a sign-in prompt on actions

### Requirement: Contact routes through chat by default
Contacting a seller SHALL open the existing chat composer with the listing URI and title as context.
There MUST NOT be a second, listing-specific inbox. When the author explicitly opted into an external
contact method (phone, email, or URL), the detail view MAY offer it after a “show contact” action and
SHALL warn that a protocol record is public and permanent. The seller SHALL receive an inquiry
notification through the notifications capability when contacted through chat.

#### Scenario: Contact a seller
- **WHEN** a signed-in user selects “Message seller”
- **THEN** a chat composer opens referencing the listing, and sending creates a normal chat message
  from the user to the seller

#### Scenario: External contact is opt-in
- **WHEN** the author did not opt into external contact
- **THEN** no phone/email/URL is shown on the listing

#### Scenario: Self-contact
- **WHEN** the owner opens their own listing
- **THEN** the contact action is absent

#### Scenario: Contact a remote seller
- **WHEN** the listing comes from flohmarkt or another external app and the author is reachable on a
  supported network
- **THEN** the detail offers the appropriate chat/contact path and, when not reachable, links to the
  canonical app or author instead of failing silently

### Requirement: Favorites are private
A signed-in user SHALL be able to favorite a listing, and SHALL have a private Favorites view.
Favorites MUST NOT be exposed on the user's public profile or to other users. Favoriting SHALL be
idempotent.

#### Scenario: Favorite twice
- **WHEN** the user favorites an already-favorited listing
- **THEN** the state stays favorited with no duplicate count

#### Scenario: Private list
- **WHEN** another user views the favoriter's profile
- **THEN** no favorites list is shown

### Requirement: View counts are honest and non-deduplicated
Opening a listing detail SHALL increment its view count once per request. The count MUST NOT claim
unique visitors.

#### Scenario: Repeat views
- **WHEN** the same user opens a detail twice
- **THEN** the count increases twice

### Requirement: Safety notices and transaction-payment invariant
Every priced listing SHALL display a plain-language notice that Bytescape does not process the
buyer–seller transaction, escrow, or buyer protection, and that users settle payment and exchange
themselves. The only payment Bytescape accepts is the flat posting fee in a fee-bearing category; the
system MUST NOT present checkout for goods, shipping, or any transaction between users.

#### Scenario: Priced listing detail
- **WHEN** a visitor views a listing with a price
- **THEN** the no-transaction-payment/safety notice is visible in the detail view

#### Scenario: No goods checkout affordance
- **WHEN** any listing is rendered
- **THEN** no button offers to pay for, buy, or ship the listed item through the platform

#### Scenario: Posting fee disclosure
- **WHEN** a fee-bearing category is selected in the composer
- **THEN** the flat fee, currency, and that it is a platform posting charge (not a payment for the
  item) are shown before checkout

### Requirement: Editing a listing
The owner SHALL be able to edit title, description, price (when the category allows one), location,
tags and images while the listing is active. An edit SHALL update the protocol record and the index,
and SHALL federate an `Update` to followers/instances. Editing MUST NOT charge again, and MUST NOT
reset the expiry window unless the owner explicitly renews.

#### Scenario: Price change
- **WHEN** the owner changes a For Sale price
- **THEN** the detail view and federated object show the new price, with no second fee

#### Scenario: Edit after withdrawal
- **WHEN** the owner tries to edit a withdrawn or expired listing
- **THEN** the edit is rejected until the listing is renewed/re-published

#### Scenario: Edit federation
- **WHEN** an active listing is edited and the author has AP followers
- **THEN** an `Update` activity carries the new content

### Requirement: Self-labels and sensitive media
A listing SHALL support author self-labels for sensitive/adult content, and listing media SHALL obey
the viewer's NSFW preference exactly as feed content does.

#### Scenario: Adult listing
- **WHEN** the author self-labels a listing as adult and the viewer's preference is `exclude`
- **THEN** the listing is omitted from browse and Home for that viewer

#### Scenario: Blur preference
- **WHEN** the viewer's preference is `blur`
- **THEN** the listing media is blurred behind a reveal

### Requirement: Shareable listing links
Every listing SHALL have a stable public URL that deep-links to its detail view for signed-out
visitors, with actions prompting sign-in. Sharing SHALL NOT expose the owner's private data.

#### Scenario: Share link
- **WHEN** the owner shares a listing URL
- **THEN** a signed-out recipient sees the listing detail and a sign-in prompt on actions

#### Scenario: Withdrawn link
- **WHEN** a shared listing has been withdrawn or expired
- **THEN** its URL shows an honest unavailable state, not a generic error

### Requirement: Duplicate and repost control
The system SHALL detect an identical active listing by the same author (same category, title and
description within a short window) and SHALL reject or merge the duplicate rather than allow
unlimited reposts. Reposting after expiry SHALL be allowed through the normal (fee-bearing) flow.

#### Scenario: Double submit
- **WHEN** the same author submits the same listing twice in quick succession
- **THEN** only one listing is created (or the second is rejected with an explanation)

#### Scenario: Repost after expiry
- **WHEN** the owner reposts an expired listing
- **THEN** it is treated as a new publication

### Requirement: Unpaid drafts expire
Local drafts that are never paid SHALL expire after 7 days and be purged with their uploaded media.
No protocol record is created for an expired draft.

#### Scenario: Abandoned draft
- **WHEN** a paid-category draft is left unpaid for 7 days
- **THEN** the draft and its staged media are removed and nothing is published

### Requirement: Account deletion removes listings
Deleting an account SHALL delete the account's listing records from its repository, remove index rows,
favorites and drafts, and federate retractions, consistent with `account-lifecycle`.

#### Scenario: Delete account with listings
- **WHEN** a user deletes their account
- **THEN** their listings disappear from Classifieds and remote consumers receive retractions

### Requirement: Accessible and responsive listing surfaces
Listing cards, the detail modal, the composer and the map/list toggle SHALL be keyboard-operable with
visible focus, labelled controls, modal semantics (`role="dialog"`, `aria-modal`, labelled title), and
usable layouts at mobile, tablet and desktop widths.

#### Scenario: Keyboard browse
- **WHEN** a keyboard-only user opens a listing card
- **THEN** focus enters the modal, Escape closes it, and focus returns to the originating card

#### Scenario: Mobile composer
- **WHEN** the composer is used at 390 px width
- **THEN** every field and action remains reachable and the post-type choice is legible

### Requirement: Reporting is available from day one
Every listing and every seller SHALL expose a report action that files a report through the
trust-safety capability with the listing URI and reason. Reporting MUST NOT require the reporter to
be the buyer or the owner.

#### Scenario: Report a listing
- **WHEN** a signed-in user reports a listing
- **THEN** a report is filed with the listing URI, reason, and reporter, and the reporter sees a
  confirmation

#### Scenario: Signed-out report
- **WHEN** a signed-out visitor selects report
- **THEN** they are prompted to sign in and the listing is not silently left unreportable

### Requirement: Listing notifications
The system SHALL emit listing-related notifications through the notifications capability: inquiry
received (chat message referencing a listing), expiry warning (7 days), payment receipt, payment
failure/refund, and moderation outcome for a reported listing. Notifications MUST NOT include private
message bodies or payment card data.

#### Scenario: Inquiry notification
- **WHEN** a buyer contacts a seller about a listing
- **THEN** the seller receives an inquiry notification that links to the conversation and listing

#### Scenario: Expiry warning
- **WHEN** a listing is 7 days from expiry
- **THEN** the owner receives a warning with a renew action

#### Scenario: Refund notice
- **WHEN** a posting fee is refunded
- **THEN** the owner receives a notification and the ledger reflects it

### Requirement: Export includes listing state
The account data export SHALL include the user's favorites, drafts, and payment ledger/receipts, in
addition to the protocol records that already live in their repository.

#### Scenario: Export after selling
- **WHEN** a user exports their data
- **THEN** the archive includes their listing-related local state and receipts, and does not expose
  another user's private data

### Requirement: v1 exchange retirement
When this change ships, the legacy `/api/exchange/*` routes, `exchange_*` tables, `exchangeApi`
client and `ExchangeScreen` SHALL be removed. Existing v1 rows SHALL be exported once before the
tables are dropped; no v1 row is migrated into a user's protocol repository.

#### Scenario: Legacy routes are gone
- **WHEN** a client calls a removed `/api/exchange/*` endpoint
- **THEN** it receives 404, not a second listing system

#### Scenario: Export is preserved
- **WHEN** the account export runs after retirement
- **THEN** it no longer references removed exchange tables and still produces a valid archive
- **AND** the one-time v1 export artifact is retained by the operator

### Requirement: Flat posting fee on fee-bearing categories
A fee-bearing category SHALL require a flat posting fee, configurable per category and displayed in
the composer before submission. Categories that do not require a fee MUST NOT prompt for payment.
The fee SHALL be collected by a hosted payment provider; Bytescape MUST NOT receive or store card
data. The fee is a platform posting charge and is separate from the item's price.

#### Scenario: Fee-bearing category
- **WHEN** the owner submits a listing in For Sale, Housing, Jobs, Gigs, or Services at the default
  configuration
- **THEN** a checkout step for the configured flat fee is required before publication

#### Scenario: Free category
- **WHEN** the owner submits a listing in Free, Community, Musicians, or ISO
- **THEN** no checkout step appears and no charge is made

#### Scenario: Fee change by the operator
- **WHEN** the operator changes a category's fee or free/paid flag
- **THEN** the composer and API use the new value without a client release

### Requirement: Publication only after confirmed payment
A paid listing SHALL remain a local draft until a signed provider webhook confirms payment. Webhook
processing SHALL be idempotent and replay-safe, and the resulting protocol record write SHALL be
retried on failure. A payment that cannot be matched to a draft MUST NOT publish anything and SHALL
be surfaced for reconciliation.

#### Scenario: Free-category publish
- **WHEN** the owner submits a valid listing in a category that requires no fee
- **THEN** the record is written and the listing becomes active without a payment step

#### Scenario: Paid-category draft
- **WHEN** the owner submits a valid listing in a fee-bearing category
- **THEN** the listing stays a local `pending_payment` draft and no protocol record exists until
  payment is confirmed

#### Scenario: Abandoned payment
- **WHEN** the owner closes checkout without paying
- **THEN** no protocol record exists, the draft is retained locally for retry, and nothing is
  published or charged

#### Scenario: Successful payment
- **WHEN** the provider confirms payment for a draft
- **THEN** the record is written once, the listing becomes active, and the receipt is linked

#### Scenario: Replayed webhook
- **WHEN** the same payment event arrives twice
- **THEN** exactly one record and one active listing exist

#### Scenario: Publish failure after payment
- **WHEN** the provider confirms payment but the record write fails
- **THEN** the draft is retried, the buyer-facing state is pending rather than active, and the
  operator sees the failure

#### Scenario: Unmatched payment
- **WHEN** a payment arrives without a matching draft
- **THEN** nothing is published and the payment is flagged for reconciliation

### Requirement: Refunds and receipts
The system SHALL issue a receipt for every fee and SHALL support automatic refunds for a failed
publication or duplicate charge. Change-of-mind and moderation removal are not automatically
refundable and SHALL follow the published policy. Every refund SHALL be recorded in the payment
ledger.

#### Scenario: Failed publication refund
- **WHEN** a paid draft cannot be published after the retry policy
- **THEN** the charge is refunded automatically and the ledger records it

#### Scenario: Receipt
- **WHEN** a payment succeeds
- **THEN** the owner can retrieve a receipt showing the platform fee and its tax treatment

### Requirement: No transaction processing
Bytescape MUST NOT process, hold, route, or settle the buyer–seller payment for the listed item, and
MUST NOT offer escrow or buyer protection. The posting fee is the only money the platform handles.

#### Scenario: Item purchase
- **WHEN** a buyer and seller agree on a sale
- **THEN** payment happens between them off-platform and Bytescape records nothing about it
# Spec Delta — classifieds/federation

## Purpose

Cross-network classifieds: read flohmarkt and other FEP-0837 software through ActivityPub,
publish Bytescape listings so those networks can read them, and index AT Protocol marketplace
records from other apps without writing their namespaces.

## ADDED Requirements

### Requirement: Inbound FEP-0837 listings
An inbound ActivityPub `Create{Note}` whose object carries a `Proposal` attachment SHALL be indexed
as a classified listing. The mapping SHALL be: `name` → title, `content` → description,
`proposal.purpose` → intent (`offer`/`request`), `proposal.reciprocal.resourceQuantity.hasNumericalValue`
→ price text, `proposal.reciprocal.resourceConformsTo` → currency URL, `proposal.location` (AS2
`Place`) → location, `Document` attachments → images, `Hashtag` tags → tags, and the Note id →
listing URI.

#### Scenario: flohmarkt item is ingested
- **WHEN** a followed flohmarkt actor publishes an item as `Note` + `Proposal`
- **THEN** the listing appears in Classifieds with its title, price, currency, images, location and
  hashtags, attributed to the remote actor

#### Scenario: Non-market note is not a listing
- **WHEN** an ActivityPub `Note` has no `Proposal` attachment and no flohmarkt payload
- **THEN** it is ingested as ordinary feed content and never as a listing

### Requirement: Legacy flohmarkt payload fallback
When a `Proposal` attachment is absent but the Note carries a `flohmarkt:data` object, the indexer
SHALL read price, currency, name, description and coordinates from that object. When both are
present, the `Proposal` SHALL win.

#### Scenario: Older flohmarkt instance
- **WHEN** an older instance publishes only `flohmarkt:data`
- **THEN** the listing is still indexed with price and coordinates

### Requirement: Inbound updates and deletions
`Update` and `Delete` activities for an already-indexed listing SHALL update or remove the derived
index row. A delete MUST NOT be treated as a moderation action by Bytescape; it is the author
withdrawing their own record.

#### Scenario: Remote author deletes a listing
- **WHEN** an AP `Delete` for an indexed listing arrives
- **THEN** the listing disappears from browse and its index row is removed, while any local chat
  messages about it remain

#### Scenario: Remote price update
- **WHEN** an AP `Update` changes the price
- **THEN** the listing detail shows the new price and a stale cached copy is not served

### Requirement: Inbound deduplication and identity
Ingestion SHALL be idempotent per object id and MUST NOT create duplicate listings when the same
object arrives through the inbox, a public timeline pull and a backfill. The remote actor identity
SHALL be stored with the listing.

#### Scenario: Same object from two paths
- **WHEN** the same flohmarkt item arrives via inbox and via the public-feed puller
- **THEN** exactly one listing exists

### Requirement: Outbound FEP-0837 publication
A public Bytescape listing SHALL be published as `Create{Note}` with a `Proposal` attachment, images
as `Document` attachments, hashtags as `Hashtag` tags, and a `flohmarkt:data` compatibility object.
The Note SHALL address the public collection and the author's followers. A sold, withdrawn, or
expired listing SHALL publish an `Update` (status change) or `Delete` according to the author's
action, and expiry SHALL publish the same retraction.

#### Scenario: flohmarkt reads a Bytescape listing
- **WHEN** a Bytescape author publishes a listing
- **THEN** a FEP-0837 consumer can read the title, price, currency, location and images from the
  published Note

#### Scenario: Withdrawal federates
- **WHEN** the author withdraws a listing
- **THEN** followers and instance inboxes receive the retraction and remote views stop showing it

### Requirement: Agreement negotiation is out of scope
Bytescape SHALL NOT implement FEP-0837 `OfferAgreement`, `AcceptAgreement`, or bid flows in this
change. Inbound agreement activities SHALL be ignored without error. Contact SHALL remain a direct
message.

#### Scenario: Inbound agreement is ignored
- **WHEN** a remote actor sends `OfferAgreement`
- **THEN** no state changes, the activity is logged, and the listing remains published

### Requirement: Inbound expiry and staleness
Inbound listings SHALL be hidden when the source declares an end (`endTime`, `validUntil`, or the
source app's status), when a `Delete` arrives, or after 90 days without an update. Staleness MUST be
evaluated in the index; the remote record is never modified.

#### Scenario: Remote listing with an end time
- **WHEN** a flohmarkt listing carries `endTime` in the past
- **THEN** it is not shown in browse or Home

#### Scenario: Silent remote listing
- **WHEN** an inbound listing has not been observed or updated for 90 days
- **THEN** it is treated as stale and hidden, with the source retained for audit

### Requirement: Outbound expiry and renewal
Expiry of a local listing SHALL retract its AP projection (`Delete` of the Note) while leaving the AT
record intact; renewal SHALL publish it again with the new window.

#### Scenario: Expired local listing federates retraction
- **WHEN** a federated local listing expires
- **THEN** the AP audience receives a `Delete` and the AT record remains in the author's repo

#### Scenario: Renewal republishes
- **WHEN** the owner renews
- **THEN** the listing is published to the AP audience again

### Requirement: Read-only AT Protocol marketplace adapters
Bytescape SHALL index records from a fixed allowlist of external marketplace lexicons:
`app.openmkt.marketplace.listing`, `community.gifthood.listing`, `community.buynothing.listing`,
`us.off-the-clock.listing`, `camera.swap.listing`, and `org.swappulse.tradeListing`. Each adapter
SHALL map the record's title, description, price (when present), category, images, location
representation and status into the same listing read model, tagged with its source lexicon.

#### Scenario: openmkt listing is discoverable
- **WHEN** an openmkt listing exists and matches the viewer's sources
- **THEN** it is browsable in Classifieds with an “Open Market” provenance label and a link to its
  canonical record

#### Scenario: gifthood geohash precision
- **WHEN** a gifthood listing carries a geohash
- **THEN** Bytescape truncates it to 6 characters before indexing or display and never exposes a
  finer precision

#### Scenario: Unknown lexicon is not a listing
- **WHEN** an AT record's collection is not on the allowlist
- **THEN** it is not treated as a classified listing

### Requirement: No foreign-namespace writes
Bytescape MUST NOT write records into `app.openmkt.*`, `community.gifthood.*`, or any other external
marketplace namespace. Favorite, report and contact interactions on an external listing SHALL be
stored in Bytescape's own state, or performed against its canonical app where the protocol allows,
never by rewriting the foreign record.

#### Scenario: Favorite an external listing
- **WHEN** a user favorites an openmkt listing
- **THEN** the favorite is stored locally and the external record is unchanged

### Requirement: Provenance and honest attribution
Every non-Bytescape listing SHALL display a source label and a link to its canonical record. Failures
to fetch a remote record MUST NOT block the rest of the browse list; the affected row is hidden with
the failure logged.

#### Scenario: Broken remote record
- **WHEN** one indexed external listing's source is unavailable
- **THEN** other listings render normally and the broken row is omitted

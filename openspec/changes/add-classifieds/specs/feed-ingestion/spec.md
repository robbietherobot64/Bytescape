# Spec Delta — feed-ingestion

## ADDED Requirements

### Requirement: Classified listings classify as market
A classified listing SHALL classify as content type `market` regardless of its media shape. On the
AT Protocol this means any allowlisted marketplace collection NSID; on ActivityPub this means a
`Note` carrying a FEP-0837 `Proposal` attachment or a legacy `flohmarkt:data` object. Classification
MUST NOT depend on the author's display text or on the presence of images.

#### Scenario: flohmarkt Note with images
- **WHEN** an AP `Note` with a `Proposal` attachment and image Documents is ingested
- **THEN** its content type is `market`, and the Marketplace type filter can select it

#### Scenario: AT listing record
- **WHEN** a `com.bytescape.exchange.listing` or allowlisted external listing record is indexed
- **THEN** its content type is `market`

### Requirement: Listings enter Home only through the viewer's sources
A listing SHALL be eligible for the unified Home feed only when it matches one of the viewer's
sources: a followed author, a subscribed feed topic, or a subscribed hashtag. Listings MUST NOT
appear in Home through a network/recency fallback and MUST NOT be promoted into Home.

#### Scenario: Subscribed hashtag matches
- **WHEN** a listing carries a hashtag the viewer subscribes to
- **THEN** it may appear in Home with that hashtag's provenance chip

#### Scenario: Unmatched listing stays in Classifieds
- **WHEN** a listing matches none of the viewer's sources
- **THEN** it is absent from Home and remains reachable in the Classifieds section

#### Scenario: Sold listing is withdrawn from Home
- **WHEN** a listing that appeared in Home is marked sold or expires
- **THEN** it no longer appears in Home on the next page load

### Requirement: AP marketplace notes keep their structure
When an AP `Note` is a marketplace object, ingestion SHALL preserve the `Proposal` fields needed by
the classifieds read model (title, price, currency, location, images, hashtags) rather than reducing
it to plain text and embedded media.

#### Scenario: Price survives ingestion
- **WHEN** a flohmarkt Note is indexed
- **THEN** the classifieds record carries its price and currency, not just the Note's rendered HTML

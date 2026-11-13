# Spec Delta — events/browse

## Purpose

The read surface of Events: listing, search, and detail — anonymous, identical
on the standalone site and the main Bytescape app because both mount the same
UI package against the same API.

## ADDED Requirements

### Requirement: Event listing with status tabs
The browse surface SHALL list events in **Upcoming** (start time ascending) and
**Past** (start time descending) groupings plus an **All** view, each with
cursor pagination. The first page SHALL render without requiring sign-in.

#### Scenario: Anonymous first load
- **WHEN** a visitor opens events.bytescape.social logged out
- **THEN** upcoming events render from the public read API with no auth error

#### Scenario: Pagination continues
- **WHEN** the user reaches the end of a page
- **THEN** loading more continues the same ordering without gaps or duplicates

### Requirement: Search and filters
Users SHALL be able to search events by text (name/description) and filter by
date range and location. Filters compose with the status tab and never degrade
to unindexed scans (see events/ingestion indexing requirement).

#### Scenario: Text search
- **WHEN** a user searches "climate"
- **THEN** events whose name or description matches appear, including matches
  that contain no `#hashtag`

#### Scenario: Date range filter
- **WHEN** a user filters to a date range
- **THEN** only events overlapping that range are listed, in the active tab's
  order

### Requirement: Event detail
Each event SHALL have a detail surface showing: name, description, start/end
times in the viewer's local timezone, location (name/address as recorded),
mode (in-person/virtual/hybrid), status (rendering `cancelled`/`postponed`/
`rescheduled` distinctly from `scheduled`), original author with profile link,
image (from `uris` when present), RSVP counts, the viewer's own RSVP status
when known, and reaction/comment counts with the existing interaction UI.

#### Scenario: Full detail
- **WHEN** a user opens an event
- **THEN** all recorded fields above render, times converted to local time

#### Scenario: Cancelled event is honest
- **WHEN** an event's record status is `cancelled`
- **THEN** the detail (and its list card) visibly marks it cancelled — it is
  not presented as still scheduled

#### Scenario: Cross-linked event
- **WHEN** an event was created on atmo.rsvp
- **THEN** its detail links to its at-URI/source so users can open it in other
  apps

### Requirement: Identical content on both surfaces
The standalone site and the main app's Events tab SHALL serve the same data
from the same API with the same shared UI package: an event created or RSVPed
on either surface is immediately visible on the other.

#### Scenario: Create on standalone, view in app
- **WHEN** a user creates an event on events.bytescape.social
- **THEN** opening Events in the main Bytescape app shows that event

#### Scenario: Single component tree
- **WHEN** either surface renders browse or detail
- **THEN** it mounts the shared events UI package — behaviors do not diverge
  between the two

### Requirement: Listing performance
Browse SHALL serve the first page from the derived index with per-query bounds
consistent with the app's established feed latency expectations. Event author
handles are read from the cached DID→handle map; missing handles are filled by
one bounded, persisted batch (Bluesky `getProfiles`), never a serial per-author
fetch. Link previews are fetched per card on demand and cached server-side —
the list query itself performs no remote metadata fetches.

#### Scenario: Cold list stays bounded
- **WHEN** the list endpoint runs cold
- **THEN** it answers from local indexed tables, with at most one bounded
  handle-resolution batch for missing authors (persisted for later requests);
  link-preview metadata is fetched per card, never by the list query

### Requirement: Post-style event cards with provenance and media
Each listing card SHALL read like a feed post: the event's text (title, date,
location, author, description) comes first; the description is clamped with a
**Read more** control when it overflows; and the media slot below the text
shows the event image when the record carries one, otherwise a link preview of
the event's external link. In an interest-filtered listing the card SHALL show
the interest(s) that surfaced it; the unfiltered "All events" view shows no
provenance chip.

#### Scenario: Interest-filtered card
- **WHEN** a viewer opens events with feed interests and an event matches the
  `tabletop` topic
- **THEN** its card carries a `Tabletop` chip above the text

#### Scenario: Image event
- **WHEN** the event record carries an image in `uris`
- **THEN** the card renders the image (16:9 cover) below the description and
  does not render a link preview

#### Scenario: Link-only event
- **WHEN** the event has no image but carries an external link
- **THEN** the card renders an OpenGraph link preview (title, description,
  thumbnail when available) below the description

#### Scenario: Long description
- **WHEN** the description does not fit the card
- **THEN** it is clamped and a **Read more** control expands and collapses it

#### Scenario: No media or link
- **WHEN** the event has neither an image nor a link
- **THEN** the card renders the text and metadata only

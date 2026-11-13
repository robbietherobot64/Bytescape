# Spec Delta — events/browse

## Purpose

The read surface of Events: listing, search, and detail — identical on the
standalone site and the main Bytescape app because both mount the same UI
package against the same API. Listings are source-scoped: they only surface
events matching one of the viewer's sources.

## ADDED Requirements

### Requirement: Event listing with status tabs
The browse surface SHALL list events in **Upcoming** (start time ascending) and
**Past** (start time descending) groupings plus an **All** view, each with
cursor pagination. The first page SHALL render without requiring sign-in.

#### Scenario: Anonymous first load
- **WHEN** a visitor opens events.bytescape.social logged out
- **THEN** the surface renders without an auth error and shows a sign-in
  prompt instead of events (an anonymous visitor has no sources)

#### Scenario: Pagination continues
- **WHEN** the user reaches the end of a page
- **THEN** loading more continues the same ordering without gaps or duplicates

### Requirement: Listings are source-only
Every listing (Home and each source tab) SHALL contain only events matching at
least one viewer source — a followed account's RSVP, a subscribed feed's topic
family, or a subscribed hashtag. An event matching no source SHALL NOT appear
in any listing; its deep link still opens the detail view.

#### Scenario: Unmatched events never surface
- **WHEN** an indexed event matches no followed RSVP, feed, or hashtag
- **THEN** it never appears in any listing

#### Scenario: Deep link still works
- **WHEN** a visitor opens the shared URL of an event that matches none of
  their sources
- **THEN** the detail view renders the event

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

### Requirement: Feed-style source tabs
Events SHALL expose Home / Following / Feeds / Hashtags above the toolbar,
mirroring the main feed's source categories. The status/search/filter bar sits
directly below the tabs; each tab paginates the same list component.

#### Scenario: Home is the union of the viewer's sources
- **WHEN** a viewer opens events
- **THEN** Home lists upcoming events matched by any of their sources —
  followed RSVPs, feed topic families, or hashtag families

#### Scenario: Signed out
- **WHEN** an anonymous visitor opens events
- **THEN** the listing shows a sign-in prompt instead of events (no source,
  no content), and the sources panel shows a sign-in prompt instead of an
  empty list

### Requirement: Following tab resolves followed RSVPs
The Following tab SHALL list events with a going or interested RSVP from an
account the viewer follows, using the latest RSVP per (event, author).

#### Scenario: Following resolves the graph
- **WHEN** a followed account RSVPs going or interested to an event
- **THEN** the Following tab lists that event

#### Scenario: Changed RSVP
- **WHEN** a followed account changes going to not going
- **THEN** the event no longer matches (the latest RSVP row wins)

### Requirement: Feeds tab matches subscribed topics
The Feeds tab SHALL list events whose derived topics match the topics of the
viewer's subscribed feeds.

#### Scenario: Feeds match topics
- **WHEN** the viewer subscribes to a Tabletop feed and an event's derived
  topics include `tabletop`
- **THEN** the Feeds tab lists that event

### Requirement: Hashtags tab matches the exact tag
The Hashtags tab SHALL list events whose name or description carries the
subscribed tag as an exact token — the hashtag form `#tag` or the bare word
`tag`, boundary-checked (`#cat` does not match `#cats`). A subscription SHALL
NEVER expand to its topic family. Event provenance chips SHALL use the same
matcher. (The bare-word form exists because indexed events usually carry tags
as words in their text, not as `#tag` body text.)

#### Scenario: Hashtags match the hashtag or the word
- **WHEN** the viewer follows `#tabletop` and an event's name or description
  contains `#tabletop` or the word `tabletop`
- **THEN** the Hashtags tab lists that event

#### Scenario: No family bleed
- **WHEN** the viewer follows `#astrophotography` and an event mentions only
  `#astronomy` (same topic family)
- **THEN** the Hashtags tab does NOT list that event

### Requirement: Source browsing panel
The right rail SHALL render the main feed's source search and **Your sources**
panel, populated from the viewer's following accounts, feed subscriptions,
and hashtag subscriptions as collapsible sections with counts. Selecting a row
SHALL open a source tab — the same interaction as the main feed — and scope
the listing to that one account, feed, or hashtag. Closing the source tab or
selecting Home SHALL clear the scope. The existing Your events panel SHALL
remain below.

#### Scenario: Source tab from the panel
- **WHEN** the viewer expands Feeds and selects Tabletop
- **THEN** a Tabletop source tab becomes active and the list shows only events
  whose topics match that feed

#### Scenario: Reset
- **WHEN** the viewer closes the Tabletop source tab
- **THEN** the scope clears, Home becomes active, and the list shows the whole
  upcoming index

### Requirement: Provenance names the matched source
Every listing card SHALL show at least one provenance chip naming why it is in
the list: a followed account's RSVP (**Following**), a subscribed feed's label,
or a subscribed hashtag's label. There is no fallback chip — chips name matched
sources only. A card SHALL show at most one feed chip and one hashtag chip —
multiple matches of the same kind SHALL NOT stack; the full source lists live
in the right rail.

#### Scenario: Multiple source kinds
- **WHEN** an event matches a subscribed feed and a subscribed hashtag
- **THEN** the card shows one feed chip and one hashtag chip

#### Scenario: No fallback
- **WHEN** an event would match no viewer source
- **THEN** it carries no chip and does not appear in the listing

### Requirement: Post-style event cards with media
Each listing card SHALL read like a feed post: the event's text (title, date,
location, author, description) comes first; the description is clamped with a
**Read more** control when it overflows; and the media slot below the text
shows the event image when the record carries one, otherwise a link preview of
the event's external link. Cards SHALL carry the source-provenance chips
defined above — never the old interest chips.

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

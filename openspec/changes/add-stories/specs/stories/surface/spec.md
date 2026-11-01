# Spec Delta — stories/surface

## Purpose

Defines the user-facing story surfaces: the stories rail in the feed column,
the full-screen viewer over a single unified card format (media stories and
text status cards alike), and the composer's media and text modes.

## ADDED Requirements

### Requirement: Stories rail placement and content
The Feed screen SHALL show a stories rail immediately below the
Home/Following/Feeds/Hashtags tab row and above the feed content. The rail is
bounded to the same width as the post column — the upper feed chrome, filters,
and the rail all align to the post width. The rail scrolls horizontally
within that width with arrow/scroll navigation to reach more author rings.
Its content is people-based (active stories and statuses from followed and
matched users) and constant across tabs in v1 — story topic filtering is
future work. The rail uses one unified card format with no kind sub-chips.

#### Scenario: Rail renders above feed content
- **WHEN** a user opens the Feed screen in any tab
- **THEN** the rail renders above the feed content with the same circle-based
  content regardless of active tab

#### Scenario: Rail bounded to post width
- **WHEN** the feed column renders
- **THEN** the rail, filters, and feed chrome share the post column width, and
  the rail's overflow rings are reachable by horizontal scroll or arrow
  navigation

#### Scenario: Nothing to show
- **WHEN** the circle has no active stories or statuses
- **THEN** the rail collapses to a single "Share a moment" composer affordance
  instead of an empty strip

### Requirement: Story groups and ordering
Stories and statuses SHALL be grouped by author as avatar rings, with unseen
groups visually distinct from seen groups. Within a group, pinned items come
first (most recent first among pinned), then unpinned items by recency. An
author's group holds their media story items and at most one status card
(status records are self-keyed). Expired and not-yet-active items never render.

#### Scenario: Author with mixed items
- **WHEN** an author has active media stories and an active status
- **THEN** their group holds both, viewable in order

#### Scenario: Pinned story stays visible
- **WHEN** an author has pinned a story (e.g., a show flyer) and posts newer
  stories
- **THEN** the pinned story leads their group while it is active

#### Scenario: Seen state
- **WHEN** a group's items have all been viewed
- **THEN** its ring shows the seen state

### Requirement: Status cards (statuses are stories)
Active `app.bsky.actor.status` records from followed and matched users SHALL
render as story cards in the rail and viewer: full-bleed background (chosen
color or image), the status text at reading size, author attribution and age,
an inline music player when a SoundCloud/Bandcamp link is embedded, and any
other embed rendered as a link card. They play, advance, and interact exactly
like media cards.

#### Scenario: Status plays as a card
- **WHEN** the viewer reaches a status item
- **THEN** it shows the text card with its background and auto-advances per
  its display duration like any other card

#### Scenario: Status from another app
- **WHEN** a followed user sets a status in any app (e.g., the Bluesky client)
- **THEN** it appears in their group here as a text card within the ingestion
  delay, with the default background (their chosen background is
  Bytescape-side presentation)

#### Scenario: Music embed renders
- **WHEN** a status carries a SoundCloud or Bandcamp link in its embed
- **THEN** the card shows an inline playable music embed in our viewer (link
  card in other apps)

#### Scenario: Mirror dedupe
- **WHEN** a status's text is identical to an active story by the same author
  (caption mirrored from that story)
- **THEN** the status card is suppressed in our rail and only the media card
  shows

### Requirement: Full-screen viewer
Tapping a story group SHALL open a full-screen viewer with per-card
auto-advance and a progress bar, skip-forward and rewind taps, an exit
affordance, and author attribution with item age. Media cards show media and
optional text; status cards show the text card form.

#### Scenario: Group playback
- **WHEN** the last item of a group finishes
- **THEN** the next unseen group begins, or the viewer exits if none remain

#### Scenario: Item expires mid-view
- **WHEN** an item expires while being viewed
- **THEN** it is skipped

### Requirement: Story interactions (post parity)
Every card — media stories and status cards alike — SHALL carry the same
interactions as regular posts: emoji reactions, reshare, and comments, through
the same mechanisms and UI patterns used on feed posts, targeted at the
underlying record. Counts and seen state are shown in the viewer.

#### Scenario: React to a card
- **WHEN** a viewer sends an emoji reaction on any card
- **THEN** it registers through the same reaction mechanism as posts and the
  card's reaction state updates

#### Scenario: Comment on a card
- **WHEN** a viewer opens comments on any card
- **THEN** the card's comment thread shows and the viewer can post a new
  comment

#### Scenario: Reshare a card
- **WHEN** a viewer reshares a card
- **THEN** it is reposted through the same reshare mechanism as posts and
  appears in followers' feeds as a story preview card linking to the item

### Requirement: Composer — media mode
The composer's media mode SHALL let the author pick media (one to six items),
optionally add text, choose a flexible lifetime (presets 24h / 7d, "Until
date…", optional scheduled start, or Never), optionally pin to front, and
publish a `com.bytescape.story`. It also mirrors the caption into the author's
status (24h) for cross-app visibility. Composition never creates feed posts.

#### Scenario: Publishing a media story
- **WHEN** the author publishes a media story
- **THEN** it appears in their own group and followers' rails within the
  ingestion delay, and their status is refreshed from its caption

#### Scenario: Flyer with custom end date
- **WHEN** the author publishes a show flyer with "Until date" set to the day
  after the show and pins it
- **THEN** the story stays live and first in their group until that date, then
  expires into the Vault archive

### Requirement: Composer — text mode (set status)
The composer's text mode SHALL be a low-effort rich status setter: text with
prompt chips, duration (1h / 4h / 24h), a background (color presets, image
presets, or upload), and an optional SoundCloud/Bandcamp music link. It writes
a self-keyed `app.bsky.actor.status` (a new status replaces the previous),
stores the background as Bytescape-side presentation, and carries the music
link in the record's official `embed` field.

#### Scenario: Publishing a status
- **WHEN** the author publishes a status
- **THEN** it appears as a text card in their own group and followers' rails,
  replaces any previous status of theirs, and expires per its duration

#### Scenario: Status replaces status
- **WHEN** the author publishes a new status while an earlier one is active
- **THEN** only the new status card remains, with the new background and
  embed

#### Scenario: Music link travels with the record
- **WHEN** the author embeds a SoundCloud or Bandcamp link
- **THEN** the published record's `embed` carries the link (visible as a link
  card in other apps) and our viewer plays it inline

#### Scenario: Uploaded background
- **WHEN** the author uploads a background image
- **THEN** the image is stored in app-controlled storage and rendered as the
  card background; it is not added to the public record

### Requirement: Honest empty state
Empty rails SHALL never show synthetic or re-labeled permanent posts as stories;
they invite story creation and, when imported contacts exist, inviting friends.

#### Scenario: Empty rail
- **WHEN** the rail has no story or status content
- **THEN** the user sees a creation affordance and optional friend-invite hint,
  never substitute content

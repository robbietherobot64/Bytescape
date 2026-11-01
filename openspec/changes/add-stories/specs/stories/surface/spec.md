# Spec Delta — stories/surface

## Purpose

Defines the user-facing story surfaces: the stories rail in the feed column, its
presence ring, the full-screen viewer, and the story composer.

## ADDED Requirements

### Requirement: Stories rail placement and content
The Feed screen SHALL show a stories rail immediately below the
Home/Following/Feeds/Hashtags tab row and above the feed content. Its content is
people-based (active stories from followed and matched users, plus the presence
ring) and constant across tabs in v1 — story topic filtering is future work.

#### Scenario: Rail renders above feed content
- **WHEN** a user opens the Feed screen in any tab
- **THEN** the rail renders above the feed content with the same circle-based
  content regardless of active tab

#### Scenario: Nothing to show
- **WHEN** the circle has no active stories and no active statuses
- **THEN** the rail collapses to a single "Share a moment" composer affordance
  instead of an empty strip

### Requirement: Sub-chips
The rail SHALL offer sub-chips `All · People · Live`: All shows story groups and
the presence ring, People only story groups, Live only the presence ring.

#### Scenario: Chip narrows content
- **WHEN** the user selects a sub-chip
- **THEN** the rail content narrows accordingly without leaving the Feed screen

### Requirement: Story groups and ordering
Stories SHALL be grouped by author as avatar rings, ordered by most recent
story first, with unseen groups visually distinct from seen groups. Expired
stories never render.

#### Scenario: Author with multiple stories
- **WHEN** an author has multiple active stories
- **THEN** their ring holds them as one tappable group, viewable in order

#### Scenario: Seen state
- **WHEN** a group's stories have all been viewed
- **THEN** its ring shows the seen state

### Requirement: Full-screen viewer
Tapping a story group SHALL open a full-screen viewer with per-story
auto-advance and a progress bar, skip-forward and rewind taps, an exit
affordance, and author attribution with story age. The viewer shows the
story's media, optional text, and the interaction bar.

#### Scenario: Group playback
- **WHEN** the last story of a group finishes
- **THEN** the next unseen group begins, or the viewer exits if none remain

#### Scenario: Story expires mid-view
- **WHEN** a story expires while being viewed
- **THEN** it is skipped

### Requirement: Story interactions (post parity)
Stories SHALL carry the same interactions as regular posts: emoji reactions,
reshare, and comments — the same mechanisms and UI patterns used on feed
posts, targeted at the story. Counts and seen state are shown in the viewer.

#### Scenario: React to a story
- **WHEN** a viewer sends an emoji reaction on a story
- **THEN** it registers through the same reaction mechanism as posts and the
  story's reaction state updates

#### Scenario: Comment on a story
- **WHEN** a viewer opens comments on a story
- **THEN** the story's comment thread (replies referencing the story) shows and
  the viewer can post a new comment

#### Scenario: Reshare a story
- **WHEN** a viewer reshares a story
- **THEN** it is reposted through the same reshare mechanism as posts and
  appears in followers' feeds as a story preview card linking to the story

### Requirement: Presence ring
The rail SHALL include a presence ring rendering active `app.bsky.actor.status`
records from followed users: avatar with status text preview, tap to view.
Expired statuses are excluded.

#### Scenario: Active status shows
- **WHEN** a followed user has an active status
- **THEN** their presence appears in the Live content and the ring honors the
  status's own expiry

#### Scenario: No statuses active
- **WHEN** no statuses are active
- **THEN** the presence ring is omitted and sub-chip Live hides

### Requirement: Composer
The composer SHALL let the author pick media (camera or gallery, one to six
items), optionally add text, choose a lifetime (24h / 7d / Never), and publish
a `com.bytescape.story` record to their repository. Composition never creates
feed posts.

#### Scenario: Publishing
- **WHEN** the author publishes
- **THEN** their story appears in their own rail group and followers' rails
  within the ingestion delay

#### Scenario: Lifetime shown before publish
- **WHEN** the author is about to publish
- **THEN** the chosen lifetime is visible and maps to `expiresAt` per
  stories/records

### Requirement: Honest empty state
Empty rails SHALL never show synthetic or re-labeled permanent posts as stories;
they invite story creation and, when imported contacts exist, inviting friends.

#### Scenario: Empty rail
- **WHEN** the rail has no story or status content
- **THEN** the user sees a creation affordance and optional friend-invite hint,
  never substitute content

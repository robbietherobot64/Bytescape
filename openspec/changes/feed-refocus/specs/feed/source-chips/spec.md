# Spec Delta — feed/source-chips

## Purpose

Source chips are the feed's transparency layer: every post truthfully shows which of the
*user's own* subscribed sources it matched, and acts as the primary navigation into
single-source views. They replace the removed category sidebar's discovery function.

## ADDED Requirements

### Requirement: Chips render the user's subscribed matching sources only
Every post in Home SHALL display chips for the subscribed sources that matched that
post — never the full set of global feeds the post appears in.

- **WHEN** a post matches two subscribed hashtags and one saved feed
- **THEN** those three sources render as chips on the post
- **WHEN** a post matches no explicit subscription beyond the follow relationship
- **THEN** it renders a single "Following" chip

### Requirement: Chip ordering by specificity
Chips SHALL be ordered most-specific first: niche/saved feed, then hashtag, then
Following.

- **WHEN** a post matches a saved feed, a hashtag, and a follow
- **THEN** chips render in that order

### Requirement: Chip overflow
At most a fixed number of chips SHALL render inline, with a "+N" indicator for the rest.

- **WHEN** a post matches more sources than the inline limit
- **THEN** the first chips in specificity order render, followed by "+N" revealing the
  remainder

### Requirement: Chip tap opens a single-source view
Tapping a chip SHALL open a single-source view showing all content types from that
source (ephemeral-tab mechanics in `feed/lens`), not only the tapped post's type.

- **WHEN** the user taps a hashtag chip on an image post
- **THEN** they see a view of that hashtag's feed including text, video, and image posts

### Requirement: Followed-sources list reachable in one tap
The list of the user's followed feeds, hashtags, and saved sources SHALL be reachable
in one action from Home, replacing the removed sidebar as the second entry point to
single-source views.

- **WHEN** the user wants to browse their subscriptions from Home
- **THEN** one tap opens the followed-sources list, from which any source's view opens

### Requirement: Sidebar removal
The Feed screen SHALL no longer present the category sidebar (Following / Feeds /
Hashtags / Communities / RSS columns) or its multi-select filtering model.

- **WHEN** the user loads the Feed screen
- **THEN** the blended feed occupies the surface; sidebar categories and multi-select
  filters are absent, their functions reachable via chips and the followed-sources list

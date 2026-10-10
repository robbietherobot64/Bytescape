# Spec Delta — feed/home

## Purpose

The blended Home feed is the single default surface of the Feed section: every subscribed
content type, every subscribed source, in one chronological stream with transparent
ordering rules — replacing the category-tab model this change removes.

## ADDED Requirements

### Requirement: Single blended chronological Home
The Feed screen SHALL present one blended feed as its default view, ordered
chronologically (newest first), containing all content formats (text, image, video,
quote, link) from all subscribed sources: follows, matched friends, hashtags, saved
feeds, and interest-bootstrapped subscriptions.

- **WHEN** a user opens the Feed screen
- **THEN** they see one continuous feed — no persistent category tabs and no
  format-based partitioning

### Requirement: Mutuals prioritized within the blend
Mutual follows SHALL be prioritized ahead of non-mutual content while preserving
recency ordering within each tier.

- **WHEN** the feed contains posts from both mutual follows and non-mutual sources
- **THEN** mutual posts appear before non-mutual posts of older timestamps, and
  within the mutual tier (and within the non-mutual tier) ordering remains chronological

### Requirement: Per-source cap on the initial load
No single subscribed source SHALL occupy more than a configurable share of the initial
Home load, so one prolific source cannot dominate before the user curates.

- **WHEN** one source accounts for more than the cap during the initial load
- **THEN** its excess posts are deferred to later pagination, and the cap applies only
  when other subscribed sources have content available

### Requirement: Deduplication across sources
A post matching multiple subscribed sources SHALL appear once, carrying the combined
provenance (see `feed/source-chips`).

- **WHEN** a post matches both a followed account and a subscribed hashtag
- **THEN** it renders once in Home with both provenance chips

### Requirement: Zero-friends fallback
A user with no follows or matched friends SHALL still receive a populated feed from
interest bootstrap and public discovery content.

- **WHEN** a new user has no follows and no matched friends
- **THEN** Home populates from their interest selections and discovery fallback rather
  than showing an empty surface

### Requirement: Starred sources rank above the rest
Content from starred sources SHALL be ordered ahead of non-starred content (mechanics
and caps in `feed/source-priority`).

- **WHEN** the user has starred sources with recent posts
- **THEN** those posts load before non-starred posts of older timestamps

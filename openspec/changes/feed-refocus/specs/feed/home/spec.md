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

### Requirement: Single unbiased ordering (revised 2026-10-11)
The feed is one integrated pool of all subscribed content — follows, feeds, and
hashtags — ordered solely by the active sort mode: New is pure recency, Popular
is pure engagement. No source class or relationship is prioritized by default;
personalization is a user setting, never an editorial force.

- **WHEN** the user selects New
- **THEN** the merged feed is ordered by timestamp across every source
- **WHEN** the user selects Popular
- **THEN** the merged feed is ordered by engagement score across every source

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

### Requirement: Stars mark favorites; prioritization is opt-in (revised 2026-10-11)
Starring a source marks it as a favorite and persists across sessions. Starred
content is NOT reordered into the feed by default — priority becomes an opt-in
user setting later; the default feed stays unbiased.

- **WHEN** the user stars a source
- **THEN** the star state persists and renders wherever the source's name appears

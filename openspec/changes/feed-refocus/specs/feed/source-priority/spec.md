# Spec Delta — feed/source-priority

## Purpose

Stars are the priority mechanism: binary, legible, with an obvious consequence (queue
skip), replacing deferred continuous sliders — with a flood guard for high-frequency
sources.

## ADDED Requirements

### Requirement: Star is binary and reversible
The user SHALL be able to star or unstar any subscribed source, and the setting SHALL
persist across sessions. No slider or continuous weighting SHALL be exposed.

- **WHEN** the user stars a source
- **THEN** the star state persists after reload and the source renders with a star
  indicator wherever its name appears (chips, followed-sources list, lens headers)

### Requirement: Starred sources skip the queue
Posts from starred sources SHALL be ordered ahead of non-starred posts in Home,
following the same tiered-chronological model as mutuals prioritization.

- **WHEN** a starred source and a non-starred source both have recent posts
- **THEN** the starred source's posts load first, chronological within the starred tier

### Requirement: Soft cap against flooding
A starred high-frequency source SHALL NOT exceed a configurable share of the initial
Home load while other subscribed sources have content — the bulk-reposter guard.

- **WHEN** one starred source would supply more than the cap's share of the initial load
- **THEN** it is capped at that share, remainder deferred to later pagination, and
  other sources' content remains visible in the initial load

### Requirement: Unstar restores normal ordering immediately
- **WHEN** the user unstars a source
- **THEN** subsequent Home loads order that source's content by the standard rules
  without requiring further action

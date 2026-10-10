# Spec Delta — feed/lens

## Purpose

Two tab tiers below Home: ephemeral tabs (transient single-source views opened from
chips) and saved lenses (persistent, user-composed multi-source views). Lens *sharing*
is explicitly deferred to a follow-up change (see VISION feed decisions); this spec
covers ephemeral views and persistence only.

## ADDED Requirements

### Requirement: Ephemeral tabs are transient
A single-source view opened from a chip SHALL appear as an ephemeral tab: visually
lighter than Home, not persisted across sessions, and closable.

- **WHEN** the user opens a source view from a chip and then reloads the app
- **THEN** the ephemeral tab is gone and Home is the active surface

### Requirement: Pinning promotes ephemeral to saved
Inside an ephemeral view, a pin affordance SHALL promote it to a saved lens that
persists across sessions and appears in the saved-lens tier below Home.

- **WHEN** the user taps pin in an ephemeral source view
- **THEN** that view becomes a saved lens, survives reload, and is listed under Home in
  the tab tier
- **WHEN** the user taps pin on a source already saved
- **THEN** no duplicate lens is created

### Requirement: Lenses compose multiple sources
A saved lens SHALL be composable: the user can add further sources to an existing lens
so one lens presents several sources as a single persistent view.

- **WHEN** the user adds a hashtag to a lens built from a feed
- **THEN** the lens renders both sources' content in one view, deduplicated

### Requirement: Lens content obeys feed ordering rules
Lens views SHALL use the same ordering and dedup rules as Home (chronological, mutuals
and stars prioritized, per-source caps not applicable within a single lens).

- **WHEN** a lens contains posts from starred and non-starred sources
- **THEN** starred content ranks first, then chronological order, each post once

### Requirement: Tab tiers remain bounded
Home is always the first tab; saved lenses occupy a bounded persistent tier; ephemeral
tabs close on reload or explicit close — the persistent tab bar SHALL NOT accumulate
ephemeral entries over time.

- **WHEN** the user has opened many source views in a session
- **THEN** only Home and saved lenses remain after reload

# Proposal — feed-refocus

## Why

The built feed is a "better Bluesky feed" (Popular-first, category sidebar, multi-select
filters) — the exact attention-fragmenting tab model `VISION.md` identifies as Bluesky's
retention failure. This change commits to the VISION feed thesis: blend by default with
a chronological, trust-building Home; truthful provenance on every post; and filtering
expressed as chips → ephemeral tabs → saved lenses instead of persistent category tabs.
The feed roadmap slot (sequence step 2: "needs refocus toward where migrated life and
matched friends converge") is why now.

## What Changes

- **Home** becomes one blended feed, chronological by default, all formats, all
  subscribed sources, with per-source caps and existing dedup retained.
- Every post renders **source chips**: subscribed sources only, ordered by specificity
  (niche feed → hashtag → following), "+N" overflow treatment.
- Tapping a chip opens an **ephemeral tab** (all content types matching that source);
  pinning inside it promotes the view to a **saved lens** (persistent, shareable tier).
- **Stars** replace priority sliders: a starred source's posts skip the queue, subject to
  a soft cap so high-frequency bulk-reposters can't flood Home.
- **BREAKING (UX):** the category sidebar (Following/Feeds/Hashtags/Communities/RSS with
  multi-select filtering) is removed from the Feed screen; its functions move to chips,
  the followed-feeds list (one tap from Home), and ephemeral tabs.
- Interest bootstrap (onboarding → auto-subscribes) and zero-friends fallback are
  retained unchanged.

## Decision points — require confirmation before apply

| # | Question | Recommended | Alternative |
|---|---|---|---|
| D1 | Default ordering: chronological vs Popular-first | **Chronological default** (VISION; trust principle). Reverses the 2026-08-14 "Popular default" decision | Keep Popular default with chronological opt-in (Aug-14 decision stands) |
| D2 | Mutuals-first VIP ordering | **Keep** as ordering-within-chronological (mutuals sort first inside the time-ordered blend) | Drop for pure time-order (simpler; VISION doesn't mention it) |
| D3 | Scope of this change | **Feed-internal only** — chips/tabs/lenses inside the existing Feed screen; the 3-section (Profile/Feed/Community) shell rework becomes a separate change when Community has substance | Fold the App-shell rework into this change |

Each artifact below records the chosen option; if the recommendation is accepted, the
recommendation *is* the requirement.

## Capabilities

### New Capabilities

- `feed/home`: the blended Home feed — default ordering, per-source caps, dedup,
  zero-friends fallback.
- `feed/source-chips`: provenance chips on posts — chip data, ordering, overflow, and
  chip-tap → ephemeral view navigation.
- `feed/lens`: ephemeral tabs and saved lenses — transient/persistent tab tiers,
  pinning, lens persistence and sharing.
- `feed/source-priority`: stars — starring a source, queue-skip behavior, soft caps.

### Modified Capabilities

- None — no prior specs exist (this is the first change); sidebar removal is captured
  as requirements inside `feed/source-chips` and `feed/lens`.

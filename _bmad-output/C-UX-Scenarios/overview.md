# Bytescape — UX Scenarios Overview

**Project:** Bytescape
**Created:** 2026-06-14
**Method:** Whiteport Design Studio (WDS) — Scenario Suggestions (from existing documentation)

---

## Scenarios Summary

| # | Scenario | Priority | Persona | Pages | Focus |
|---|----------|----------|---------|-------|-------|
| 01 | Explorer's First Import | P1 | Curious Explorer | 8 | Import archive → populated feed |
| 02 | Explorer's Media Archive | P1 | Curious Explorer | 5 | Browse imported content, reshare memories |
| 03 | Explorer's Quick Look | P1 | Curious Explorer | 2 | Interest picker → populated feed in 60s |
| 04 | Exile's Social Graph Restoration | P1 | Digital Exile | 5 | Add import → map connections → follow |
| 05 | Tired's Unified Timeline | P1 | Fediverse Tired | 3 | Link accounts → unified feed → cross-post |
| 06 | Pioneer's Discovery | P2 | Fediverse Pioneer | 4 | Link account → explore features → customize profile |
| 07 | Tired's Community Hub | P2 | Fediverse Tired | 4 | Browse forums → join community → participate |
| 08 | Exile's Private Line | P2 | Digital Exile | 2 | Open DMs → send E2EE message |
| 09 | Pioneer's Event Scene | P3 | Fediverse Pioneer | 3 | Browse events → RSVP or create |
| 10 | Pioneer's Marketplace | P3 | Fediverse Pioneer | 3 | Browse listings → buy or sell |
| 11 | Account Lifecycle | P3 | Digital Exile | 1 | Delete account cleanly |

---

## Priority 1 Scenarios (Must Have)

These scenarios cover the critical path — the conversion moment when a new user first experiences Bytescape proving its value.

### 01: Explorer's First Import
The highest-stakes scenario. A new user imports their archive and sees their history become a living social graph. Three onboarding paths: Import (high commitment), Link Account (medium), or Pick Interests (low). All paths converge on a populated feed. No one gets an empty experience.

### 02: Explorer's Media Archive
Import isn't just posts — it's media, reshares, and connections. Users browse their imported content, reshare memories to the fediverse, and see their social graph restored. Import fidelity target: 100%.

### 03: Explorer's Quick Look
The lowest-commitment path. Pick 3+ interests (preset or custom), see a populated feed within 60 seconds. No empty feeds, ever.

### 04: Exile's Social Graph Restoration
Adding another import from settings. Connections mapped to live accounts on the fediverse, PLUS RSS feeds for people not yet on the fediverse. The patchwork grows with each import.

### 05: Tired's Unified Timeline
Link Bluesky/Mastodon accounts, see all content in one feed, cross-post from one compose box. No app-switching.

---

## Priority 2 Scenarios (Consider)

### 06: Pioneer's Discovery
Discover innovative features starting with profile customization — drag-and-drop widgets, HTML/CSS editing, Neocities-level creative freedom.

### 07: Tired's Community Hub
Hierarchical forum directory with global community pool (no local/all distinction). Browse by topic, search, subscribe, participate.

### 08: Exile's Private Line
E2EE DMs that work as simply as texting. No key exchange ceremony.

---

## Priority 3 Scenarios (Defer)

### 09: Pioneer's Event Scene
Community events — browse, RSVP, create.

### 10: Pioneer's Marketplace
Buy, sell, trade within the fediverse.

### 11: Account Lifecycle
Clean, honest account deletion with data export.

---

## Key Design Decisions

1. **Three onboarding paths** — Import, Link Account, or Pick Interests. All converge on populated feed.
2. **Interest picker minimum** — Users cannot skip without selecting 3 interests. No empty feeds.
3. **Custom interests** — Type your own terms; searches hashtags or semantically matches posts.
4. **Deterministic matching** — Platform username linking, not fuzzy search.
5. **RSS feeds** — People not on the fediverse can still appear in feed via RSS subscriptions.
6. **Import fidelity target** — 100% perfect, improving over time.
7. **Imported posts are fully interactive** — Like, comment, reshare. Original engagement preserved.
8. **Forum directory** — Hierarchical by topic (default), sortable table (advanced). No local/all distinction. Global pool across instances.
9. **Profile customization** — Mobile: stacked cards with themes. Desktop: full drag-and-drop, HTML/CSS editor.
10. **Mobile-first for everything** except profile customization. Desktop differentiator is the profile editor.
11. **No granular user tracking** — Directional goals, not surveillance metrics.

---

## Persona Coverage

| Persona | Scenarios | Priority |
|----------|-----------|----------|
| Curious Explorer | 01, 02, 03 | P1 (3 scenarios) |
| Digital Exile | 04, 08, 11 | P1-P3 (3 scenarios) |
| Fediverse Tired | 05, 07 | P1-P2 (2 scenarios) |
| Fediverse Pioneer | 06, 09, 10 | P2-P3 (3 scenarios) |

---

## Onboarding Flow

```
Landing Page
├── Sign Up
│   ├── Welcome (3 paths)
│   │   ├── Import Archive (High commitment)
│   │   │   ├── Upload → Process → Results → Interest Picker → Feed
│   │   ├── Link Account (Medium commitment)
│   │   │   ├── OAuth → Interest Picker → Feed
│   │   └── Pick Interests (Low commitment)
│   │       └── Interest Picker → Feed
│   └── (Any path → Populated Feed)
└── Sign In
    └── Feed (already populated)
```

---

## Next Steps

- WDS-4 (UX Design): Design pages for Priority 1 scenarios first
- Implementation readiness check after WDS-4
- Sprint planning: Re-prioritize around Must Have features
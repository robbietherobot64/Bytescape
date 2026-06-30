# WDS Design Log

## Current
- **Phase 5: Agentic Development** — IN PROGRESS
  - All WDS design phases complete
  - 11 scenarios, 43 pages fully specified
  - Codebase tidy-up complete (Sprint 22: zero clippy warnings, zero risky unwraps)
  - Scenario 11 (Account Lifecycle) — DONE (Sprint 23)
  - Scenario 01 (Explorer's First Import) — DONE (Sprints 24-30)
    - 01.1 Landing Page — DONE (existing)
    - 01.2 Sign Up — DONE (existing)
    - 01.3 Welcome/First Session — DONE (Sprint 24-25)
    - 01.4 Import Upload/Walkthrough — DONE (Sprint 25-26)
    - 01.5 Import Processing — DONE (Sprint 26: streaming terminal display + discovery messages)
    - 01.6 Import Results — DONE (Sprint 28: hero stats, social graph matches, Follow All)
    - 01.7 Interest Picker — DONE (existing, 3-minimum gate added Sprint 24)
    - 01.8 Populated Feed — DONE (existing)
  - Cross-cutting features done: Notifications (Sprint 29), AccountsScreen polish (Sprint 30), Bluesky feed fix
  - Social graph reconstruction: contact parsing, two-way matching, auto-follow, archive identity extraction
  - Scenario 04 (Social Graph Restoration) — PARTIALLY DONE (Sprint 33)
    - RSS integration: YouTube/Reddit/Mastodon feeds working
    - FollowingScreen with source filter tabs
    - RSS items in main feed
    - **DEFERRED:** Instagram/Threads/Facebook RSS (requires RSS-Bridge integration on production server)
    - **DEFERRED:** Import-results compact page (04.3), Import-history page (04.4)

## Backlog
- [x] P1: Scenario 01 — Explorer's First Import — DONE
- [ ] P1: Scenario 02 — Explorer's Media Archive (5 pages)
- [ ] P1: Scenario 03 — Explorer's Quick Look (2 pages)
- [x] P1: Scenario 04 — Exile's Social Graph Restoration (5 pages) — PARTIALLY DONE (Sprint 33)
- [ ] P1: Scenario 05 — Tired's Unified Timeline (3 pages)
- [ ] P2: Scenario 06 — Pioneer's Discovery (4 pages)
- [ ] P2: Scenario 07 — Tired's Community Hub (4 pages)
- [ ] P2: Scenario 08 — Exile's Private Line (2 pages)
- [ ] P3: Scenario 09 — Pioneer's Event Scene (3 pages)
- [ ] P3: Scenario 10 — Pioneer's Marketplace (3 pages)

## Recently Completed (Sprint 26)
- Facebook HTML parser: complete rewrite using DOM traversal (div._a6-g)
- Facebook JSON parser: extracts data[*].post, attachments media/links
- Instagram HTML+JSON import with streaming terminal display
- Threads HTML+JSON import with streaming terminal display
- Link previews: OG metadata fetch endpoint + LinkPreview component
- Album label stripping, line break preservation, URL deduplication
- Comment duplicate filtering, birthday/life event skipping
- GIF/image URLs rendered as inline media
- Post source correctly shows facebook/instagram/threads
- Vault shows imported media from all platforms
- Performance: pre-compiled regexes, ZIP entry index, OS thread for sync parsing

## Design Loop Status

| Scenario | Page | Status | Date |
|----------|------|--------|------|
| 01-explorers-first-import | 01.1 Landing Page | specified | 2026-06-15 |
| 01-explorers-first-import | 01.2 Sign Up | specified | 2026-06-15 |
| 01-explorers-first-import | 01.3 Welcome / First Session | specified | 2026-06-15 |
| 01-explorers-first-import | 01.4 Import Upload | specified | 2026-06-15 |
| 01-explorers-first-import | 01.5 Import Processing | specified | 2026-06-15 |
| 01-explorers-first-import | 01.6 Import Results | specified | 2026-06-15 |
| 01-explorers-first-import | 01.7 Interest Picker | specified | 2026-06-15 |
| 01-explorers-first-import | 01.8 Populated Feed | specified | 2026-06-15 |
| 02-explorers-media-archive | 02.1 Profile Feed Page | specified | 2026-06-15 |
| 02-explorers-media-archive | 02.2 Post Detail | specified | 2026-06-15 |
| 02-explorers-media-archive | 02.3 Media Gallery | specified | 2026-06-15 |
| 02-explorers-media-archive | 02.4 Media Viewer | specified | 2026-06-15 |
| 02-explorers-media-archive | 02.5 Memory Reshare | specified | 2026-06-15 |
| 03-explorers-quick-look | 03.1 Interest Picker | specified | 2026-06-15 |
| 03-explorers-quick-look | 03.2 Populated Feed | specified | 2026-06-15 |
| 04-exiles-social-graph | 04.1 Import Upload (Settings) | specified | 2026-06-15 |
| 04-exiles-social-graph | 04.2 Import Processing | specified | 2026-06-15 |
| 04-exiles-social-graph | 04.3 Import Results | specified | 2026-06-15 |
| 04-exiles-social-graph | 04.4 Import History | specified | 2026-06-15 |
| 04-exiles-social-graph | 04.5 Following List | specified | 2026-06-15 |
| 05-tireds-unified-timeline | 05.1 OAuth Callback | specified | 2026-06-15 |
| 05-tireds-unified-timeline | 05.2 Unified Feed | specified | 2026-06-15 |
| 05-tireds-unified-timeline | 05.3 Compose Post | specified | 2026-06-15 |
| 06-pioneers-discovery | 06.1 Linked Accounts | specified | 2026-06-15 |
| 06-pioneers-discovery | 06.2 Unified Feed | specified | 2026-06-15 |
| 06-pioneers-discovery | 06.3 Own Profile | specified | 2026-06-15 |
| 06-pioneers-discovery | 06.4 Profile Editor | specified | 2026-06-15 |
| 07-tireds-community-hub | 07.1 Forums Tab | specified | 2026-06-15 |
| 07-tireds-community-hub | 07.2 Forum Hierarchy | specified | 2026-06-15 |
| 07-tireds-community-hub | 07.3 Thread Detail | specified | 2026-06-15 |
| 07-tireds-community-hub | 07.4 Community Feed | specified | 2026-06-15 |
| 08-exiles-private-line | 08.1 DM List | specified | 2026-06-15 |
| 08-exiles-private-line | 08.2 DM Conversation | specified | 2026-06-15 |
| 09-pioneers-event-scene | 09.1 Events Tab | specified | 2026-06-15 |
| 09-pioneers-event-scene | 09.2 Event Detail | specified | 2026-06-15 |
| 09-pioneers-event-scene | 09.3 Event Creation | specified | 2026-06-15 |
| 10-pioneers-marketplace | 10.1 Exchange Listings | specified | 2026-06-15 |
| 10-pioneers-marketplace | 10.2 Listing Detail | specified | 2026-06-15 |
| 10-pioneers-marketplace | 10.3 Create Listing | specified | 2026-06-15 |
| 11-account-lifecycle | 11.1 Account Deletion | specified | 2026-06-15 |

## Completed
- Phase 0: Alignment Sign-off — Completed 2026-06-14
- Phase 1: Project Brief — Skipped (PRD serves as brief)
- Phase 2: Trigger Mapping — Completed 2026-06-14
- Phase 3: UX Scenarios — Completed 2026-06-14
- Phase 4: UX Design — All 11 scenarios, 43 pages specified 2026-06-15

## Log
- 2026-06-14: Trigger Map complete with 4 personas, 8 driving forces, feature impact analysis
- 2026-06-14: 11 scenarios outlined with 43 pages total
- 2026-06-14: Account deletion promoted to P0 trust requirement
- 2026-06-14: RSS feeds for social graph reconstruction documented
- 2026-06-14: Interest picker 3-minimum gate documented
- 2026-06-14: Community directory design: hierarchical (default) + sortable table (advanced), no local/all distinction
- 2026-06-15: All 11 scenarios, 43 pages specified in Dream mode
- 2026-06-17: Sprint 22 (codebase tidy-up) complete — zero clippy, zero unwraps, code-split frontend
- 2026-06-17: 28 stale kanban cards archived, board clean
- 2026-06-17: ROADMAP.md updated to reflect WDS-0–4 completion
- 2026-06-17: Phase 5 Agentic Development begins
- 2026-06-18: Sprint 23 (Account Lifecycle P0) complete — migrations, export endpoint, spec-compliant delete UI
- 2026-06-18: Sprint 24 (Welcome/First Session 01.3) complete — 3-path onboarding, interest picker gate
- 2026-06-18: Sprint 25 (Import/Connect Walkthroughs 01.4) complete — custom walkthrough screens, Meta DYI guide, Threads support
- 2026-06-23: Sprint 26 (Facebook Parser Rework) complete — video/link extraction, metadata cleaning, SSE streaming, album/photo/video HTML
- 2026-06-23: Sprint 27 (Social Graph Reconstruction) complete — contact parsing, archive identities, two-way matching, auto-follow
- 2026-06-23: Sprint 28 (Import Results Screen) complete — hero stats, social graph discovery, Follow All
- 2026-06-23: Sprint 29 (Notifications) complete — bell icon, red badge, social graph match alerts, Bluesky feed fix
- 2026-06-23: Sprint 30 (AccountsScreen Polish) complete — OAuth for Bluesky, streaming import, delete modal, RSS removed
- 2026-06-23: Scenario 01 (Explorer's First Import) FULLY COMPLETE — all 8 pages implemented and tested
# Tasks — feed-refocus

## 1. Decision gates (before apply)

- [x] 1.1 Confirm D1 (chronological default), D2 (mutuals kept as ordering-within),
      D3 (feed-internal scope) with the user — recommendations in proposal.md are
      assumed until overridden

## 2. Backend — provenance and caps

- [x] 2.1 Add `matched_sources[]` (label, kind, rank) to the combined-feed response struct
- [x] 2.2 Tag origin at existing fetch points: hashtag matches, following fetch, feed
      generator fetches, starred sources (no new queries)
- [x] 2.3 Implement per-source initial-load cap in seed assembly (configurable constant,
      30% initial page default, only when other sources have content)
- [x] 2.4 `cargo check` green + endpoint smoke: seed feed returns `matched_sources`
      for multi-source posts

## 3. Chips UI

- [x] 3.1 `PostChip` component: specificity ordering, inline limit + "+N" reveal,
      star indicator, "Following" fallback
- [x] 3.2 Wire chip row into `PostCard` (media-first render paths untouched)
- [x] 3.3 Followed-sources panel: one tap from Home — list + search/add (relocated from
      sidebar), opens any source view
- [x] 3.4 `tsc` + `vite build` green

## 4. Ephemeral tabs and saved lenses

- [x] 4.1 Feed-local tab strip: Home (always first) / saved-lens tier / ephemeral tier
- [x] 4.2 Chip tap opens ephemeral view of that source, all content types
- [x] 4.3 Pin affordance promotes ephemeral → saved lens; localStorage persistence keyed
      by identity (`bytescape.feedPrefs.v1`); no duplicate lens on re-pin
- [x] 4.4 Lens composition: add/remove sources into one lens view, deduplicated
- [x] 4.5 Reload behavior: ephemeral tabs gone; Home + lenses persist

## 5. Stars

- [x] 5.1 Star/unstar toggle on sources (chips + followed-sources panel)
- [x] 5.2 Star persistence in same prefs schema; indicator renders wherever source names appear
- [x] 5.3 Merge tier order: starred → mutuals → rest, chronological within tiers
- [x] 5.4 Flood cap: starred high-frequency source capped at share of initial load

## 6. Sidebar removal

- [x] 6.1 REVISED BY USER (2026-10-11): sidebar STAYS as the source-selection section — removed only the AP-era platform select + Communities category; SourcesPanel added as one-tap access
- [x] 6.2 AP platform taxonomy deleted (PLATFORM_CHIPS, sourceFilter, platform badges); tour/interest anchors unaffected
      anchors regress (interests anchor lives on Profile — must remain)

## 7. Verify (step-2 style: build + real browser)

- [ ] 7.1 `cargo check`, `tsc --noEmit`, `vite build` all green
- [ ] 7.2 Browser walkthrough with evidence for each spec scenario: chip ordering + "+N",
      chip → ephemeral, pin → lens → reload persistence, multi-source lens, star tier
      reorder + flood cap, mutuals ordering, zero-friends fallback, sidebar absent
- [ ] 7.3 Screenshots of the four surfaces (Home with chips, ephemeral view, saved lens,
      followed-sources panel)
- [ ] 7.4 Update `STATUS.md` + `DECISIONS.md`; run CodeDebrief update;
      commit with conventional message
- [ ] 7.5 After user approval of results: `openspec sync-specs` then
      `openspec archive-change feed-refocus`

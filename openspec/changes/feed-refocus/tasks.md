# Tasks — feed-refocus

## 1. Decision gates (before apply)

- [ ] 1.1 Confirm D1 (chronological default), D2 (mutuals kept as ordering-within),
      D3 (feed-internal scope) with the user — recommendations in proposal.md are
      assumed until overridden

## 2. Backend — provenance and caps

- [ ] 2.1 Add `matched_sources[]` (label, kind, rank) to the combined-feed response struct
- [ ] 2.2 Tag origin at existing fetch points: hashtag matches, following fetch, feed
      generator fetches, starred sources (no new queries)
- [ ] 2.3 Implement per-source initial-load cap in seed assembly (configurable constant,
      30% initial page default, only when other sources have content)
- [ ] 2.4 `cargo check` green + endpoint smoke: seed feed returns `matched_sources`
      for multi-source posts

## 3. Chips UI

- [ ] 3.1 `PostChip` component: specificity ordering, inline limit + "+N" reveal,
      star indicator, "Following" fallback
- [ ] 3.2 Wire chip row into `PostCard` (media-first render paths untouched)
- [ ] 3.3 Followed-sources panel: one tap from Home — list + search/add (relocated from
      sidebar), opens any source view
- [ ] 3.4 `tsc` + `vite build` green

## 4. Ephemeral tabs and saved lenses

- [ ] 4.1 Feed-local tab strip: Home (always first) / saved-lens tier / ephemeral tier
- [ ] 4.2 Chip tap opens ephemeral view of that source, all content types
- [ ] 4.3 Pin affordance promotes ephemeral → saved lens; localStorage persistence keyed
      by identity (`bytescape.feedPrefs.v1`); no duplicate lens on re-pin
- [ ] 4.4 Lens composition: add/remove sources into one lens view, deduplicated
- [ ] 4.5 Reload behavior: ephemeral tabs gone; Home + lenses persist

## 5. Stars

- [ ] 5.1 Star/unstar toggle on sources (chips + followed-sources panel)
- [ ] 5.2 Star persistence in same prefs schema; indicator renders wherever source names appear
- [ ] 5.3 Merge tier order: starred → mutuals → rest, chronological within tiers
- [ ] 5.4 Flood cap: starred high-frequency source capped at share of initial load

## 6. Sidebar removal

- [ ] 6.1 Remove `CategorySidebar` + multi-select filter state from `FeedLayout`
- [ ] 6.2 Delete dead listeners/state tied to the sidebar model; verify no tour/interest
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

# Design — feed-refocus

## Context

Current feed implementation (see `wiki/product/code-audit.md`): `FeedLayout.tsx` (~756 ln)
two-phase seed/full loading with dedup/prefetch; `CategorySidebar.tsx` (303 ln) category
columns + multi-select; `PostCard.tsx` (1,276 ln) media-first renderer; `FeedColumn.tsx`
interest picker + toolbar; backend `api/feed/mod.rs` (3,578 ln) with clean submodules
(`sources/filter/normalize/sort/paginate`) and an existing mutuals-VIP tier; interest
bootstrap via `POST /api/subscriptions/bootstrap`. Feed responses carry **no per-post
provenance today** — chips need data that doesn't exist yet. `App.tsx` is a tab-state
shell (no router). D1–D3 decision gates are recorded in proposal.md.

## Goals / Non-Goals

**Goals:**
- Truthful per-post provenance (subscribed sources only) end-to-end: API → chip UI.
- Ephemeral/saved tab tiers and stars with flood guard, inside the existing Feed screen.
- Remove the category sidebar without losing source discovery (followed-sources panel).
- Preserve the existing two-phase loading performance characteristics.

**Non-Goals:**
- Full `feed/mod.rs` consolidation (separate roadmap step — this change only adds
  provenance and caps at existing merge/fetch points).
- 3-section (Profile/Feed/Community) shell rework — deferred per D3.
- Lens sharing, server-side persistence of lenses/stars, format filtering, sliders,
  mobile redesign beyond existing responsive behavior.

## Decisions

1. **Provenance computed server-side at fetch/merge.** Response items gain
   `matched_sources: [{label, kind: feed|hashtag|following|starred, rank}]`. Origin is
   already known where content is fetched (hashtag queries, following fetch, feed
   generator fetches), so tagging is in-memory bookkeeping, not new queries.
   *Alternative rejected:* client-side inference — feed-generator membership and
   network-wide matching are not client-derivable; split logic would drift.
2. **Feed-local tab strip**, not the App shell: Home / saved lenses / ephemeral tabs are
   state inside `FeedLayout` (D3). Ephemeral entries live in memory only; Home and
   lenses persist.
3. **Priority tier order: starred → mutuals → rest**, chronological within each tier.
   This combines D2 (mutuals kept as ordering-within) with the star queue-skip spec.
4. **Client-owned persistence for v1:** stars and lenses in `localStorage`, keyed by the
   authenticated identity, schema-versioned (`bytescape.feedPrefs.v1`). Server/app-DB
   persistence is a follow-up when lenses become shareable. *Trade-off:* prefs don't
   sync across devices — acceptable pre-launch.
5. **Caps enforced at initial seed assembly** in the merge phase (existing sort/paginate
   modules), configurable constant (initial: 30% of initial page per source).
6. **Sidebar removal with capability relocation:** category search/add moves into a
   one-tap followed-sources panel so no discovery function is lost.

## Risks / Trade-offs

- **Touching the 3,578-line monolith** — mitigated: edits limited to response struct,
  origin tagging at known fetch points, and seed-assembly caps; no control-flow rewrite.
- **Tier interaction** (starred × mutuals × caps) — the seed/full merge is where past
  bugs lived; verification includes a combined-scenario walkthrough, not just per-feature
  checks.
- **PostCard size** — chip row is additive; media-first rendering paths untouched.
- **If D1 is overridden** (Popular default retained), `feed/home` ordering requirements
  and the merge tier design change — reconfirm before apply.

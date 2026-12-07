# Popular cross-network scoring (issue #81)

Date: 2026-12-07
Scope: `bytescape-server/src/api/feed/sort.rs` (+ call sites in `mod.rs`,
`paginate.rs`)

## Problem

Popular ranked by raw `likes*3 + shares*2 + replies` compared across
networks. Networks differ in audience size, federation propagation,
ingestion timing, and count completeness, so a network with larger or
more completely observed engagement structurally outranked every other
network — without any explicit identity-based ranking rule.

## Options considered

### 1. Within-network normalization, then deterministic merge

Each post's raw engagement is divided by the maximum raw engagement of
its own network (`FeedPost.source`) within the candidate pool. Scores
land in `0.0..=1.0` and are merged with a single deterministic
comparator: normalized score DESC, then `created_at` DESC, then `id`
DESC.

- Pros: one global feed (matches current UX), no quotas, order is a
  pure function of the pool (deterministic, cursor-compatible), raw
  audience size alone cannot set cross-network rank.
- Cons: normalization is pool-relative; a pool boundary (pagination
  seam) can shift normalized scores — see *Cursor interaction* below.

### 2. Per-network Popular sections / lenses

Each network gets its own ranked section (or a client-side lens).

- Pros: no cross-network comparison at all; drift impossible.
- Cons: changes the feed's shape (a second UI concept), implies
  per-network quotas (explicitly out of scope), and leaves the merge
  problem to the client. Chosen against: bigger surface, and the issue
  allows bounded documented drift.

**Selected: option 1.**

## Selected model

```text
raw(p)        = likes * 3 + shares * 2 + replies        (u64)
norm(p)       = raw(p) / max raw among candidate posts sharing p.source
                (0.0 when that source pool's max is 0)
ranked score  = norm(p) * demotions.weight(p)           (f64)
total order   = ranked score DESC → created_at DESC → id DESC
```

Defined once in `sort.rs` (`SourceNorms`, `sort_posts`,
`sort_posts_ranked`); the SQL scan still pre-orders raw per
`migrations/076_feed_sort_indexes.sql` but in-memory order is
authoritative before paging.

## Behavior decisions

### Missing / sparse counts

Counts are `u32` with `0` as the value of "no observed engagement".
Missing counts contribute `0` to `raw` — never a skipped or sentinel
value, so a partially ingested post simply scores lower, never
erratically.

### Small and degenerate pools

- A single-post pool normalizes to `1.0` (its own max). Ties across
  networks are broken by recency then id — raw size never enters.
- A pool where every member of a source has zero counts normalizes that
  whole source to `0.0`; those posts order by recency then id. This is
  the documented degenerate case, not an error.
- Within one source, `raw → norm` is strictly monotone while the max is
  nonzero, so single-network feeds order exactly as before.

### Cross-posts

Cross-protocol duplicates merge into one row during dedup
(`filter::deduplicate` / `merge_matched_sources`): the merged row keeps
**one** identity and, per count, the **element-wise max** across
variants — the most complete observation wins, and counts are never
summed (summing would double-count the same audience across networks).
The surviving row then ranks once under the model above. Pinned by
`dedup_cross_post_counts_take_max_not_sum` in `filter.rs`.

### Equivalent time windows

DB-scanned candidates are limited by SQL
`AND created_at > now() - interval '24 hours'` (`SortMode::time_filter`).
Directly fetched candidates bypass that scan; they are floored in
memory by `SortMode::apply_time_window_memory` using the same
`POPULAR_WINDOW_HOURS` constant, so the two windows cannot drift apart.

### Cursor interaction

The boundary cursor stores the served page's last score as `f64`
(`{ca, uri, s}`). With normalization, that stored score was computed
over the full candidate pool, while a later page normalizes over a
(refetched) pool whose maxima may differ. `Cursor::keep_after` therefore
rebuilds norms from the pool it filters and compares in that pool's
space. Consequence, accepted by issue #81's "bounded by the
pool-200/pool-30 max ratio ... documented" clause: ordering is
deterministic *within* a pool, and across pool seams rows can drift by
at most what the per-source max ratio allows — rows may skip or repeat
only at the seam, bounded and deterministic under identical inputs.
Within-page order and the cursor's `(score, created_at, id)` total
order stay consistent, so no boundary pair is ever skipped or repeated
inside a page.

### No identity-based ranking

Nothing in the model reads author identity, network name (only as the
normalization key — a post is compared to its *own* network, never
penalized for which network it came from), or signup provider.
Chronological Home uses `SortMode::Chronological` and is untouched.

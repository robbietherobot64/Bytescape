/**
 * Sort-aware merge planning for feed batches (initial load vs live refresh).
 *
 * Every batch arriving after the first page goes through `planFeedMerge`
 * before it touches the visible list. The plan keeps the active sort honest:
 *
 * - `atTop`: live arrivals under New sort — insert above the loaded list.
 * - `append`: pagination continuation — append below the loaded list. These
 *   come from cursor pages (server-guaranteed older-than-cursor) or from the
 *   older tail of a live batch under New sort, so appending never disturbs
 *   the loaded order under either sort.
 * - `held`: posts in a LIVE batch under Popular sort that are strictly newer
 *   than the reader's baseline (watermark) — never injected into the ranked
 *   list; surfaced via the "N new posts" affordance instead (click scrolls
 *   to the top, commits the baseline, refreshes/re-sorts). The first live
 *   batch (baseline null) is not "new against anything": it establishes the
 *   baseline and everything in it lands in `append` (parked by the loader
 *   as the pre-fetched next page), so an idle first load never shows the chip.
 *
 * Already-loaded posts (by id) and intra-batch duplicates are dropped in all
 * three buckets, so nothing can render twice.
 *
 * The batch's *kind* matters as much as its timestamps: the two-phase
 * loader's "full" fetch is a live refresh (fresh content re-ranked), while
 * cursor fetches are pagination. Under Popular, live-batch posts at or below
 * the baseline are the ranked continuation of the top page — still too leaky
 * to splice in place, but not "new posts" either; the live caller parks them
 * as the next page, and only genuinely-newer posts become chip material.
 */
import type { FeedPost } from './api';

/** What kind of fetch produced the batch. */
export type FeedMergeMode = 'live' | 'page';

export interface FeedMergePlan {
  /** Insert at the very top of the visible list (New-sort live arrivals). */
  atTop: FeedPost[];
  /** Append below the loaded list (pagination continuation). */
  append: FeedPost[];
  /** Hold back from the list (Popular-sort live batch). */
  held: FeedPost[];
}

/** Parse a feed timestamp; returns null when unparseable. */
export function parseCreatedAt(iso: string): number | null {
  const ms = Date.parse(iso);
  return Number.isFinite(ms) ? ms : null;
}

/**
 * Partition `incoming` against what is already loaded.
 *
 * @param incoming   newly fetched batch, in server sort order (kept per bucket)
 * @param loadedIds  ids of every post already in the visible list
 * @param maxLoadedMs newest `created_at` among loaded posts, or null if the
 *                   list is empty (then every valid post counts as "newer")
 * @param sortMode   active sort ('new' | 'popular' | anything else = popular)
 * @param mode       'live' for the two-phase loader's full/live-refresh
 *                   batches; 'page' for cursor pagination batches
 * @param watermarkMs the reader's baseline: newest `created_at` they have
 *                   loaded or explicitly acknowledged, or null when no
 *                   baseline exists yet. When set it dominates `maxLoadedMs`
 *                   so acknowledged posts can never re-queue as "new".
 */
export function planFeedMerge(
  incoming: FeedPost[],
  loadedIds: ReadonlySet<string>,
  maxLoadedMs: number | null,
  sortMode: string | undefined,
  mode: FeedMergeMode,
  watermarkMs: number | null = null,
): FeedMergePlan {
  const plan: FeedMergePlan = { atTop: [], append: [], held: [] };
  const seen = new Set<string>();
  const atTopCapable = sortMode === 'new';

  // The "newer than the current top" baseline: the loaded top post, raised
  // to the acked watermark whenever the reader has seen past it.
  let baselineMs = maxLoadedMs;
  if (watermarkMs !== null && (baselineMs === null || watermarkMs > baselineMs)) {
    baselineMs = watermarkMs;
  }

  for (const post of incoming) {
    if (loadedIds.has(post.id) || seen.has(post.id)) continue;
    seen.add(post.id);

    const ts = parseCreatedAt(post.created_at);
    // Unparseable timestamps are treated as "not newer": they may never jump
    // to the top of the list on a guess.
    const isNewer = ts !== null && (baselineMs === null || ts > baselineMs);

    if (isNewer && atTopCapable) {
      plan.atTop.push(post);
    } else if (mode === 'live' && !atTopCapable) {
      // Popular sort: only posts newer than an ESTABLISHED baseline are
      // "new posts". Held (never reshuffled in place); everything else is
      // the ranked continuation — parked by the live caller as the next page.
      // With no baseline yet (first live batch) nothing is "new against
      // anything": the batch becomes the baseline and appends.
      if (isNewer && watermarkMs !== null) {
        plan.held.push(post);
      } else {
        plan.append.push(post);
      }
    } else {
      plan.append.push(post);
    }
  }

  return plan;
}

/** Newest parseable `created_at` in ms across `posts`; null when none parse. */
export function maxCreatedAtMs(posts: FeedPost[]): number | null {
  let max: number | null = null;
  for (const p of posts) {
    const ts = parseCreatedAt(p.created_at);
    if (ts !== null && (max === null || ts > max)) max = ts;
  }
  return max;
}

/**
 * Monotone baseline advance: the newer of `current` and the newest parseable
 * `created_at` in `posts`. Returns `current` unchanged when nothing parses,
 * so an ack over an empty buffer never clears an established baseline.
 */
export function advanceWatermark(current: number | null, posts: readonly FeedPost[]): number | null {
  let max = current;
  for (const p of posts) {
    const ts = parseCreatedAt(p.created_at);
    if (ts !== null && (max === null || ts > max)) max = ts;
  }
  return max;
}

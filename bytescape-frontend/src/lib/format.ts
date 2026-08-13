/** Display helpers for the feed. */

const ONE_MINUTE = 60_000;
const ONE_HOUR = 3_600_000;
const ONE_DAY = 86_400_000;

/**
 * Relative time in the retro "2h / 3m / 5d" style.
 * Future-dated values clamp to "now" (spam guard, feed spec §5.4).
 */
export function formatTime(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "now";
  const delta = Date.now() - d.getTime();
  if (delta < 0) return "now";
  if (delta < ONE_MINUTE) return `${Math.max(1, Math.floor(delta / 1000))}s`;
  if (delta < ONE_HOUR) return `${Math.floor(delta / ONE_MINUTE)}m`;
  if (delta < ONE_DAY) return `${Math.floor(delta / ONE_HOUR)}h`;
  if (delta < 7 * ONE_DAY) return `${Math.floor(delta / ONE_DAY)}d`;
  return d.toLocaleDateString();
}

/** Compact count: 1200 → 1.2k, 1_500_000 → 1.5M. */
export function formatCount(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1).replace(/\.0$/, "")}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1).replace(/\.0$/, "")}k`;
  return String(n);
}

/** Avatar fallback: strip a leading `@`, then take the first char (2.3 #12). */
export function avatarInitial(handle: string, displayName?: string): string {
  const source = (displayName ?? handle).trim();
  const stripped = source.replace(/^@/, "");
  return (stripped[0] ?? "?").toUpperCase();
}

/** Normalize a handle to display form with a leading `@`. */
export function displayHandle(handle: string): string {
  return handle.startsWith("@") ? handle : `@${handle}`;
}

/** Strip a leading `@` when one is present (search/filter normalization). */
export function stripAt(handle: string): string {
  return handle.replace(/^@/, "");
}

/** Is the value a resolvable http(s) URL (vs. a CID/blob ref)? */
export function isHttpUrl(value: string | undefined): value is string {
  return typeof value === "string" && /^https?:\/\//i.test(value);
}

/** Minimal Intl.Segmenter shape (not in the ES2020 lib types). */
interface SegmenterLike {
  segment: (text: string) => Iterable<unknown>;
}

interface IntlWithSegmenter {
  Segmenter?: new (locale?: string, opts?: { granularity: string }) => SegmenterLike;
}

/** Grapheme-cluster length (AT Proto posts count graphemes, not UTF-16 units). */
export function graphemeLength(text: string): number {
  // Intl.Segmenter is available in all modern browsers/V8; fall back to code points.
  const SegmenterCtor = (Intl as unknown as IntlWithSegmenter).Segmenter;
  if (typeof SegmenterCtor === "function") {
    const seg = new SegmenterCtor(undefined, { granularity: "grapheme" });
    let count = 0;
    for (const _ of seg.segment(text)) count += 1;
    return count;
  }
  return Array.from(text).length;
}

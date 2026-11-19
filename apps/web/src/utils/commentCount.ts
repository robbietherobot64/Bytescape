/**
 * The comment-thread header count ("Comments (N)").
 *
 * `post.replies_count` is a stale feed-cache field — a thread that rendered
 * 11 comments showed "Comments (0)" right above them (owner bug). Once the
 * thread has loaded, the loaded count is the real one; before that the feed
 * value is the only information we have, so it serves as the pre-load
 * placeholder. The label never shows fewer than the comments rendered under
 * it.
 */
export function commentCountLabel(
  loadedCount: number | null | undefined,
  repliesCount: number | null | undefined,
): number {
  if (loadedCount == null) return repliesCount ?? 0;
  return Math.max(loadedCount, 0);
}
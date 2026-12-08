import type { FeedPost, StoryGroup, StoryItem, StoryMediaItem } from '../../utils/api';

/**
 * Federated video moments (Loops/Pixelfed/Mastodon/Bluesky video posts) enter
 * the story viewer as story items — the viewer's navigation/progress model is
 * unchanged, the media is served from its direct URL instead of the PDS blob
 * route, and the backing post rides along for the "view post" affordance.
 */

/** Convert one federated video post into a story-viewer item. */
export function videoPostToStoryItem(p: FeedPost): StoryItem {
  const vid = p.media.find((m) => (m.mime_type || '').startsWith('video'));
  const m = vid ?? p.media[0];
  const media: StoryMediaItem | null = m
    ? {
        type: vid ? 'video' : 'image',
        cid: '',
        mime_type: m.mime_type || (vid ? 'video/mp4' : 'image/jpeg'),
        alt: m.alt_text || '',
        duration: null,
        url: m.url,
        thumbnail_url: m.thumbnail_url ?? null,
        width: m.width ?? null,
        height: m.height ?? null,
      }
    : null;
  return {
    kind: 'video',
    uri: p.id,
    author_did: p.author_external_id || p.id,
    created_at: p.created_at,
    expires_at: null,
    active_from: null,
    pinned: false,
    text: p.content || null,
    media: media ? [media] : null,
    music_url: null,
    is_live: false,
    style: null,
    can_react: false,
    can_reply: false,
    like_count: p.likes_count,
    repost_count: p.shares_count,
    reply_count: p.replies_count,
    post: p,
  };
}

/**
 * GH-12 vertical rule, client twin of the server's `dims_are_vertical`
 * (bytescape-server/src/api/feed/normalize.rs) — the two MUST agree. Stories
 * shows portrait content only, so square counts as non-vertical. "Known
 * non-vertical" means dims were measured AND height does not exceed width;
 * unknown dims are NOT non-vertical (dim-less story media is kept and
 * measured at playback instead).
 */
export function isKnownNonVertical(
  w: number | null | undefined,
  h: number | null | undefined,
): boolean {
  return !!w && !!h && w > 0 && h > 0 && h <= w;
}

/**
 * Group video posts into story groups BY AUTHOR in first-appearance order —
 * the viewer navigates within an author's items first, then across authors in
 * rail order (owner spec).
 */
export function videoPostsToStoryGroups(posts: FeedPost[]): StoryGroup[] {
  const groups: StoryGroup[] = [];
  const byKey = new Map<string, StoryGroup>();
  for (const p of posts) {
    // Author identity for grouping: the external id when present, else the
    // handle (never the post id — that would split one author's items).
    const key = p.author_external_id ? `id:${p.author_external_id}` : `h:${p.author.handle || ''}`;
    let g = byKey.get(key);
    if (!g) {
      g = {
        author: {
          did: p.author_external_id || p.id,
          handle: p.author.handle,
          display_name: p.author.display_name ?? null,
          avatar: p.author.avatar ?? null,
        },
        seen: true,
        items: [],
      };
      byKey.set(key, g);
      groups.push(g);
    }
    g.items.push(videoPostToStoryItem(p));
  }
  return groups;
}

/** The viewer start position for one video post's ring, or null when the
 *  post is not in the session (its group/item index pair). */
export function storyPositionForPost(
  groups: StoryGroup[],
  postId: string,
): { group: number; item: number } | null {
  for (let gi = 0; gi < groups.length; gi++) {
    const ii = groups[gi].items.findIndex((it) => it.uri === postId);
    if (ii >= 0) return { group: gi, item: ii };
  }
  return null;
}

/** One rail ring — a story-record author group or a federated video post. */
export type RailRing =
  | { kind: 'story'; key: string; group: StoryGroup; groupIndex: number; seen: boolean }
  | { kind: 'video'; key: string; post: FeedPost; seen: boolean };

/**
 * The rail ring queue (owner round-11): seen rings drop their outline and
 * move to the END of the rail; unseen rings keep the outline at the front.
 * Order within each cluster is recency-stable — the partition preserves the
 * incoming (recency) order, so refetches and newly-posted stories never
 * shuffle existing rings under the viewer.
 */
export function buildRailRings(
  storyGroups: StoryGroup[],
  firstGroupIndex: number,
  videos: FeedPost[],
  seenUris: ReadonlySet<string>,
): RailRing[] {
  const rings: RailRing[] = [];
  storyGroups.forEach((group, i) => {
    rings.push({
      kind: 'story',
      key: `s:${group.author.did}`,
      group,
      groupIndex: firstGroupIndex + i,
      seen:
        group.seen ||
        (group.items.length > 0 && group.items.every((it) => seenUris.has(it.uri))),
    });
  });
  for (const post of videos) {
    rings.push({ kind: 'video', key: `v:${post.id}`, post, seen: seenUris.has(post.id) });
  }
  return [...rings.filter((r) => !r.seen), ...rings.filter((r) => r.seen)];
}

/**
 * Inline 'more' truncation (owner round-11 follow-up): the visible caption is
 * cut so `slice + suffix` fits the clamp height as ONE inline run — the
 * affordance word rides at the end of the last visible text line, never as a
 * sibling that displaces the story box.
 *
 * `fits` receives a candidate string (slice + suffix) and reports whether it
 * fits within the clamp. Returns the word-trimmed visible slice when the full
 * text does NOT fit, or null when the whole text fits (no affordance needed).
 */
export function truncateToLines(
  text: string,
  fits: (s: string) => boolean,
  suffix = '… more',
): string | null {
  if (!text || fits(text)) return null;
  // Largest prefix whose `prefix + suffix` still fits. Wrapped height is
  // monotone in length, so the predicate is binary-searchable.
  let lo = 0;
  let hi = text.length;
  while (lo < hi) {
    const mid = Math.ceil((lo + hi) / 2);
    if (fits(text.slice(0, mid) + suffix)) lo = mid;
    else hi = mid - 1;
  }
  let s = text.slice(0, lo);
  if (lo < text.length) {
    // Trim a trailing partial word so the cut reads cleanly before the
    // ellipsis; a single unbreakable word keeps the raw cut.
    const sp = Math.max(s.lastIndexOf(' '), s.lastIndexOf('\n'));
    if (sp > 0) s = s.slice(0, sp);
  }
  return s.replace(/\s+$/, '');
}

/**
 * Character-budget caption truncation for story feed/archive cards (round-11
 * item 5): word-trimmed cut + `… more` when `text` exceeds `budget` characters,
 * otherwise the full text ('' for null/empty).
 */
export function truncateToBudget(text: string | null, budget: number): string {
  const t = text || '';
  const cut = truncateToLines(t, (s) => s.length <= budget);
  return cut !== null ? `${cut}… more` : t;
}

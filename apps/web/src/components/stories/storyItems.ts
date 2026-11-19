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

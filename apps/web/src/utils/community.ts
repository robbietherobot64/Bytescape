import type { FeedPost, GroupRef } from './api';

/** The community a group post belongs to — one derivation for every header. */
export interface CommunityContext {
  /** `c/name@instance` (the header label). */
  label: string;
  /** AP actor id used for the community page and the groups follow API. */
  actorId: string;
  /** The community name as the cards carry it (name@instance) — follow-label fallback. */
  name: string;
}

function instanceBase(post: FeedPost): string {
  // Extract instance base from the post's URL (always a valid absolute URL).
  let base = '';
  if (post.source.startsWith('lemmy') && post.url) {
    try {
      const u = new URL(post.url);
      base = `${u.protocol}//${u.host}`;
    } catch {}
  }
  if (!base) base = post.source.split('|')[1] || '';
  if (base && !base.startsWith('http')) base = `https://${base}`;
  return base;
}

/**
 * Community context for a group post — shared by the round-10 card header and
 * the lightbox header (owner item 3: both must show the community name and
 * carry its follow control). Prefers the post's group ref; group adapters
 * without one fold a `c/…` meta line into the content's second line, and
 * `thread_id`'s 4th `|`-field carries the canonical actor id. Returns null
 * when the post has no community context at all.
 */
export function communityContext(
  post: FeedPost,
  group?: GroupRef | null,
): CommunityContext | null {
  const g = group ?? post.group ?? null;
  // Group posts (Lemmy/PieFed) carry a title line above the body and the
  // community meta line as the content's second line.
  const isTitleBody = post.source.startsWith('lemmy') || post.source.startsWith('piefed') || !!g;
  if (!isTitleBody) return null;

  const lines = post.content.split('\n');
  const metaCommunity = (lines[1] || '').match(/c\/(\S+)/)?.[1] || '';
  const name = metaCommunity || (g ? `${g.name}@${g.instance}` : '');

  let actorFromThread = '';
  if (post.thread_id) {
    const parts = post.thread_id.split('|');
    if (parts.length > 3) actorFromThread = parts[3];
  }

  if (!g && !name && !actorFromThread) return null;

  const label = g ? `c/${g.name}@${g.instance}` : `c/${name}`;
  const actorId =
    g?.actor_id ||
    actorFromThread ||
    (name ? `${instanceBase(post)}/c/${name}` : '');
  return { label, actorId, name };
}
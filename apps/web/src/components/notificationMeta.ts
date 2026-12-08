import type { NotificationItem } from '../utils/api';

/** Shared icon map + handle helper for the compact notification preview. */
export const TYPE_ICON: Record<string, string> = {
  like: '❤️',
  repost: '🔁',
  follow: '👤',
  follow_request: '👤',
  reply: '💬',
  mention: '@',
  profile_comment: '📝',
  listing_comment: '💬',
};

export function actorHandle(n: NotificationItem): string {
  const data = n.data as Record<string, unknown> | null | undefined;
  const h = data?.actor_handle || n.actor_id;
  return typeof h === 'string' ? h.replace(/^@/, '') : 'someone';
}

export type TabName =
  | 'Feed'
  | 'Forums'
  | 'Exchange'
  | 'Events'
  | 'Accounts'
  | 'Profile'
  | 'Chat'
  | 'Vault'
  | 'Following';

export const TAB_ICONS: Record<TabName, string> = {
  'Feed': '📰',
  'Forums': '💬',
  'Exchange': '🏷️',
  'Events': '📅',
  'Accounts': '🔗',
  'Profile': '👤',
  'Chat': '💬',
  'Vault': '🖼️',
  'Following': '👥',
};

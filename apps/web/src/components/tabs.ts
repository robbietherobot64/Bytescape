export type TabName =
  | 'Feed'
  | 'Forums'
  | 'Exchange'
  | 'Events'
  | 'Account'
  | 'Settings'
  | 'Profile'
  | 'Chat'
  | 'Vault'
  | 'Import';

export const TAB_ICONS: Record<TabName, string> = {
  'Feed': '📰',
  'Forums': '💬',
  'Exchange': '🏷️',
  'Events': '📅',
  'Account': '🔗',
  'Settings': '⚙️',
  'Profile': '👤',
  'Chat': '💬',
  'Vault': '🖼️',
  'Import': '📦',
};

export type TabName =
  | 'Feed'
  | 'Forums'
  | 'Exchange'
  | 'Events'
  | 'Accounts'
  | 'Profile'
  | 'Chat'
  | 'Vault'
  | 'Following'
  | 'Notifications';

export const TAB_ICONS: Record<TabName, string> = {
  'Feed': '📰',
  'Forums': '💬',
  'Exchange': '🔁',
  'Events': '📅',
  'Accounts': '🔗',
  'Profile': '👤',
  'Chat': '💬',
  'Vault': '🖼️',
  'Following': '👥',
  'Notifications': '🔔',
};

/** Primary left-rail navigation, in order. Messages opens the chat dock. */
export const SIDEBAR_TABS: TabName[] = [
  'Feed',
  'Profile',
  'Events',
  'Exchange',
  'Forums',
  'Following',
  'Vault',
  'Accounts',
];

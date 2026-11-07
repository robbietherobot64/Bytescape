import React from 'react';
import { TAB_ICONS, type TabName } from './tabs';

interface Props {
  activeTab: TabName;
  onNavigate: (tab: TabName) => void;
  /** Situational events notification count (RSVPs, event updates). */
  eventCount?: number;
  onLogout: () => void;
}

interface NavItem {
  tab: TabName;
  label: string;
  disabled?: boolean;
}

/** Global left-rail order. Disabled entries are not built yet (stub slots). */
const NAV_ITEMS: NavItem[] = [
  { tab: 'Feed', label: 'Feed' },
  { tab: 'Events', label: 'Events', disabled: true },
  { tab: 'Exchange', label: 'Classifieds', disabled: true },
  { tab: 'Forums', label: 'Groups', disabled: true },
  { tab: 'Vault', label: 'Vault' },
  { tab: 'Import', label: 'Import' },
  { tab: 'Profile', label: 'Profile' },
  { tab: 'Accounts', label: 'Accounts' },
];

function Badge({ count }: { count?: number }) {
  if (!count) return null;
  return <span className="nav-badge">{count > 99 ? '99+' : count}</span>;
}

/**
 * Global left navigation rail — the single top-level nav. Items highlight
 * based on the active page. Events/Classifieds/Groups are greyed-out stubs;
 * Events still carries a situational notification badge. The Messages launcher
 * sits just above Logout so it stays reachable on every screen (including
 * Profile); logout sits at the bottom of this rail.
 */
export default function SidebarNav({ activeTab, onNavigate, eventCount, onLogout }: Props) {
  const [unread, setUnread] = React.useState(0);
  React.useEffect(() => {
    const onUnread = (e: Event) => setUnread((e as CustomEvent).detail?.count || 0);
    window.addEventListener('bytescape:chatUnread', onUnread as EventListener);
    return () => window.removeEventListener('bytescape:chatUnread', onUnread as EventListener);
  }, []);
  return (
    <nav className="sidebar-nav">
      {NAV_ITEMS.map((item) => (
        <button
          key={item.tab}
          className={`sidebar-nav-item${activeTab === item.tab ? ' active' : ''}${item.disabled ? ' disabled' : ''}`}
          disabled={item.disabled}
          onClick={() => onNavigate(item.tab)}
        >
          <span className="sidebar-nav-icon">{TAB_ICONS[item.tab]}</span> {item.label}
          {item.tab === 'Events' && <Badge count={eventCount} />}
        </button>
      ))}
      <button
        className="sidebar-nav-item sidebar-messages"
        onClick={() => window.dispatchEvent(new CustomEvent('bytescape:toggleChatPanel'))}
      >
        <span className="sidebar-nav-icon">💬</span> Messages
        {unread > 0 && <Badge count={unread} />}
      </button>
      <button className="sidebar-nav-item sidebar-logout" onClick={onLogout}>
        <span className="sidebar-nav-icon">🚪</span> Logout
      </button>
    </nav>
  );
}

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
 * anchors at the bottom of the right sources panel; logout sits at the bottom
 * of this rail.
 */
export default function SidebarNav({ activeTab, onNavigate, eventCount, onLogout }: Props) {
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
      <button className="sidebar-nav-item sidebar-logout" onClick={onLogout}>
        <span className="sidebar-nav-icon">🚪</span> Logout
      </button>
    </nav>
  );
}

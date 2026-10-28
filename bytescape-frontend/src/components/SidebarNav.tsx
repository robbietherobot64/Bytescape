import { SIDEBAR_TABS, TAB_ICONS, type TabName } from './tabs';

interface Props {
  activeTab: TabName;
  onNavigate: (tab: TabName) => void;
  onOpenChat: () => void;
  onLogout?: () => void;
  onInterests?: () => void;
  notifCount?: number;
  msgCount?: number;
}

function Badge({ count }: { count?: number }) {
  if (!count) return null;
  return <span className="sidebar-nav-badge">{count > 99 ? '99+' : count}</span>;
}

/**
 * Global left navigation rail — the single top-level nav. Items highlight
 * based on the active page; Messages opens the chat dock instead of routing.
 */
export default function SidebarNav({
  activeTab,
  onNavigate,
  onOpenChat,
  onLogout,
  onInterests,
  notifCount,
  msgCount,
}: Props) {
  return (
    <nav className="sidebar-nav">
      <button
        className={`sidebar-nav-item${activeTab === 'Feed' ? ' active' : ''}`}
        onClick={() => onNavigate('Feed')}
      >
        <span className="sidebar-nav-icon">{TAB_ICONS.Feed}</span> Feed
      </button>
      <button className="sidebar-nav-item" onClick={onOpenChat}>
        <span className="sidebar-nav-icon">✉️</span> Messages
        <Badge count={msgCount} />
      </button>
      <button
        className={`sidebar-nav-item${activeTab === 'Notifications' ? ' active' : ''}`}
        onClick={() => onNavigate('Notifications')}
      >
        <span className="sidebar-nav-icon">{TAB_ICONS.Notifications}</span> Notifications
        <Badge count={notifCount} />
      </button>
      <div className="sidebar-nav-divider" />
      {SIDEBAR_TABS.filter((t) => t !== 'Feed').map((t) => (
        <button
          key={t}
          className={`sidebar-nav-item${activeTab === t ? ' active' : ''}`}
          onClick={() => onNavigate(t)}
        >
          <span className="sidebar-nav-icon">{TAB_ICONS[t]}</span> {t}
        </button>
      ))}
      <div className="sidebar-nav-divider" />
      {onInterests && (
        <button className="sidebar-nav-item" onClick={onInterests}>
          <span className="sidebar-nav-icon">⚙</span> Interests
        </button>
      )}
      {onLogout && (
        <button className="sidebar-nav-item sidebar-nav-logout" onClick={onLogout}>
          <span className="sidebar-nav-icon">🚪</span> Logout
        </button>
      )}
    </nav>
  );
}

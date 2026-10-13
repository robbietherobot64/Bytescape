import { HAMBURGER_TABS, TAB_ICONS, type TabName } from './TabBar';

interface Props {
  activeTab: TabName;
  onNavigate: (tab: TabName) => void;
  onLogout?: () => void;
  onInterests?: () => void;
}

/**
 * Permanent left navigation — the former hamburger menu's contents, always
 * visible where the source-filter menu used to be.
 */
export default function SidebarNav({ activeTab, onNavigate, onLogout, onInterests }: Props) {
  return (
    <nav className="sidebar-nav">
      <button
        className={`sidebar-nav-item${activeTab === 'Feed' ? ' active' : ''}`}
        onClick={() => onNavigate('Feed')}
      >
        <span className="sidebar-nav-icon">🏠</span> Feed
      </button>
      {HAMBURGER_TABS.map((t) => (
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

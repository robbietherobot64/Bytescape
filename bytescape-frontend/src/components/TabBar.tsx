import { useState } from 'react';
import NotificationBell from './NotificationBell';

export type TabName = 'Feed' | 'Forums' | 'Exchange' | 'Events' | 'Accounts' | 'Profile' | 'Chat' | 'Vault' | 'Following' | 'Games' | 'Media' | 'FindFriends' | 'Search';

const TAB_ICONS: Record<TabName, string> = {
  'Feed': '📰',
  'Forums': '💬',
  'Exchange': '🔁',
  'Events': '📅',
  'Accounts': '🔗',
  'Profile': '👤',
  'Chat': '💬',
  'Vault': '🖼️',
  'Following': '👥',
  'Games': '🎮',
  'Media': '🖼️',
  'FindFriends': '🤝',
  'Search': '🔍',
};

const HAMBURGER_TABS: TabName[] = ['Events', 'Exchange', 'Forums', 'Profile', 'Accounts', 'Chat', 'Vault', 'Following', 'Games', 'Media', 'FindFriends', 'Search'];

interface Props {
  openTabs: TabName[];
  activeTab: TabName;
  onSelectTab: (tab: TabName) => void;
  onCloseTab: (tab: TabName) => void;
  onOpenTab: (tab: TabName) => void;
  onLogout?: () => void;
  onInterests?: () => void;
  viewedProfile?: string | null;
}

export default function TabBar({ openTabs, activeTab, onSelectTab, onCloseTab, onOpenTab, onLogout, onInterests, viewedProfile }: Props) {
  const [menuOpen, setMenuOpen] = useState(false);

  const availableHamburgerTabs = HAMBURGER_TABS.filter(t => !openTabs.includes(t));

  return (
    <div className="tab-bar">
      {openTabs.map(t => (
        <button
          key={t}
          className={`tab ${activeTab === t ? 'active' : ''}`}
          onClick={() => onSelectTab(t)}
        >
          <span className="tab-icon">{TAB_ICONS[t]}</span>
          <span className="tab-label">{t === 'Profile' && viewedProfile ? `@${viewedProfile}` : t}</span>
          {t !== 'Feed' && (
            <span className="tab-close" role="button" aria-label={`Close ${t} tab`} onClick={e => { e.stopPropagation(); onCloseTab(t); }}>×</span>
          )}
        </button>
      ))}

      <div className="tab-bar-right">
        <NotificationBell />
        <button className="tab-bar-hamburger tab-bar-hamburger-desktop" onClick={() => setMenuOpen(!menuOpen)}>☰</button>
      </div>

      {menuOpen && (
        <>
          <div className="hamburger-overlay hamburger-dropdown-desktop" onClick={() => setMenuOpen(false)} />
          <div className="hamburger-dropdown hamburger-dropdown-desktop">
            {availableHamburgerTabs.map(t => (
              <button
                key={t}
                className="sidebar-dropdown-item"
                onClick={() => { onOpenTab(t); setMenuOpen(false); }}
              >
                {TAB_ICONS[t]} {t}
              </button>
            ))}
            <div className="sidebar-dropdown-divider" />
            <button className="sidebar-dropdown-item logout" onClick={() => { onLogout?.(); setMenuOpen(false); }}>🚪 Logout</button>
          </div>
        </>
      )}
    </div>
  );
}

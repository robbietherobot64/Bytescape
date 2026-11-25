import type { TabName } from './tabs';
import { ModuleIcon } from './brand/BrandArt';

interface Props {
  activeTab: TabName;
  onSelectTab: (tab: TabName) => void;
  onOpenMore: () => void;
}

/**
 * Mobile bottom bar (owner spec 2026-11-24): Notifications, Feed, Profile,
 * Chat, Hamburger Menu ("More"). The compose "+" is no longer a bar item —
 * it moved to the corner FAB in App.tsx (bottom-right, above this bar).
 */
export default function MobileNav({ activeTab, onSelectTab, onOpenMore }: Props) {

  return (
    <div className="mobile-bottom-nav">
      <button
        className={`mobile-nav-item ${activeTab === 'Notifications' ? 'active' : ''}`}
        onClick={() => onSelectTab('Notifications')}
        aria-label="Notifications"
      >
        <span className="mobile-nav-icon"><ModuleIcon name="Notifications" size={22} /></span>
        <span className="mobile-nav-label">Notifs</span>
      </button>
      <button
        className={`mobile-nav-item ${activeTab === 'Feed' ? 'active' : ''}`}
        onClick={() => onSelectTab('Feed')}
      >
        <span className="mobile-nav-icon"><ModuleIcon name="Feed" size={22} /></span>
        <span className="mobile-nav-label">Feed</span>
      </button>
      <button
        className={`mobile-nav-item ${activeTab === 'Profile' ? 'active' : ''}`}
        onClick={() => onSelectTab('Profile')}
      >
        <span className="mobile-nav-icon"><ModuleIcon name="Profile" size={22} /></span>
        <span className="mobile-nav-label">Profile</span>
      </button>
      <button
        className="mobile-nav-item"
        onClick={() => window.dispatchEvent(new CustomEvent('bytescape:toggleChatPanel'))}
      >
        <span className="mobile-nav-icon"><ModuleIcon name="Chat" size={22} /></span>
        <span className="mobile-nav-label">Chat</span>
      </button>
      <button className="mobile-nav-item" onClick={onOpenMore}>
        <span className="mobile-nav-icon">☰</span>
        <span className="mobile-nav-label">More</span>
      </button>
    </div>
  );
}

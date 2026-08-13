import { useState, useEffect } from "react";
import { useNavigate } from "react-router-dom";

interface Tab {
  id: string;
  label: string;
  icon?: string;
  pinned?: boolean;
  /** When set, clicking the tab navigates to this route. */
  path?: string;
}

interface Props {
  activeTab: string;
  onTabChange: (id: string) => void;
  userHandle?: string;
}

const DEFAULT_TABS: Tab[] = [
  { id: "feed", label: "Feed", icon: "📰", pinned: true, path: "/" },
  { id: "media", label: "Media", icon: "🎞", pinned: true, path: "/media" },
  { id: "search", label: "Search", icon: "🔍", pinned: true, path: "/search" },
  { id: "profile", label: "@you", icon: "👤" },
];

/**
 * TabBar — app chrome. Feed, Media and Search are pinned and navigate by
 * route; other tabs emit `onTabChange` for the host screen.
 * NotificationBell lives in the right section.
 */
export function TabBar({ activeTab, onTabChange, userHandle: _userHandle }: Props) {
  const [tabs] = useState<Tab[]>(DEFAULT_TABS);
  const [unreadCount, setUnreadCount] = useState(0);
  const navigate = useNavigate();

  const handleTabClick = (tab: Tab) => {
    if (tab.path) {
      navigate(tab.path);
    } else {
      onTabChange(tab.id);
    }
  };

  // Poll notifications every 30s (paused when tab hidden)
  useEffect(() => {
    let interval: ReturnType<typeof setInterval>;
    const poll = () => {
      if (document.hidden) return;
      // TODO: fetch /api/notifications when wired
      setUnreadCount(0);
    };
    poll();
    interval = setInterval(poll, 30000);
    const onVis = () => { if (!document.hidden) poll(); };
    document.addEventListener("visibilitychange", onVis);
    return () => { clearInterval(interval); document.removeEventListener("visibilitychange", onVis); };
  }, []);

  return (
    <div className="tab-bar">
      <div className="tab-bar-left">
        <span className="tab-bar-logo">BYTESCAPE</span>
      </div>
      <div className="tab-bar-tabs">
        {tabs.map((tab) => (
          <button
            key={tab.id}
            className={`tab-item${activeTab === tab.id ? " active" : ""}${tab.pinned ? " pinned" : ""}`}
            onClick={() => handleTabClick(tab)}
          >
            {tab.icon} {tab.label}
          </button>
        ))}
      </div>
      <div className="tab-bar-right">
        <button className="tab-bar-add" onClick={() => document.dispatchEvent(new CustomEvent("bytescape:openComposer"))} aria-label="New post">+</button>
        <button className="tab-bar-settings" onClick={() => navigate("/settings")} aria-label="Settings">⚙</button>
        <button className="notification-bell" onClick={() => {}} aria-label="Notifications">
          🔔
          {unreadCount > 0 && <span className="notification-badge">{unreadCount > 9 ? "9+" : unreadCount}</span>}
        </button>
        <button className="tab-bar-hamburger" onClick={() => document.dispatchEvent(new CustomEvent("bytescape:openSidebar"))} aria-label="Open sidebar">☰</button>
      </div>
    </div>
  );
}

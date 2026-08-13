import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { NotificationBell } from "../NotificationBell";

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
  { id: "events", label: "Events", icon: "📅", pinned: true, path: "/events" },
  { id: "exchange", label: "Exchange", icon: "🏪", pinned: true, path: "/exchange" },
  { id: "games", label: "Games", icon: "🎮", pinned: true, path: "/games" },
  { id: "chat", label: "Chat", icon: "💬", pinned: true, path: "/chat" },
  { id: "forums", label: "Forums", icon: "🗂", pinned: true, path: "/forums" },
  { id: "following", label: "Following", icon: "👥", pinned: true, path: "/following" },
  { id: "media", label: "Media", icon: "🎞", pinned: true, path: "/media" },
  { id: "search", label: "Search", icon: "🔍", pinned: true, path: "/search" },
  { id: "accounts", label: "Accounts", icon: "🗝", pinned: true, path: "/accounts" },
  { id: "profile", label: "@you", icon: "👤" },
];

/**
 * TabBar — app chrome. Feed, Media and Search are pinned and navigate by
 * route; other tabs emit `onTabChange` for the host screen.
 * NotificationBell lives in the right section (FR-25).
 */
export function TabBar({ activeTab, onTabChange, userHandle: _userHandle }: Props) {
  const [tabs] = useState<Tab[]>(DEFAULT_TABS);
  const navigate = useNavigate();

  const handleTabClick = (tab: Tab) => {
    if (tab.path) {
      navigate(tab.path);
    } else {
      onTabChange(tab.id);
    }
  };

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
        <NotificationBell />
        <button className="tab-bar-settings" onClick={() => navigate("/settings")} aria-label="Settings">⚙</button>
        <button className="tab-bar-hamburger" onClick={() => document.dispatchEvent(new CustomEvent("bytescape:openSidebar"))} aria-label="Open sidebar">☰</button>
      </div>
    </div>
  );
}

import { useState } from 'react';
import type { TabName } from './TabBar';

const NAV_ITEMS: { tab: TabName; icon: string; label: string }[] = [
  { tab: 'Feed', icon: '📰', label: 'Feed' },
  { tab: 'Profile', icon: '👤', label: 'Profile' },
  { tab: 'Accounts', icon: '🔗', label: 'Accounts' },
  { tab: 'Chat', icon: '💬', label: 'Chat' },
];

interface Props {
  activeTab: TabName;
  onSelectTab: (tab: TabName) => void;
  onOpenMore: () => void;
}

export default function MobileNav({ activeTab, onSelectTab, onOpenMore }: Props) {
  return (
    <div className="mobile-bottom-nav">
      {NAV_ITEMS.map(item => (
        <button
          key={item.tab}
          className={`mobile-nav-item ${activeTab === item.tab ? 'active' : ''}`}
          onClick={() => onSelectTab(item.tab)}
        >
          <span className="mobile-nav-icon">{item.icon}</span>
          <span className="mobile-nav-label">{item.label}</span>
        </button>
      ))}
      <button className="mobile-nav-item" onClick={onOpenMore}>
        <span className="mobile-nav-icon">☰</span>
        <span className="mobile-nav-label">More</span>
      </button>
    </div>
  );
}
import { useState, useEffect } from 'react';
import type { TabName } from './TabBar';

interface Props {
  screen: TabName;
  onClose: () => void;
}

function FriendItem({ name, status }: { name: string; status: 'online' | 'offline' }) {
  return (
    <div className="context-friend-item">
      <span className={`context-friend-dot ${status}`} />
      <span className="context-friend-name">{name}</span>
      <span className="context-friend-status">{status}</span>
    </div>
  );
}

function ContextMenuItem({ icon, label, onClick }: { icon: string; label: string; onClick?: () => void }) {
  return (
    <button className="context-menu-item" onClick={onClick}>
      <span className="context-menu-icon">{icon}</span>
      <span className="context-menu-label">{label}</span>
      <span className="context-menu-arrow">›</span>
    </button>
  );
}

export default function MobileContextPanel({ screen, onClose }: Props) {
  switch (screen) {
    case 'Feed':
      return (
        <div className="mobile-context-panel">
          <div className="context-panel-header">
            <span className="context-panel-title">Feed Sources</span>
          </div>
          <button
            className="context-menu-item context-menu-highlight"
            onClick={() => {
              window.dispatchEvent(new CustomEvent('bytescape:openSidebar'));
              onClose();
            }}
          >
            <span className="context-menu-icon">⊞</span>
            <span className="context-menu-label">Filter Sources</span>
            <span className="context-menu-arrow">›</span>
          </button>
          <button
            className="context-menu-item"
            onClick={() => {
              window.dispatchEvent(new CustomEvent('bytescape:openInterests'));
              onClose();
            }}
          >
            <span className="context-menu-icon">⭐</span>
            <span className="context-menu-label">Edit Interests</span>
            <span className="context-menu-arrow">›</span>
          </button>
          <button
            className="context-menu-item"
            onClick={() => {
              window.dispatchEvent(new CustomEvent('bytescape:refreshFeed'));
              onClose();
            }}
          >
            <span className="context-menu-icon">🔄</span>
            <span className="context-menu-label">Refresh Feed</span>
            <span className="context-menu-arrow">›</span>
          </button>
        </div>
      );

    case 'Chat':
      return (
        <div className="mobile-context-panel">
          <div className="context-panel-header">
            <span className="context-panel-title">Friends</span>
          </div>
          <div className="context-friends-list">
            <FriendItem name="alice.bsky.social" status="online" />
            <FriendItem name="bob@mastodon.social" status="offline" />
            <FriendItem name="carol.bsky.social" status="online" />
            <div className="context-friends-placeholder">
              <p>Friend list syncs with your follows.</p>
              <p>Online status coming soon.</p>
            </div>
          </div>
        </div>
      );

    case 'Profile':
      return (
        <div className="mobile-context-panel">
          <div className="context-panel-header">
            <span className="context-panel-title">Settings</span>
          </div>
          <ContextMenuItem icon="✏️" label="Edit Profile" />
          <ContextMenuItem icon="🔒" label="Privacy" />
          <ContextMenuItem icon="🔔" label="Notifications" />
          <ContextMenuItem icon="🎨" label="Theme" />
          <ContextMenuItem icon="📊" label="Activity" />
        </div>
      );

    case 'Accounts':
      return (
        <div className="mobile-context-panel">
          <div className="context-panel-header">
            <span className="context-panel-title">Advanced Settings</span>
          </div>
          <ContextMenuItem icon="🔗" label="Linked Accounts" />
          <ContextMenuItem icon="📥" label="Data Import" />
          <ContextMenuItem icon="📤" label="Export Data" />
          <ContextMenuItem icon="⚠️" label="Delete Account" />
        </div>
      );

    case 'Forums':
      return (
        <div className="mobile-context-panel">
          <div className="context-panel-header">
            <span className="context-panel-title">Forum Options</span>
          </div>
          <ContextMenuItem icon="🔥" label="Trending Topics" />
          <ContextMenuItem icon="📌" label="Pinned Posts" />
          <ContextMenuItem icon="🏛️" label="My Communities" />
          <ContextMenuItem icon="🔍" label="Search Forums" />
        </div>
      );

    case 'Events':
      return (
        <div className="mobile-context-panel">
          <div className="context-panel-header">
            <span className="context-panel-title">Event Filters</span>
          </div>
          <ContextMenuItem icon="📅" label="All Events" />
          <ContextMenuItem icon="⏰" label="Upcoming" />
          <ContextMenuItem icon="✅" label="My RSVPs" />
          <ContextMenuItem icon="📍" label="Nearby" />
        </div>
      );

    case 'Exchange':
      return (
        <div className="mobile-context-panel">
          <div className="context-panel-header">
            <span className="context-panel-title">Exchange Options</span>
          </div>
          <ContextMenuItem icon="📊" label="My Listings" />
          <ContextMenuItem icon="🏷️" label="Categories" />
          <ContextMenuItem icon="⭐" label="Saved Items" />
          <ContextMenuItem icon="🔍" label="Search Exchange" />
        </div>
      );

    case 'Vault':
      return (
        <div className="mobile-context-panel">
          <div className="context-panel-header">
            <span className="context-panel-title">Vault Options</span>
          </div>
          <ContextMenuItem icon="📁" label="Collections" />
          <ContextMenuItem icon="🖼️" label="Media Library" />
          <ContextMenuItem icon="💾" label="Saved Posts" />
          <ContextMenuItem icon="🔍" label="Search Vault" />
        </div>
      );

    case 'Following':
      return (
        <div className="mobile-context-panel">
          <div className="context-panel-header">
            <span className="context-panel-title">Following Options</span>
          </div>
          <ContextMenuItem icon="👤" label="All Following" />
          <ContextMenuItem icon="🔔" label="Notifications" />
          <ContextMenuItem icon="👥" label="Lists" />
          <ContextMenuItem icon="🔍" label="Find People" />
        </div>
      );

    default:
      return (
        <div className="mobile-context-panel">
          <div className="context-panel-header">
            <span className="context-panel-title">{screen}</span>
          </div>
          <p className="context-panel-empty">No options available</p>
        </div>
      );
  }
}
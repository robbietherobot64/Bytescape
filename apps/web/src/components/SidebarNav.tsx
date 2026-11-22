import React from 'react';
import { type TabName } from './tabs';
import { BrandMark, BrandWordmark, ModuleIcon } from './brand/BrandArt';
import { notificationsApi, type NotificationItem } from '../utils/api';
import { TYPE_ICON, actorHandle } from './notificationMeta';

interface Props {
  activeTab: TabName;
  onNavigate: (tab: TabName) => void;
  /** Situational events notification count (RSVPs, event updates). */
  eventCount?: number;
  onLogout: () => void;
  /** Opens the account-switcher popup (optional: absent in isolated mounts). */
  onSwitchAccounts?: () => void;
}

interface NavItem {
  tab: TabName;
  label: string;
  disabled?: boolean;
}

/** Global left-rail order. Disabled entries are not built yet (stub slots). */
const NAV_ITEMS: NavItem[] = [
  { tab: 'Profile', label: 'Profile' },
  { tab: 'Notifications', label: 'Notifications' },
  { tab: 'Feed', label: 'Feed' },
  { tab: 'Groups', label: 'Groups' },
  { tab: 'Events', label: 'Events' },
  { tab: 'Exchange', label: 'Classifieds' },
  { tab: 'Vault', label: 'Vault' },
  { tab: 'Import', label: 'Import' },
  { tab: 'Account', label: 'Account' },
  { tab: 'Settings', label: 'Settings' },
];

function Badge({ count }: { count?: number }) {
  if (!count) return null;
  return <span className="nav-badge">{count > 99 ? '99+' : count}</span>;
}

/**
 * Global left navigation rail — the single top-level nav. Items highlight
 * based on the active page. The Messages launcher
 * is a dedicated button pinned just above Logout (not a nav item) so it stays
 * reachable on every screen (including Profile).
 */
export default function SidebarNav({ activeTab, onNavigate, eventCount, onLogout, onSwitchAccounts }: Props) {
  const [unread, setUnread] = React.useState(0);
  React.useEffect(() => {
    const onUnread = (e: Event) => setUnread((e as CustomEvent).detail?.count || 0);
    window.addEventListener('bytescape:chatUnread', onUnread as EventListener);
    return () => window.removeEventListener('bytescape:chatUnread', onUnread as EventListener);
  }, []);
  // Notifications — the nav item owns both the unread badge and the compact
  // recent-notifications preview. The old top-bar bell was folded in here;
  // this poll (30s, hidden-aware) keeps the badge and preview live.
  const [notifUnread, setNotifUnread] = React.useState(0);
  const [notifItems, setNotifItems] = React.useState<NotificationItem[]>([]);
  const [notifOpen, setNotifOpen] = React.useState(false);
  const notifRef = React.useRef<HTMLDivElement>(null);

  const refreshNotifs = React.useCallback(async () => {
    try {
      const [list, count] = await Promise.all([
        notificationsApi.list({ limit: 5 }),
        notificationsApi.unreadCount(),
      ]);
      setNotifItems(list.notifications || []);
      setNotifUnread(count.count || 0);
    } catch {
      // keep the last known state
    }
  }, []);

  React.useEffect(() => {
    const onVisibility = () => {
      if (!document.hidden) refreshNotifs();
    };
    refreshNotifs();
    const interval = setInterval(() => {
      if (!document.hidden) refreshNotifs();
    }, 30000);
    document.addEventListener('visibilitychange', onVisibility);
    window.addEventListener('bytescape:notificationsChanged', refreshNotifs);
    return () => {
      clearInterval(interval);
      document.removeEventListener('visibilitychange', onVisibility);
      window.removeEventListener('bytescape:notificationsChanged', refreshNotifs);
    };
  }, [refreshNotifs]);

  // Refresh the preview each time it opens; close it on outside click/Escape.
  React.useEffect(() => {
    if (!notifOpen) return;
    refreshNotifs();
    const onClick = (e: MouseEvent) => {
      if (notifRef.current && !notifRef.current.contains(e.target as Node)) setNotifOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setNotifOpen(false);
    };
    document.addEventListener('mousedown', onClick);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', onClick);
      document.removeEventListener('keydown', onKey);
    };
  }, [notifOpen, refreshNotifs]);

  const openNotification = (n: NotificationItem) => {
    if (!n.read) {
      notificationsApi.markRead(n.id).catch(() => {});
      setNotifUnread((u) => Math.max(0, u - 1));
      setNotifItems((prev) => prev.map((x) => (x.id === n.id ? { ...x, read: true } : x)));
    }
    setNotifOpen(false);
    onNavigate('Notifications');
  };

  const markAllNotifsRead = async () => {
    try {
      await notificationsApi.markAllRead();
      setNotifItems((prev) => prev.map((x) => ({ ...x, read: true })));
      setNotifUnread(0);
      window.dispatchEvent(new CustomEvent('bytescape:notificationsChanged'));
    } catch {
      // ignore
    }
  };
  return (
    <>
    <nav className="sidebar-nav">
      <button
        className="sidebar-brand"
        title="bytescape — home"
        onClick={() => onNavigate('Feed')}
      >
        <BrandMark size={16} />
        <BrandWordmark height={10} />
      </button>
      {NAV_ITEMS.map((item) =>
        item.tab === 'Notifications' ? (
          <div className="sidebar-nav-notif" ref={notifRef} key={item.tab}>
            <button
              className={`sidebar-nav-item${activeTab === item.tab ? ' active' : ''}`}
              aria-haspopup="dialog"
              aria-expanded={notifOpen}
              aria-label={`Notifications${notifUnread ? ` (${notifUnread} unread)` : ''}`}
              onClick={() => setNotifOpen((o) => !o)}
            >
              <span className="sidebar-nav-icon"><ModuleIcon name={item.tab} size={20} /></span> {item.label}
              <Badge count={notifUnread} />
            </button>
            {notifOpen && (
              <div className="notification-bell-dropdown sidebar-notif-dropdown" role="dialog" aria-label="Recent notifications">
                <div className="notification-bell-header">
                  <span>Notifications</span>
                  <button className="notification-bell-markall" onClick={markAllNotifsRead}>
                    Mark all read
                  </button>
                </div>
                <div className="notification-bell-list">
                  {notifItems.length === 0 && (
                    <div className="notification-bell-empty">No notifications yet.</div>
                  )}
                  {notifItems.map((n) => (
                    <button
                      key={n.id}
                      className={`notification-bell-item${n.read ? '' : ' unread'}`}
                      onClick={() => openNotification(n)}
                    >
                      <span className="notification-bell-item-icon" aria-hidden="true">
                        {TYPE_ICON[n.notification_type] || '🔔'}
                      </span>
                      <span className="notification-bell-item-text">
                        <strong>@{actorHandle(n)}</strong>{' '}
                        {n.notification_type === 'follow_request' ? 'wants to follow you' : n.title}
                      </span>
                    </button>
                  ))}
                </div>
                <button
                  className="notification-bell-seeall"
                  onClick={() => {
                    setNotifOpen(false);
                    onNavigate('Notifications');
                  }}
                >
                  See all notifications →
                </button>
              </div>
            )}
          </div>
        ) : (
          <button
            key={item.tab}
            className={`sidebar-nav-item${activeTab === item.tab ? ' active' : ''}${item.disabled ? ' disabled' : ''}`}
            disabled={item.disabled}
            onClick={() => onNavigate(item.tab)}
          >
            <span className="sidebar-nav-icon"><ModuleIcon name={item.tab} size={20} /></span> {item.label}
            {item.tab === 'Events' && <Badge count={eventCount} />}
          </button>
        ),
      )}
      <button
        className="chat-launcher sidebar-chat-launcher"
        onClick={() => window.dispatchEvent(new CustomEvent('bytescape:toggleChatPanel'))}
      >
        <span className="chat-launcher-label"><ModuleIcon name="Chat" size={20} /> Messages</span>
        {unread > 0 && <span className="chat-launcher-badge">{unread > 99 ? '99+' : unread}</span>}
      </button>
      </nav>
      <div className="sidebar-account-cluster">
        {onSwitchAccounts && (
          <button className="sidebar-nav-item sidebar-switch" onClick={onSwitchAccounts}>
            <span className="sidebar-nav-icon"><ModuleIcon name="Account" size={20} /></span> Switch Accounts
          </button>
        )}
        <button className="sidebar-nav-item sidebar-logout" onClick={onLogout}>
          <span className="sidebar-nav-icon"><ModuleIcon name="Logout" size={20} /></span> Logout
        </button>
      </div>
    </>
  );
}

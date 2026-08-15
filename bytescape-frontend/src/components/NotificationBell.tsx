import { useState, useEffect, useRef } from 'react';
import { api } from '../utils/api';

interface Notification {
  id: string;
  type: string;
  title: string;
  body: string | null;
  data: any;
  read: boolean;
  created_at: string;
}

export default function NotificationBell() {
  const [unreadCount, setUnreadCount] = useState(0);
  const [notifications, setNotifications] = useState<Notification[]>([]);
  const [open, setOpen] = useState(false);
  const dropdownRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    fetchCount();
    const interval = setInterval(fetchCount, 30000);
    return () => clearInterval(interval);
  }, []);

  useEffect(() => {
    if (!open) return;
    fetchNotifications();
  }, [open]);

  useEffect(() => {
    function handleClickOutside(e: MouseEvent) {
      if (dropdownRef.current && !dropdownRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    }
    document.addEventListener('mousedown', handleClickOutside);
    return () => document.removeEventListener('mousedown', handleClickOutside);
  }, []);

  async function fetchCount() {
    try {
      const res = await api<{ count?: number }>('/api/notifications/unread-count');
      setUnreadCount(res.count || 0);
    } catch {}
  }

  async function fetchNotifications() {
    try {
      const res = await api<{ notifications?: Notification[] }>('/api/notifications');
      setNotifications(res.notifications || []);
    } catch {}
  }

  async function markRead(id: string) {
    try {
      await api(`/api/notifications/${id}/read`, { method: 'POST' });
      setNotifications(prev => prev.map(n => n.id === id ? { ...n, read: true } : n));
      setUnreadCount(prev => Math.max(0, prev - 1));
    } catch {}
  }

  async function markAllRead() {
    try {
      await api('/api/notifications/read-all', { method: 'POST' });
      setNotifications(prev => prev.map(n => ({ ...n, read: true })));
      setUnreadCount(0);
    } catch {}
  }

  function formatTime(ts: string) {
    const d = new Date(ts);
    const now = new Date();
    const diff = now.getTime() - d.getTime();
    const mins = Math.floor(diff / 60000);
    const hours = Math.floor(diff / 3600000);
    const days = Math.floor(diff / 86400000);
    if (mins < 1) return 'now';
    if (mins < 60) return `${mins}m`;
    if (hours < 24) return `${hours}h`;
    return `${days}d`;
  }

  return (
    <div ref={dropdownRef} style={{ position: 'relative', marginLeft: 'auto' }}>
      <button
        className="notification-bell"
        onClick={() => setOpen(!open)}
        title="Notifications"
        style={{
          background: 'none',
          border: 'none',
          cursor: 'pointer',
          position: 'relative',
          padding: '4px 8px',
          fontSize: 20,
          color: 'var(--text-primary, #fff)',
        }}
      >
        {'\u{1F514}'}
        {unreadCount > 0 && (
          <span style={{
            position: 'absolute',
            top: -2,
            right: -2,
            background: '#e53e3e',
            color: '#fff',
            borderRadius: '50%',
            minWidth: 18,
            height: 18,
            fontSize: 11,
            fontWeight: 700,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            padding: '0 4px',
            lineHeight: 1,
          }}>
            {unreadCount > 9 ? '9+' : unreadCount}
          </span>
        )}
      </button>

      {open && (
        <div style={{
          position: 'absolute',
          top: '100%',
          right: 0,
          width: 340,
          maxHeight: 420,
          overflowY: 'auto',
          background: 'var(--bg-secondary, #1a1a2e)',
          border: '1px solid var(--border, #333)',
          borderRadius: 8,
          boxShadow: '0 4px 16px rgba(0,0,0,0.4)',
          zIndex: 1000,
        }}>
          {notifications.length === 0 ? (
            <div style={{ padding: 24, textAlign: 'center', color: 'var(--text-muted, #888)', fontSize: 14 }}>
              No notifications yet
            </div>
          ) : (
            <>
              {notifications.map(n => (
                <div
                  key={n.id}
                  onClick={() => !n.read && markRead(n.id)}
                  style={{
                    padding: '12px 14px',
                    borderBottom: '1px solid var(--border, #333)',
                    cursor: n.read ? 'default' : 'pointer',
                    background: n.read ? 'transparent' : 'rgba(229, 62, 62, 0.08)',
                    display: 'flex',
                    gap: 10,
                  }}
                >
                  <span style={{ fontSize: 18, flexShrink: 0 }}>
                    {n.type === 'social_graph_match' ? '\u{1F91D}' : '\u{1F514}'}
                  </span>
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div style={{ fontWeight: n.read ? 400 : 600, fontSize: 13, color: 'var(--text-primary, #fff)' }}>
                      {n.title}
                    </div>
                    {n.body && (
                      <div style={{ fontSize: 12, color: 'var(--text-muted, #888)', marginTop: 2 }}>
                        {n.body}
                      </div>
                    )}
                    <div style={{ fontSize: 11, color: 'var(--text-muted, #666)', marginTop: 4 }}>
                      {formatTime(n.created_at)}
                    </div>
                  </div>
                  {!n.read && (
                    <span style={{
                      width: 8, height: 8, borderRadius: '50%',
                      background: '#e53e3e', flexShrink: 0, marginTop: 4,
                    }} />
                  )}
                </div>
              ))}
              <div
                onClick={markAllRead}
                style={{
                  padding: '10px 14px',
                  textAlign: 'center',
                  fontSize: 13,
                  color: 'var(--text-muted, #888)',
                  cursor: 'pointer',
                  borderTop: '1px solid var(--border, #333)',
                }}
              >
                Mark all as read
              </div>
            </>
          )}
        </div>
      )}
    </div>
  );
}
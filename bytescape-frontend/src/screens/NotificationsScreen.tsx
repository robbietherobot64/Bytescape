import { useState, useEffect } from 'react';
import { api } from '../utils/api';

interface Notification {
  id: string;
  type: string;
  title: string;
  body: string | null;
  data: unknown;
  read: boolean;
  created_at: string;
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

export default function NotificationsScreen() {
  const [notifications, setNotifications] = useState<Notification[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    api<{ notifications?: Notification[] }>('/api/notifications')
      .then((res) => setNotifications(res.notifications || []))
      .catch(() => {})
      .finally(() => setLoading(false));
  }, []);

  async function markRead(id: string) {
    try {
      await api(`/api/notifications/${id}/read`, { method: 'POST' });
      setNotifications((prev) => prev.map((n) => (n.id === id ? { ...n, read: true } : n)));
      window.dispatchEvent(new Event('bytescape:notificationsChanged'));
    } catch {}
  }

  async function markAllRead() {
    try {
      await api('/api/notifications/read-all', { method: 'POST' });
      setNotifications((prev) => prev.map((n) => ({ ...n, read: true })));
      window.dispatchEvent(new Event('bytescape:notificationsChanged'));
    } catch {}
  }

  return (
    <div style={{ maxWidth: 680, margin: '0 auto', padding: '24px 20px' }}>
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 16 }}>
        <h2 style={{ margin: 0 }}>Notifications</h2>
        {notifications.some((n) => !n.read) && (
          <button className="btn" onClick={markAllRead}>Mark all read</button>
        )}
      </div>
      {loading ? (
        <div style={{ color: 'var(--text-muted)' }}>Loading…</div>
      ) : notifications.length === 0 ? (
        <div style={{ color: 'var(--text-muted)' }}>No notifications yet.</div>
      ) : (
        notifications.map((n) => (
          <div
            key={n.id}
            className="comment-item"
            style={{ opacity: n.read ? 0.55 : 1, cursor: n.read ? 'default' : 'pointer' }}
            onClick={() => !n.read && markRead(n.id)}
          >
            <div className="comment-header">
              <strong>{n.title}</strong>
              <span className="comment-time">{formatTime(n.created_at)}</span>
            </div>
            {n.body && <div className="comment-body">{n.body}</div>}
          </div>
        ))
      )}
    </div>
  );
}

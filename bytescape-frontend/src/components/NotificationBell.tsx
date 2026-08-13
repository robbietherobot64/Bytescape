/**
 * NotificationBell — the FR-25 notification bell (feed spec §4.7).
 *
 * Real-time + polling hybrid:
 *  - SSE stream (`/api/notifications/stream`) delivers instant updates;
 *  - a 30s polling fallback (paused while the tab is hidden, spec R-16)
 *    covers dropped connections and reconnects;
 *  - the dropdown shows the notification feed with type filtering, per-item
 *    open (mark-read) and mark-all-read.
 *
 * Anonymous viewers (no session) render nothing — the bell is session-only.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import type { NotificationItem, NotificationType } from "../lib/notification-types";
import {
  fetchNotifications,
  fetchUnreadCount,
  markAllNotificationsRead,
  markNotificationRead,
  subscribeNotifications,
  isLoggedIn,
} from "../lib/notifications-api";
import { formatTime, displayHandle } from "../lib/format";

/** Type filter chips (FR-25: filter by type). */
const TYPE_FILTERS: Array<{ type: NotificationType | "all"; label: string; icon: string }> = [
  { type: "all", label: "All", icon: "🔔" },
  { type: "like", label: "Likes", icon: "❤️" },
  { type: "repost", label: "Reposts", icon: "🔁" },
  { type: "follow", label: "Follows", icon: "👤" },
  { type: "reply", label: "Replies", icon: "💬" },
  { type: "mention", label: "Mentions", icon: "@" },
  { type: "profile_comment", label: "Wall", icon: "📖" },
];

const TYPE_LABEL: Record<string, string> = {
  like: "liked your post",
  repost: "reposted your post",
  follow: "followed you",
  reply: "replied to your post",
  mention: "mentioned you",
  profile_comment: "signed your wall",
};

export function NotificationBell() {
  const [open, setOpen] = useState(false);
  const [unread, setUnread] = useState(0);
  const [items, setItems] = useState<NotificationItem[]>([]);
  const [filter, setFilter] = useState<NotificationType | "all">("all");
  const [loading, setLoading] = useState(false);
  const [cursor, setCursor] = useState<string | null>(null);
  const bellRef = useRef<HTMLDivElement>(null);

  const refreshUnread = useCallback(() => {
    if (!isLoggedIn()) return;
    fetchUnreadCount().then(setUnread).catch(() => {});
  }, []);

  // Poll unread every 30s, paused while the tab is hidden (spec R-16).
  useEffect(() => {
    if (!isLoggedIn()) return;
    const poll = () => {
      if (document.hidden) return;
      refreshUnread();
    };
    poll();
    const interval = setInterval(poll, 30000);
    const onVis = () => {
      if (!document.hidden) poll();
    };
    document.addEventListener("visibilitychange", onVis);
    return () => {
      clearInterval(interval);
      document.removeEventListener("visibilitychange", onVis);
    };
  }, [refreshUnread]);

  // Real-time SSE delivery (FR-25): on any event, refresh the badge + list.
  useEffect(() => {
    if (!isLoggedIn()) return;
    const close = subscribeNotifications(
      () => {
        refreshUnread();
        loadList();
      },
      (n) => setUnread(n),
    );
    return close;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [refreshUnread, open]);

  const loadList = useCallback(async (reset = false) => {
    if (!isLoggedIn()) return;
    setLoading(true);
    try {
      const page = await fetchNotifications({
        type: filter === "all" ? undefined : filter,
        cursor: reset ? undefined : (cursor ?? undefined),
      });
      setItems((prev) => (reset ? page.notifications : [...prev, ...page.notifications]));
      setCursor(page.cursor);
    } catch {
      /* polling fallback covers transient failures */
    } finally {
      setLoading(false);
    }
  }, [filter, cursor]);

  // Load the feed when the dropdown opens (fresh read, type-filtered).
  useEffect(() => {
    if (!open) return;
    setItems([]);
    setCursor(null);
    refreshUnread();
    loadList(true);
  }, [open, filter, loadList, refreshUnread]);

  // Close on outside click.
  useEffect(() => {
    if (!open) return;
    const onDoc = (e: MouseEvent) => {
      if (bellRef.current && !bellRef.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", onDoc);
    return () => document.removeEventListener("mousedown", onDoc);
  }, [open]);

  if (!isLoggedIn()) return null;

  const openItem = async (n: NotificationItem) => {
    if (!n.read) {
      markNotificationRead(n.id)
        .then(() => {
          setItems((prev) => prev.map((x) => (x.id === n.id ? { ...x, read: true } : x)));
          refreshUnread();
        })
        .catch(() => {});
    }
    if (n.subject_uri) {
      // Best-effort: resolve the subject author's handle and navigate to
      // their profile where the post lives. Failures stay on the page.
      const did = n.subject_uri.split("/")[2];
      try {
        const resp = await fetch(
          `/xrpc/com.bytescape.appview.resolveHandle?did=${encodeURIComponent(did ?? "")}`,
        );
        if (resp.ok) {
          const data = await resp.json();
          const handle = (data.handle || "").replace(/\.bsky\.social$/, "").replace(/^@/, "");
          if (handle) {
            window.location.href = `/${handle}`;
          }
        }
      } catch {
        /* stay on page */
      }
    }
  };

  const markAll = () => {
    markAllNotificationsRead()
      .then(() => {
        setItems((prev) => prev.map((n) => ({ ...n, read: true })));
        setUnread(0);
      })
      .catch(() => {});
  };

  return (
    <div className="notification-bell" ref={bellRef}>
      <button
        className="notification-bell-btn"
        aria-label="Notifications"
        onClick={() => setOpen((o) => !o)}
      >
        🔔
        {unread > 0 && <span className="notification-badge">{unread > 9 ? "9+" : unread}</span>}
      </button>
      {open && (
        <div className="notification-dropdown">
          <div className="notification-dropdown-header">
            <span>NOTIFICATIONS</span>
            {unread > 0 && (
              <button className="notification-mark-read" onClick={markAll}>
                Mark all as read
              </button>
            )}
          </div>
          <div className="notification-filters">
            {TYPE_FILTERS.map((f) => (
              <button
                key={f.type}
                className={`notification-filter${filter === f.type ? " active" : ""}`}
                onClick={() => setFilter(f.type)}
              >
                {f.icon} {f.label}
              </button>
            ))}
          </div>
          <div className="notification-list">
            {items.length === 0 ? (
              <div className="notification-empty">
                {loading ? "Loading…" : "No notifications yet."}
              </div>
            ) : (
              items.map((n) => (
                <button
                  key={n.id}
                  className={`notification-item${n.read ? "" : " unread"}`}
                  onClick={() => openItem(n)}
                >
                  <span className="notification-item-avatar">
                    {n.actor_avatar_url ? (
                      <img src={n.actor_avatar_url} alt="" />
                    ) : (
                      <span className="notification-item-avatar-fallback">👤</span>
                    )}
                  </span>
                  <span className="notification-item-body">
                    <span className="notification-item-text">
                      <strong>{displayHandle(n.actor_handle ?? "")}</strong> {TYPE_LABEL[n.type] ?? n.type}
                    </span>
                    {n.subject_text && (
                      <span className="notification-item-subject">“{n.subject_text}”</span>
                    )}
                    <span className="notification-item-time">{formatTime(n.created_at)}</span>
                  </span>
                </button>
              ))
            )}
          </div>
          {cursor && items.length > 0 && (
            <button className="notification-load-more" onClick={() => loadList()} disabled={loading}>
              {loading ? "Loading…" : "Load more"}
            </button>
          )}
        </div>
      )}
    </div>
  );
}

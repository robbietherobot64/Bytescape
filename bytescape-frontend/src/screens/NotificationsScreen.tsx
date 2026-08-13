/**
 * NotificationsScreen — full notification feed (spec 4.1, FR-25).
 * Reverse-chronological feed with type filtering, pagination, real-time polling.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import type { NotificationItem, NotificationType } from "../lib/notification-types";
import { NOTIFICATION_FILTERS, NOTIFICATION_TYPE_META } from "../lib/notification-types";
import {
  fetchNotifications,
  fetchUnreadCount,
  markNotificationRead,
  markAllNotificationsRead,
} from "../lib/notifications-api";
import { formatTime, displayHandle } from "../lib/format";
import { showToast } from "../components/shared/Toast";

type Status = "loading" | "error" | "ready";

export function NotificationsScreen() {
  const [notifications, setNotifications] = useState<NotificationItem[]>([]);
  const [status, setStatus] = useState<Status>("loading");
  const [activeFilter, setActiveFilter] = useState<NotificationType | "all">("all");
  const [cursor, setCursor] = useState<string | null>(null);
  const [hasMore, setHasMore] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [unreadCount, setUnreadCount] = useState(0);
  const navigate = useNavigate();
  const pollRef = useRef<number>(0);

  const load = useCallback(
    async (reset = true) => {
      if (reset) setStatus("loading");
      try {
        const res = await fetchNotifications({
          type: activeFilter === "all" ? undefined : activeFilter,
          cursor: reset ? undefined : cursor ?? undefined,
          limit: 20,
        });
        if (reset) {
          setNotifications(res.notifications);
        } else {
          setNotifications((prev) => [...prev, ...res.notifications]);
        }
        setCursor(res.cursor);
        setHasMore(res.has_more);
        setStatus("ready");
      } catch {
        setStatus("error");
      }
    },
    [activeFilter, cursor],
  );

  // Initial load + filter change
  useEffect(() => {
    setCursor(null);
    setHasMore(false);
    load(true);
  }, [activeFilter]);

  // Poll unread count every 30s (paused when tab hidden)
  useEffect(() => {
    const poll = () => {
      if (document.hidden) return;
      fetchUnreadCount().then(setUnreadCount).catch(() => {});
    };
    poll();
    pollRef.current = setInterval(poll, 30000);
    const onVis = () => { if (!document.hidden) poll(); };
    document.addEventListener("visibilitychange", onVis);
    return () => {
      clearInterval(pollRef.current);
      document.removeEventListener("visibilitychange", onVis);
    };
  }, []);

  // Dispatch bell sync event when unread count changes
  useEffect(() => {
    document.dispatchEvent(
      new CustomEvent("bytescape:notificationsUpdated", { detail: { count: unreadCount } }),
    );
  }, [unreadCount]);

  const handleLoadMore = async () => {
    if (!hasMore || loadingMore) return;
    setLoadingMore(true);
    try {
      const res = await fetchNotifications({
        type: activeFilter === "all" ? undefined : activeFilter,
        cursor: cursor ?? undefined,
        limit: 20,
      });
      setNotifications((prev) => [...prev, ...res.notifications]);
      setCursor(res.cursor);
      setHasMore(res.has_more);
    } catch {
      // ignore
    } finally {
      setLoadingMore(false);
    }
  };

  const handleMarkRead = async (id: string) => {
    setNotifications((prev) =>
      prev.map((n) => (n.id === id ? { ...n, read: true } : n)),
    );
    setUnreadCount((c) => Math.max(0, c - 1));
    try {
      await markNotificationRead(id);
    } catch {
      // revert on failure? not critical
    }
  };

  const handleMarkAllRead = async () => {
    setNotifications((prev) => prev.map((n) => ({ ...n, read: true })));
    setUnreadCount(0);
    try {
      await markAllNotificationsRead();
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Failed to mark all read", "error");
    }
  };

  const handleNotificationClick = (n: NotificationItem) => {
    if (!n.read) handleMarkRead(n.id);
    // Navigate to the relevant target
    if (n.type === "follow" || n.type === "profile_comment") {
      if (n.actor_handle) navigate(`/@${n.actor_handle}`);
    } else if (n.subject_uri) {
      // For post-related notifications, go to the feed (no single-post route yet)
      navigate("/");
    }
  };

  const getActionText = (n: NotificationItem): string => {
    const meta = NOTIFICATION_TYPE_META[n.type];
    return meta?.label ?? n.type;
  };

  const getTypeIcon = (n: NotificationItem): string => {
    return NOTIFICATION_TYPE_META[n.type]?.icon ?? "🔔";
  };

  return (
    <div className="notifications-screen">
      <div className="notifications-shell">
        <h1 className="notifications-title">NOTIFICATIONS</h1>

        {/* Filter bar */}
        <div className="notif-filter-bar" role="tablist">
          {NOTIFICATION_FILTERS.map((f) => (
            <button
              key={f.id}
              role="tab"
              aria-selected={activeFilter === f.id}
              className={`notif-filter-chip${activeFilter === f.id ? " active" : ""}`}
              onClick={() => setActiveFilter(f.id as NotificationType | "all")}
            >
              {f.icon} {f.label}
            </button>
          ))}
          {unreadCount > 0 && (
            <button
              className="notif-mark-all-read"
              onClick={handleMarkAllRead}
              aria-label="Mark all notifications as read"
            >
              Mark all read
            </button>
          )}
        </div>

        {/* Content */}
        {status === "loading" ? (
          <div className="notif-list">
            {[1, 2, 3].map((i) => (
              <div className="notif-skeleton" key={i}>
                <div className="skeleton notif-skel-avatar" />
                <div className="skeleton notif-skel-text" />
                <div className="skeleton notif-skel-time" />
              </div>
            ))}
          </div>
        ) : status === "error" ? (
          <div className="notif-empty">
            <div className="notif-empty-icon">⚠️</div>
            <div className="notif-empty-title">Failed to load notifications</div>
            <button className="notif-retry" onClick={() => load(true)}>
              RETRY
            </button>
          </div>
        ) : notifications.length === 0 ? (
          <div className="notif-empty">
            <div className="notif-empty-icon">🔔</div>
            <div className="notif-empty-title">No notifications yet</div>
            <div className="notif-empty-desc">
              When someone interacts with your posts or profile, you'll see it here.
            </div>
          </div>
        ) : (
          <div className="notif-list">
            {notifications.map((n) => (
              <div
                key={n.id}
                className={`notif-item${n.read ? "" : " unread"}`}
                onClick={() => handleNotificationClick(n)}
                role="article"
                tabIndex={0}
                aria-label={`${n.actor_handle ?? "Someone"} ${getActionText(n)} — ${formatTime(n.created_at)}`}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    handleNotificationClick(n);
                  }
                }}
              >
                {!n.read && <span className="notif-unread-dot" />}
                <div className="notif-avatar">
                  {n.actor_avatar_url ? (
                    <img src={n.actor_avatar_url} alt="" />
                  ) : (
                    <span className="avatar-fallback">
                      {(n.actor_handle ?? "?")[0]?.toUpperCase()}
                    </span>
                  )}
                </div>
                <div className="notif-body">
                  <div className="notif-text">
                    <span className="notif-actor">{displayHandle(n.actor_handle ?? "unknown")}</span>
                    {" "}
                    <span className="notif-action">{getActionText(n)}</span>
                    {n.subject_text && (
                      <span className="notif-preview">
                        {" — "}
                        {n.subject_text.length > 60
                          ? n.subject_text.slice(0, 60) + "…"
                          : n.subject_text}
                      </span>
                    )}
                  </div>
                  <div className="notif-meta">
                    <span className="notif-type-icon">{getTypeIcon(n)}</span>
                    <span className="notif-time">{formatTime(n.created_at)}</span>
                  </div>
                </div>
              </div>
            ))}

            {hasMore && (
              <div className="notif-load-more-container">
                <button
                  className="notif-load-more"
                  onClick={handleLoadMore}
                  disabled={loadingMore}
                >
                  {loadingMore ? "Loading…" : "> LOAD MORE NOTIFICATIONS"}
                </button>
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

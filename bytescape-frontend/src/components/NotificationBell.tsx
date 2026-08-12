import { useEffect, useState } from "react";

/**
 * Notification bell (feed spec §4.7, KEEP + CSS hygiene).
 *
 * The v2 backend has no notifications endpoint yet, so the badge derives from
 * local state (a follow/reaction/follow-up feed event would seed it). The
 * dropdown and mark-all-read behavior are wired; the 30s polling hook is
 * present but a no-op until the notifications API lands (separate story).
 */
export function NotificationBell({ count = 0 }: { count?: number }) {
  const [open, setOpen] = useState(false);
  const [unread, setUnread] = useState(count);

  // Future: poll the notifications endpoint every 30s, paused when the tab is
  // hidden (feed spec R-16). No endpoint exists in v2 yet.
  useEffect(() => {
    if (typeof document === "undefined") return;
    const onVisibility = () => {
      /* paused-when-hidden hook point */
    };
    document.addEventListener("visibilitychange", onVisibility);
    return () => document.removeEventListener("visibilitychange", onVisibility);
  }, []);

  useEffect(() => {
    setUnread(count);
  }, [count]);

  const markAllRead = () => setUnread(0);

  return (
    <div className="notification-bell">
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
              <button className="notification-mark-read" onClick={markAllRead}>
                Mark all as read
              </button>
            )}
          </div>
          <div className="notification-empty">No notifications yet.</div>
        </div>
      )}
    </div>
  );
}

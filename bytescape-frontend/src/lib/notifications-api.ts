/**
 * Notifications API layer (FR-25, BYTES-60) — the in-app notification feed.
 * Endpoints mounted in api/mod.rs: list (type-filterable), unread badge,
 * mark-read / mark-all-read, and the real-time SSE stream.
 */
import type { NotificationItem, NotificationsResponse } from "./notification-types";

const API_BASE = ""; // proxied by vite in dev

function authHeaders(): Record<string, string> {
  const token = localStorage.getItem("bytescape_access_token");
  return token ? { Authorization: `Bearer ${token}` } : {};
}

function isLoggedIn(): boolean {
  return !!localStorage.getItem("bytescape_access_token");
}

/** GET /api/notifications — notification feed, newest first. `type` narrows
 *  to one kind; `cursor` keyset-paginates (ISO timestamp). */
export async function fetchNotifications(params: {
  type?: NotificationItem["type"];
  cursor?: string;
  limit?: number;
} = {}): Promise<NotificationsResponse> {
  const qs = new URLSearchParams();
  if (params.type) qs.set("type", params.type);
  if (params.cursor) qs.set("cursor", params.cursor);
  if (params.limit) qs.set("limit", String(params.limit));
  const q = qs.toString();
  const resp = await fetch(`${API_BASE}/api/notifications${q ? `?${q}` : ""}`, {
    headers: authHeaders(),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Failed to load notifications (${resp.status})`);
  }
  const body = await resp.json();
  // The server returns `{ notifications, cursor }`; has_more is derived from
  // the page size (server fetches limit + 1 rows, so a full page means more).
  const limit = params.limit ?? 30;
  return {
    ...body,
    has_more: Array.isArray(body.notifications) && body.notifications.length > limit,
  };
}

/** GET /api/notifications/unread-count — badge count for the bell. */
export async function fetchUnreadCount(): Promise<number> {
  const resp = await fetch(`${API_BASE}/api/notifications/unread-count`, {
    headers: authHeaders(),
  });
  if (!resp.ok) return 0;
  const body = await resp.json().catch(() => ({ unread: 0 }));
  return Number(body.unread ?? 0);
}

/** POST /api/notifications/{id}/read — mark a single notification read. */
export async function markNotificationRead(id: string): Promise<void> {
  const resp = await fetch(`${API_BASE}/api/notifications/${encodeURIComponent(id)}/read`, {
    method: "POST",
    headers: authHeaders(),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || "Failed to mark notification read");
  }
}

/** POST /api/notifications/read-all — clear the unread badge. */
export async function markAllNotificationsRead(): Promise<void> {
  const resp = await fetch(`${API_BASE}/api/notifications/read-all`, {
    method: "POST",
    headers: authHeaders(),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || "Failed to mark all read");
  }
}

/**
 * GET /api/notifications/stream — real-time SSE delivery (FR-25).
 * EventSource cannot set Authorization headers, so the access token is passed
 * as a `?token=` query param (same pattern as the import progress stream).
 * Fires `onNotification` for each `notification` event and `onReady(unread)`
 * on connect. Returns a cleanup function; safe to call when logged out.
 */
export function subscribeNotifications(
  onNotification: (n: { id: string; type: string; actor_did: string }) => void,
  onReady?: (unread: number) => void,
): () => void {
  const token = localStorage.getItem("bytescape_access_token");
  if (!token) return () => {};

  const source = new EventSource(
    `${API_BASE}/api/notifications/stream?token=${encodeURIComponent(token)}`,
  );
  source.addEventListener("notification", (e) => {
    try {
      onNotification(JSON.parse((e as MessageEvent).data));
    } catch {
      /* malformed event — ignore, polling fallback covers it */
    }
  });
  source.addEventListener("ready", (e) => {
    try {
      const data = JSON.parse((e as MessageEvent).data);
      onReady?.(Number(data.unread ?? 0));
    } catch {
      /* ignore */
    }
  });
  return () => source.close();
}

export { isLoggedIn };

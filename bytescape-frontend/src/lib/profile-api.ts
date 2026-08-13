/**
 * Profile API layer — calls the v2 profile endpoints mounted in api/mod.rs.
 * Widget/layout persistence is an app-DB concern for both user classes (AD-01b);
 * the frontend just calls this API.
 */
import type {
  Profile,
  ProfileEditInput,
  ProfileFeedResponse,
  FollowEntry,
  CommentEntry,
  WallEntry,
} from "./profile-types";

const API_BASE = ""; // proxied by vite in dev

function authHeaders(): Record<string, string> {
  const token = localStorage.getItem("bytescape_access_token");
  return token ? { Authorization: `Bearer ${token}` } : {};
}

/** GET /api/profile/{handle} — public profile (FR-9). Sends the bearer token
 *  when a session exists so the server can set viewer-relative fields
 *  (is_own, is_following); anonymous visitors simply send no auth. */
export async function fetchProfile(handle: string): Promise<Profile> {
  const resp = await fetch(`${API_BASE}/api/profile/${encodeURIComponent(handle)}`, {
    headers: authHeaders(),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Failed to load profile (${resp.status})`);
  }
  return resp.json();
}

/** GET /api/profile/me — own profile (auth required). */
export async function fetchMyProfile(): Promise<Profile> {
  const resp = await fetch(`${API_BASE}/api/profile/me`, { headers: authHeaders() });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Failed to load your profile (${resp.status})`);
  }
  return resp.json();
}

/** PUT /api/profile/me — the v1 save path, kept verbatim (decision 2026-08-09). */
export async function updateMyProfile(input: ProfileEditInput): Promise<Profile> {
  const resp = await fetch(`${API_BASE}/api/profile/me`, {
    method: "PUT",
    headers: { "Content-Type": "application/json", ...authHeaders() },
    body: JSON.stringify(input),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Failed to save profile (${resp.status})`);
  }
  return resp.json();
}

/** GET /api/profile/{handle}/feed — unified profile feed (FR-11). */
export async function fetchProfileFeed(
  handle: string,
  params: { cursor?: string; source?: string; content_type?: string; limit?: number } = {},
): Promise<ProfileFeedResponse> {
  const qs = new URLSearchParams();
  if (params.cursor) qs.set("cursor", params.cursor);
  if (params.source) qs.set("source", params.source);
  if (params.content_type) qs.set("content_type", params.content_type);
  if (params.limit) qs.set("limit", String(params.limit));
  const q = qs.toString();
  const resp = await fetch(
    `${API_BASE}/api/profile/${encodeURIComponent(handle)}/feed${q ? `?${q}` : ""}`,
  );
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Failed to load feed (${resp.status})`);
  }
  return resp.json();
}

/** POST /api/profile/{handle}/follow — follow a profile (FR-10). */
export async function followProfile(handle: string): Promise<void> {
  const resp = await fetch(`${API_BASE}/api/profile/${encodeURIComponent(handle)}/follow`, {
    method: "POST",
    headers: authHeaders(),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || "Failed to follow");
  }
}

/** DELETE /api/profile/{handle}/follow — unfollow a profile. */
export async function unfollowProfile(handle: string): Promise<void> {
  const resp = await fetch(`${API_BASE}/api/profile/${encodeURIComponent(handle)}/follow`, {
    method: "DELETE",
    headers: authHeaders(),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || "Failed to unfollow");
  }
}

/** GET /api/profile/{handle}/followers */
export async function fetchFollowers(handle: string): Promise<FollowEntry[]> {
  const resp = await fetch(`${API_BASE}/api/profile/${encodeURIComponent(handle)}/followers`);
  if (!resp.ok) return [];
  return resp.json();
}

/** GET /api/profile/{handle}/following */
export async function fetchFollowing(handle: string): Promise<FollowEntry[]> {
  const resp = await fetch(`${API_BASE}/api/profile/${encodeURIComponent(handle)}/following`);
  if (!resp.ok) return [];
  return resp.json();
}

/** GET /api/profile/{handle}/comments — visitor-counter comments (6.8). */
export async function fetchComments(handle: string): Promise<CommentEntry[]> {
  const resp = await fetch(`${API_BASE}/api/profile/${encodeURIComponent(handle)}/comments`);
  if (!resp.ok) return [];
  return resp.json();
}

/** POST /api/profile/{handle}/comments — leave a comment (login required). */
export async function postComment(handle: string, text: string): Promise<CommentEntry> {
  const resp = await fetch(`${API_BASE}/api/profile/${encodeURIComponent(handle)}/comments`, {
    method: "POST",
    headers: { "Content-Type": "application/json", ...authHeaders() },
    body: JSON.stringify({ text }),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || "Failed to post comment");
  }
  return resp.json();
}

/** DELETE /api/profile/{handle}/comments/{id} — owner deletes a comment. */
export async function deleteComment(handle: string, id: string): Promise<void> {
  const resp = await fetch(
    `${API_BASE}/api/profile/${encodeURIComponent(handle)}/comments/${id}`,
    { method: "DELETE", headers: authHeaders() },
  );
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || "Failed to delete comment");
  }
}

/** GET /api/profile/{handle}/wall — wall posts (FR-24, launch scope). */
export async function fetchWall(handle: string): Promise<WallEntry[]> {
  const resp = await fetch(`${API_BASE}/api/profile/${encodeURIComponent(handle)}/wall`);
  if (!resp.ok) return [];
  return resp.json();
}

/** POST /api/profile/{handle}/wall — sign the guestbook (login required). */
export async function postWall(handle: string, text: string): Promise<WallEntry> {
  const resp = await fetch(`${API_BASE}/api/profile/${encodeURIComponent(handle)}/wall`, {
    method: "POST",
    headers: { "Content-Type": "application/json", ...authHeaders() },
    body: JSON.stringify({ text }),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || "Failed to post wall entry");
  }
  return resp.json();
}

/** DELETE /api/profile/{handle}/wall/{id} — owner deletes a wall entry. */
export async function deleteWall(handle: string, id: string): Promise<void> {
  const resp = await fetch(
    `${API_BASE}/api/profile/${encodeURIComponent(handle)}/wall/${id}`,
    { method: "DELETE", headers: authHeaders() },
  );
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || "Failed to delete wall entry");
  }
}

/** POST /api/profile/{handle}/wall/{id}/promote — the profile owner promotes
 *  a wall entry to a regular post in their own feed (FR-24). */
export async function promoteWall(
  handle: string,
  id: string,
): Promise<{ uri: string; post: unknown }> {
  const resp = await fetch(
    `${API_BASE}/api/profile/${encodeURIComponent(handle)}/wall/${encodeURIComponent(id)}/promote`,
    { method: "POST", headers: authHeaders() },
  );
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || "Failed to promote wall entry");
  }
  return resp.json();
}

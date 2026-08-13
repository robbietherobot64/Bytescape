/**
 * Mutes API layer (FR-26, BYTES-61).
 *
 * One-directional mute list: add, remove, view. Enforcement is server-side
 * (the feed filters muted authors; notification inserts are suppressed), so
 * this layer only manages the list the Settings → Privacy & Safety screen
 * renders. All calls require the access token.
 */
import type { ProfileHit } from "./search-api";

const API_BASE = ""; // proxied by vite in dev

function authHeaders(): Record<string, string> {
  const token = localStorage.getItem("bytescape_access_token");
  return token ? { Authorization: `Bearer ${token}` } : {};
}

async function parseError(res: Response): Promise<Error> {
  let message = `Request failed (${res.status})`;
  try {
    const body = await res.json();
    if (body && typeof body.message === "string") message = body.message;
  } catch {
    /* non-JSON error body */
  }
  return new Error(message);
}

// ── Types ───────────────────────────────────────────────────────────

export interface MutedAccount {
  did: string;
  handle: string;
  display_name: string | null;
  avatar_url: string | null;
  created_at: string;
}

export interface MuteListResponse {
  muted: MutedAccount[];
}

export interface MuteResponse {
  muted: boolean;
  account: MutedAccount;
}

/** GET /api/mutes — the viewer's muted accounts, newest first. */
export async function fetchMutes(): Promise<MuteListResponse> {
  const res = await fetch(`${API_BASE}/api/mutes`, { headers: authHeaders() });
  if (!res.ok) throw await parseError(res);
  return res.json();
}

/** Whether one specific account is muted (used by profile headers). */
export async function checkMuted(did: string): Promise<{ muted: boolean; account: MutedAccount | null }> {
  const { muted } = await fetchMutes();
  const account = muted.find((m) => m.did === did) ?? null;
  return { muted: account !== null, account };
}

/** POST /api/mutes — mute an account (idempotent). */
export async function muteAccount(did: string): Promise<MuteResponse> {
  const res = await fetch(`${API_BASE}/api/mutes`, {
    method: "POST",
    headers: { "Content-Type": "application/json", ...authHeaders() },
    body: JSON.stringify({ did }),
  });
  if (!res.ok) throw await parseError(res);
  return res.json();
}

/** DELETE /api/mutes/{did} — unmute an account (idempotent). */
export async function unmuteAccount(did: string): Promise<{ muted: boolean; did: string }> {
  const res = await fetch(`${API_BASE}/api/mutes/${encodeURIComponent(did)}`, {
    method: "DELETE",
    headers: authHeaders(),
  });
  if (!res.ok) throw await parseError(res);
  return res.json();
}

/** GET /api/search?q= — user search narrowed to profile hits for the mute picker. */
export async function searchUsers(q: string): Promise<ProfileHit[]> {
  const res = await fetch(`${API_BASE}/api/search?q=${encodeURIComponent(q)}`);
  if (!res.ok) throw await parseError(res);
  const body = await res.json();
  return body?.groups?.profiles ?? [];
}

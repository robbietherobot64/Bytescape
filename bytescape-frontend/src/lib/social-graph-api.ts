/**
 * Social Graph Reconstruction API layer (FR-4).
 *
 * Discovery: GET /api/social-graph/discover → matched contacts with
 *   confidence scoring (high/medium/low).
 * Follow: POST /api/social-graph/follow → follow one or all.
 */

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

// ── Types ───────────────────────────────────────────────────────────────

export interface SuggestedFollow {
  did: string;
  handle: string;
  display_name?: string | null;
  avatar_url?: string | null;
  confidence: "high" | "medium" | "low";
  reason: string;
  source_platforms: string[];
  already_following: boolean;
  account_type?: string | null;
}

export interface DiscoverResponse {
  suggestions: SuggestedFollow[];
  total: number;
}

export interface FollowResponse {
  followed: string[];
  failed: { did: string; error: string }[];
}

// ── Endpoints ───────────────────────────────────────────────────────────

/** GET /api/social-graph/discover — matched contacts with confidence. */
export async function discoverContacts(): Promise<DiscoverResponse> {
  const res = await fetch(`${API_BASE}/api/social-graph/discover`, {
    headers: authHeaders(),
  });
  if (!res.ok) throw await parseError(res);
  return res.json();
}

/** POST /api/social-graph/follow — follow one or all matched contacts. */
export async function followContacts(params: {
  did?: string;
  follow_all?: boolean;
  min_confidence?: string;
}): Promise<FollowResponse> {
  const res = await fetch(`${API_BASE}/api/social-graph/follow`, {
    method: "POST",
    headers: { ...authHeaders(), "Content-Type": "application/json" },
    body: JSON.stringify(params),
  });
  if (!res.ok) throw await parseError(res);
  return res.json();
}

/**
 * API utility functions for Bluesky OAuth authentication.
 */

const API_BASE = ""; // proxied by vite in dev

export interface AuthUser {
  id: string;
  username: string;
  did: string | null;
  user_type: string;
  display_name: string | null;
  avatar_url: string | null;
}

export interface AuthResponse {
  access_token: string;
  refresh_token: string;
  user: AuthUser;
}

/**
 * Start the Bluesky OAuth flow.
 * Returns the authorization URL to redirect to.
 */
export async function startBlueskyAuth(redirectAfter?: string): Promise<{ authorization_url: string; state: string }> {
  const params = redirectAfter ? `?redirect_after=${encodeURIComponent(redirectAfter)}` : "";
  const resp = await fetch(`${API_BASE}/api/auth/bluesky/authorize${params}`);
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Failed to start OAuth flow (${resp.status})`);
  }
  return resp.json();
}

/**
 * Refresh the session using a refresh token.
 */
export async function refreshSession(refreshToken: string): Promise<AuthResponse> {
  const resp = await fetch(`${API_BASE}/api/auth/refresh`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ refresh_token: refreshToken }),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Refresh failed (${resp.status})`);
  }
  return resp.json();
}

/**
 * Get the current user from a JWT access token.
 */
export async function getCurrentUser(accessToken: string): Promise<AuthUser> {
  const resp = await fetch(`${API_BASE}/api/auth/me`, {
    headers: { Authorization: `Bearer ${accessToken}` },
  });
  if (!resp.ok) throw new Error("Not authenticated");
  return resp.json();
}

/** Store tokens in localStorage. */
export function storeTokens(accessToken: string, refreshToken: string, userType?: string): void {
  localStorage.setItem("bytescape_access_token", accessToken);
  localStorage.setItem("bytescape_refresh_token", refreshToken);
  if (userType) localStorage.setItem("bytescape_user_type", userType);
}

/** Clear stored tokens and user type. */
export function clearTokens(): void {
  localStorage.removeItem("bytescape_access_token");
  localStorage.removeItem("bytescape_refresh_token");
  localStorage.removeItem("bytescape_user_type");
}

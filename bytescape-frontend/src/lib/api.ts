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
  // Drop the cached app-wide appearance so pre-auth screens (login) always
  // render the default Bytescape theme (BYTES-54).
  localStorage.removeItem("bytescape_appearance_cache");
}

// ── Native signup / login (FR-30) ──────────────────────────────────

export interface RegisterResponse {
  user_id: string;
  username: string;
  email: string;
  status: string;
  verification_required: boolean;
  /** Present only in dev (SMTP disabled): the code to submit. */
  dev_code: string | null;
}

export interface RegisterInput {
  username: string;
  email: string;
  password: string;
  invite_code?: string;
  captcha_token?: string;
}

/** Create a native account (invite-gated, pending until email verified). */
export async function register(input: RegisterInput): Promise<RegisterResponse> {
  const resp = await fetch(`${API_BASE}/api/auth/register`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(input),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Signup failed (${resp.status})`);
  }
  return resp.json();
}

/** Verify a 6-digit email code; on success returns a session (auto-login). */
export async function verifyEmail(email: string, code: string): Promise<AuthResponse> {
  const resp = await fetch(`${API_BASE}/api/auth/verify-email`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ email, code }),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Verification failed (${resp.status})`);
  }
  return resp.json();
}

/** Password login for native accounts (identifier = handle or email). */
export async function login(identifier: string, password: string): Promise<AuthResponse> {
  const resp = await fetch(`${API_BASE}/api/auth/login`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ identifier, password }),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Login failed (${resp.status})`);
  }
  return resp.json();
}

// ── Password reset ─────────────────────────────────────────────────

export interface RequestPasswordResetResponse {
  message: string;
  dev_token: string | null;
}

/** Request a password reset link for a native account. */
export async function requestPasswordReset(email: string): Promise<RequestPasswordResetResponse> {
  const resp = await fetch(`${API_BASE}/api/auth/request-password-reset`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ email }),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Reset request failed (${resp.status})`);
  }
  return resp.json();
}

/** Complete a password reset with token + new password. */
export async function resetPassword(token: string, newPassword: string): Promise<AuthResponse> {
  const resp = await fetch(`${API_BASE}/api/auth/reset-password`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ token, new_password: newPassword }),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Password reset failed (${resp.status})`);
  }
  return resp.json();
}

// ── Account deletion ───────────────────────────────────────────────

/** Delete the authenticated user's account. Password required for native accounts. */
export async function deleteAccount(password?: string): Promise<{ message: string }> {
  const accessToken = localStorage.getItem("bytescape_access_token");
  if (!accessToken) throw new Error("Not authenticated");

  const resp = await fetch(`${API_BASE}/api/auth/account`, {
    method: "DELETE",
    headers: {
      "Content-Type": "application/json",
      Authorization: `Bearer ${accessToken}`,
    },
    body: JSON.stringify({ password }),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Account deletion failed (${resp.status})`);
  }
  return resp.json();
}

/** Logout: revoke the current refresh token and clear local storage. */
export async function logout(): Promise<void> {
  const refreshToken = localStorage.getItem("bytescape_refresh_token");
  if (refreshToken) {
    try {
      await fetch(`${API_BASE}/api/auth/logout`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ refresh_token: refreshToken }),
      });
    } catch {
      // Ignore logout errors — clear local state regardless.
    }
  }
  clearTokens();
}

// ── Account info (FR-27 / FR-14 cross-post availability) ───────────

export interface LinkedAccountInfo {
  provider: string;
  external_id: string;
  external_username: string | null;
  can_crosspost: boolean;
}

export interface InviteCodeInfo {
  code: string;
  max_uses: number;
  use_count: number;
  remaining: number;
  is_active: boolean;
}

export interface AccountInfo {
  id: string;
  handle: string;
  did: string | null;
  user_type: string;
  email: string | null;
  email_verified: boolean;
  display_name: string | null;
  avatar_url: string | null;
  linked_accounts: LinkedAccountInfo[];
  created_at: string;
  pds_endpoint: string | null;
  invite_code: InviteCodeInfo | null;
  signing_key_fingerprint: string | null;
}

/**
 * Fetch the authenticated user's account info + linked accounts
 * (GET /api/accounts/me). Used by the composer to enable the Bluesky
 * cross-post toggle when a linked OAuth account exists (FR-14).
 */
export async function fetchAccountInfo(): Promise<AccountInfo> {
  const accessToken = localStorage.getItem("bytescape_access_token");
  if (!accessToken) throw new Error("Not authenticated");
  const resp = await fetch(`${API_BASE}/api/accounts/me`, {
    headers: { Authorization: `Bearer ${accessToken}` },
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Account fetch failed (${resp.status})`);
  }
  return resp.json();
}

// ── Account management (Accounts screen, FR-27 / FR-14 / FR-30) ─────

/** Change the account password (Bytescape-hosted accounts only). */
export async function changePassword(currentPassword: string, newPassword: string): Promise<{ message: string }> {
  const accessToken = localStorage.getItem("bytescape_access_token");
  if (!accessToken) throw new Error("Not authenticated");
  const resp = await fetch(`${API_BASE}/api/accounts/password`, {
    method: "PATCH",
    headers: {
      "Content-Type": "application/json",
      Authorization: `Bearer ${accessToken}`,
    },
    body: JSON.stringify({ current_password: currentPassword, new_password: newPassword }),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Password change failed (${resp.status})`);
  }
  return resp.json();
}

/** Unlink the Bluesky account used for cross-posting (FR-14). */
export async function unlinkBluesky(): Promise<{ unlinked: boolean }> {
  const accessToken = localStorage.getItem("bytescape_access_token");
  if (!accessToken) throw new Error("Not authenticated");
  const resp = await fetch(`${API_BASE}/api/accounts/link/bluesky`, {
    method: "DELETE",
    headers: { Authorization: `Bearer ${accessToken}` },
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Unlink failed (${resp.status})`);
  }
  return resp.json();
}

/** Resend the email verification code (Bytescape-hosted accounts). */
export async function resendVerification(email: string): Promise<{ message: string }> {
  const resp = await fetch(`${API_BASE}/api/auth/resend-verification`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ email }),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Resend failed (${resp.status})`);
  }
  return resp.json();
}

/** Fetch the GDPR data export as a JSON object (GET /api/accounts/export). */
export async function exportAccountData(): Promise<unknown> {
  const accessToken = localStorage.getItem("bytescape_access_token");
  if (!accessToken) throw new Error("Not authenticated");
  const resp = await fetch(`${API_BASE}/api/accounts/export`, {
    headers: { Authorization: `Bearer ${accessToken}` },
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Export failed (${resp.status})`);
  }
  return resp.json();
}

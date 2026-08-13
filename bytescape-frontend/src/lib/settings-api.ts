/**
 * Settings API layer — app-wide preferences (BYTES-54, FR-9 appearance).
 * All settings live in the app DB for both user classes (AD-01b).
 */
import type { WidgetTheme } from "./profile-types";

const API_BASE = ""; // proxied by vite in dev

function authHeaders(): Record<string, string> {
  const token = localStorage.getItem("bytescape_access_token");
  return token ? { Authorization: `Bearer ${token}` } : {};
}

export interface UserSettings {
  theme: Record<string, unknown> | null;
  theme_app_wide: boolean;
  custom_css: string | null;
  widget_themes: WidgetTheme[] | null;
}

/** GET /api/settings — full settings blob (BYTES-54: appearance fields). */
export async function fetchSettings(): Promise<UserSettings> {
  const resp = await fetch(`${API_BASE}/api/settings`, { headers: authHeaders() });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Failed to load settings (${resp.status})`);
  }
  return resp.json();
}

export interface AppearanceInput {
  theme?: Record<string, unknown> | null;
  theme_app_wide?: boolean;
  /** Omit to keep; null/empty clears. */
  custom_css?: string | null;
}

/** PATCH /api/settings/appearance — save theme + app-wide toggle + custom CSS. */
export async function saveAppearance(input: AppearanceInput): Promise<UserSettings> {
  const resp = await fetch(`${API_BASE}/api/settings/appearance`, {
    method: "PATCH",
    headers: { "Content-Type": "application/json", ...authHeaders() },
    body: JSON.stringify(input),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => ({}));
    throw new Error(body.message || `Failed to save appearance (${resp.status})`);
  }
  return resp.json();
}

/**
 * Games directory API layer (FR-18, BYTES-64) — a discovery portal for AT
 * Protocol games. Users log into games with their Bluesky identity; Bytescape
 * never hosts game code — every entry links out to the game's own site.
 */

const API_BASE = ""; // proxied by vite in dev

export interface GameEntry {
  id: number;
  name: string;
  description: string;
  url: string;
  logo_url?: string | null;
  category?: string | null;
  featured: boolean;
}

export interface GamesResponse {
  games: GameEntry[];
  count: number;
}

/** GET /api/games — the games directory (featured first). */
export async function fetchGames(category?: string): Promise<GamesResponse> {
  const sp = new URLSearchParams();
  if (category) sp.set("category", category);
  const resp = await fetch(`${API_BASE}/api/games?${sp}`);
  if (!resp.ok) throw new Error(`Games fetch failed (${resp.status})`);
  return resp.json();
}

/** GET /api/games/categories — distinct directory categories. */
export async function fetchGameCategories(): Promise<string[]> {
  const resp = await fetch(`${API_BASE}/api/games/categories`);
  if (!resp.ok) throw new Error(`Game categories fetch failed (${resp.status})`);
  const data = await resp.json();
  return data.categories ?? [];
}

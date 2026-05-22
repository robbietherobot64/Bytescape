/**
 * Universal API bridge — replaces direct Tauri invoke() calls.
 *
 * In development (local web), calls fetch() against localhost:8080.
 * When running inside Tauri, delegates to @tauri-apps/api/core invoke.
 *
 * This lets App.tsx and components use the same code path
 * regardless of whether the app is running as a web app or a Tauri desktop app.
 */

const API_BASE = 'http://localhost:8080';

/** Returns true if we're inside a Tauri webview */
function isTauri(): boolean {
  try { return typeof window !== 'undefined' && (window as any).__TAURI_INTERNALS__ !== undefined; } catch { return false; }
}

/** Call a backend command — works for both Tauri IPC and REST API. */
export async function api<T>(cmd: string, args?: Record<string, any>): Promise<T> {
  if (isTauri()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }

  // REST API path: map snake_case commands to REST endpoints
  const endpoint = cmdToEndpoint(cmd, args);
  const h: Record<string, string> = { 'Content-Type': 'application/json' };
  const t = localStorage.getItem('bytescape_token');
  if (t) h['Authorization'] = `Bearer ${t}`;

  const res = await fetch(`${API_BASE}${endpoint.path}`, {
    method: endpoint.method,
    headers: h,
    body: endpoint.method !== 'GET' ? JSON.stringify(endpoint.body) : undefined,
  });

  if (!res.ok) throw new Error(await res.text());
  return res.json();
}

type Endpoint = { method: string; path: string; body?: any };

function cmdToEndpoint(cmd: string, args?: Record<string, any>): Endpoint {
  // Auth commands
  if (cmd === 'check_auth_status') {
    // Check JWT in localStorage
    const t = localStorage.getItem('bytescape_token');
    if (t) {
      try {
        try { atob(t.split('.')[1]); } catch {} // validate JWT exists, ignore parse
        return { method: 'GET', path: '/api/health', body: null }; // dummy — frontend handles JWT parse
      } catch {}
    }
    return { method: 'GET', path: '/api/auth/none' };
  }

  if (cmd === 'login') return { method: 'POST', path: '/api/auth/login', body: args };
  if (cmd === 'logout') return { method: 'GET', path: '/api/auth/logout' };

  // Vault commands
  if (cmd === 'vault_get_stats') return { method: 'GET', path: '/api/vault/stats' };
  if (cmd === 'count_archive_posts') return { method: 'GET', path: '/api/vault/count' };
  if (cmd === 'setup_iroh_node') return { method: 'GET', path: '/api/peers/setup' };
  if (cmd === 'migrate_willow_paths') return { method: 'GET', path: '/api/sync/migrate' };

  // Feed commands — all return empty for now (feed building is future sprint)
  if (cmd.startsWith('get_timeline') || cmd.startsWith('get_author_feed') || cmd.startsWith('get_unified_feed')) {
    return { method: 'GET', path: '/api/feed' };
  }

  // Fallback — return empty/mock data so the app doesn't crash
  console.warn(`[api] Unmapped command: ${cmd}${args ? ` ${JSON.stringify(args).slice(0, 100)}` : ''}`);

  // Return a rejected promise so the caller's catch() handles it gracefully
  throw new Error(`Command not available via REST: ${cmd}`);
}

/**
 * Helper: load archive stats from vault or fallback.
 * Mimics the old invoke-based flow.
 */
export async function loadArchiveStatsApi(): Promise<number> {
  try {
    const r = await api<{ total_files: number }>('vault_get_stats');
    return r.total_files ?? 0;
  } catch {
    try {
      return await api<number>('count_archive_posts');
    } catch {
      return 0;
    }
  }
}

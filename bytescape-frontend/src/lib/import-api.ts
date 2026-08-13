/**
 * Archive import API layer (FR-1 Facebook import, FR-5 vault).
 *
 * Upload flow: POST /api/import/upload (multipart) → session id → subscribe
 * to GET /api/import/progress/{id} (SSE) → vault reads GET /api/vault.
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

export interface ImportProgressEvent {
  session_id: string;
  kind: "progress" | "item_error" | "complete" | "failed";
  imported: number;
  total: number;
  skipped: number;
  media: number;
  contacts: number;
  error_count: number;
  item_key?: string;
  message?: string;
}

export interface ImportSession {
  id: string;
  source: string;
  status: "in_progress" | "completed" | "failed";
  total_posts: number;
  imported_posts: number;
  skipped_posts: number;
  media_count: number;
  contacts_count: number;
  error_count: number;
  started_at: string;
  completed_at?: string | null;
}

export interface VaultPost {
  uri: string;
  source_platform: string;
  content_text?: string | null;
  media: string[];
  original_ts?: string | null;
  original_url?: string | null;
}

export interface VaultResponse {
  posts: VaultPost[];
  cursor?: string | null;
}

export interface UploadResponse {
  session_id: string;
  status: string;
}

// ── Endpoints ───────────────────────────────────────────────────────────

/** POST /api/import/upload — upload the archive ZIP (multipart). */
export async function uploadArchive(file: File, platform: string): Promise<UploadResponse> {
  const form = new FormData();
  form.append("platform", platform);
  form.append("file", file);

  const res = await fetch(`${API_BASE}/api/import/upload`, {
    method: "POST",
    headers: authHeaders(), // Content-Type set by the browser for FormData
    body: form,
  });
  if (!res.ok) throw await parseError(res);
  return res.json();
}

/** GET /api/import/sessions — recent import sessions for the caller. */
export async function fetchImportSessions(): Promise<ImportSession[]> {
  const res = await fetch(`${API_BASE}/api/import/sessions`, { headers: authHeaders() });
  if (!res.ok) throw await parseError(res);
  return res.json();
}

/** GET /api/vault — imported archive posts for the caller. */
export async function fetchVault(params: {
  platform?: string;
  content_type?: string;
  date_from?: string;
  date_to?: string;
  cursor?: string;
  limit?: number;
} = {}): Promise<VaultResponse> {
  const q = new URLSearchParams();
  if (params.platform) q.set("platform", params.platform);
  if (params.content_type) q.set("content_type", params.content_type);
  if (params.date_from) q.set("date_from", params.date_from);
  if (params.date_to) q.set("date_to", params.date_to);
  if (params.cursor) q.set("cursor", params.cursor);
  if (params.limit) q.set("limit", String(params.limit ?? 50));
  const qs = q.toString();
  const res = await fetch(`${API_BASE}/api/vault${qs ? `?${qs}` : ""}`, { headers: authHeaders() });
  if (!res.ok) throw await parseError(res);
  return res.json();
}

/** Resolve an imported media blob CID to a servable URL. */
export function blobUrl(cid: string): string {
  return `${API_BASE}/api/blobs/${encodeURIComponent(cid)}`;
}

// ── SSE ─────────────────────────────────────────────────────────────────

/**
 * Subscribe to an import session's progress stream via EventSource.
 * Returns a close function. Reconnect is handled by the browser; the caller
 * observes connection loss through `onConnectionError`.
 */
export function subscribeImportProgress(
  sessionId: string,
  handlers: {
    onProgress?: (e: ImportProgressEvent) => void;
    onItemError?: (e: ImportProgressEvent) => void;
    onComplete?: (e: ImportProgressEvent) => void;
    onFailed?: (e: ImportProgressEvent) => void;
    onConnectionError?: () => void;
  },
): () => void {
  const token = localStorage.getItem("bytescape_access_token") ?? "";
  const es = new EventSource(
    `${API_BASE}/api/import/progress/${encodeURIComponent(sessionId)}?token=${encodeURIComponent(token)}`,
  );

  const bind = (kind: ImportProgressEvent["kind"]) => (ev: Event) => {
    const me = ev as MessageEvent;
    let data: ImportProgressEvent;
    try {
      data = JSON.parse(me.data);
    } catch {
      return;
    }
    switch (kind) {
      case "progress":
        handlers.onProgress?.(data);
        break;
      case "item_error":
        handlers.onItemError?.(data);
        break;
      case "complete":
        handlers.onComplete?.(data);
        break;
      case "failed":
        handlers.onFailed?.(data);
        break;
    }
  };

  es.addEventListener("progress", bind("progress"));
  es.addEventListener("item_error", bind("item_error"));
  es.addEventListener("complete", bind("complete"));
  es.addEventListener("failed", bind("failed"));
  es.onerror = () => handlers.onConnectionError?.();

  return () => es.close();
}

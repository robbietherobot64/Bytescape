/**
 * Media gallery API layer (FR-12, BYTES-57).
 *
 * GET /api/media — merged media stream from live Bluesky post embeds and
 * imported archive media (served via /api/blobs/{cid}).
 */

const API_BASE = ""; // proxied by vite in dev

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

export interface MediaItem {
  /** Stable per-item id (post uri + media index) */
  id: string;
  post_uri: string;
  cid: string;
  /** bluesky | facebook | instagram | threads */
  source: string;
  /** image | video */
  media_type: string;
  /** Full media URL: Bluesky CDN fullsize / m3u8 playlist, or /api/blobs/{cid} */
  url: string;
  thumb_url?: string | null;
  alt?: string | null;
  text?: string | null;
  author_handle: string;
  created_at: string;
}

export interface MediaResponse {
  items: MediaItem[];
  cursor?: string | null;
}

/** Source filter options (FR-12: Facebook / Instagram / Bluesky). */
export const MEDIA_SOURCES = [
  { id: "all", label: "All Sources" },
  { id: "bluesky", label: "Bluesky" },
  { id: "facebook", label: "Facebook" },
  { id: "instagram", label: "Instagram" },
  { id: "threads", label: "Threads" },
] as const;

/** Type filter options (FR-12: video / image). */
export const MEDIA_TYPES = [
  { id: "all", label: "All Types" },
  { id: "image", label: "Images" },
  { id: "video", label: "Videos" },
] as const;

export type MediaSource = (typeof MEDIA_SOURCES)[number]["id"];
export type MediaType = (typeof MEDIA_TYPES)[number]["id"];

/** GET /api/media — merged media stream, filterable by source and type. */
export async function fetchMedia(params: {
  source?: MediaSource;
  media_type?: MediaType;
  cursor?: string;
  limit?: number;
} = {}): Promise<MediaResponse> {
  const q = new URLSearchParams();
  if (params.source && params.source !== "all") q.set("source", params.source);
  if (params.media_type && params.media_type !== "all") q.set("media_type", params.media_type);
  if (params.cursor) q.set("cursor", params.cursor);
  if (params.limit) q.set("limit", String(params.limit));
  const qs = q.toString();
  const res = await fetch(`${API_BASE}/api/media${qs ? `?${qs}` : ""}`);
  if (!res.ok) throw await parseError(res);
  return res.json();
}

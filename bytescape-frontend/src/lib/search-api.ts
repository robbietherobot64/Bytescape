/**
 * Cross-lexicon search API layer (FR-29, BYTES-57).
 *
 * GET /api/search — searches posts, profiles, events, archive, marketplace
 * and group chat in one request; results grouped by lexicon type.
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

export interface PostHit {
  uri: string;
  cid: string;
  author_did: string;
  author_handle: string;
  author_display_name?: string | null;
  text: string;
  created_at: string;
  has_media: boolean;
}

export interface ProfileHit {
  did: string;
  handle: string;
  display_name?: string | null;
  description?: string | null;
  avatar_url?: string | null;
}

export interface EventHit {
  uri: string;
  title: string;
  description?: string | null;
  start_time: string;
  location?: unknown;
  author_handle: string;
}

export interface ArchiveHit {
  uri: string;
  source_platform: string;
  text?: string | null;
  media: string[];
  original_ts?: string | null;
  author_handle: string;
}

export interface MarketplaceHit {
  uri: string;
  title: string;
  description?: string | null;
  price?: string | null;
  category?: string | null;
  image_urls: string[];
  author_handle: string;
}

export interface ChatHit {
  uri: string;
  room_uri: string;
  content: string;
  author_handle: string;
  created_at: string;
}

export interface SearchGroups {
  posts: PostHit[];
  profiles: ProfileHit[];
  events: EventHit[];
  archive: ArchiveHit[];
  marketplace: MarketplaceHit[];
  chat: ChatHit[];
}

export interface SearchResponse {
  query: string;
  took_ms: number;
  groups: SearchGroups;
}

/** The six lexicon families, in display order. */
export const SEARCH_GROUP_ORDER = [
  "posts",
  "profiles",
  "events",
  "archive",
  "marketplace",
  "chat",
] as const;

export type SearchGroupKey = (typeof SEARCH_GROUP_ORDER)[number];

export const SEARCH_GROUP_META: Record<SearchGroupKey, { label: string; icon: string }> = {
  posts: { label: "Posts", icon: "📰" },
  profiles: { label: "Profiles", icon: "👤" },
  events: { label: "Events", icon: "📅" },
  archive: { label: "Archive", icon: "📦" },
  marketplace: { label: "Marketplace", icon: "🛒" },
  chat: { label: "Group Chat", icon: "💬" },
};

/** GET /api/search — cross-lexicon search grouped by type. */
export async function searchAll(q: string): Promise<SearchResponse> {
  const res = await fetch(`${API_BASE}/api/search?q=${encodeURIComponent(q)}`);
  if (!res.ok) throw await parseError(res);
  return res.json();
}

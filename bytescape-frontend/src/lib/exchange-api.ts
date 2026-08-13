/**
 * Marketplace API layer (FR-21, BYTES-64) — com.bytescape.exchange.listing
 * records served by the local AppView.
 *
 * Browse (search/category/sort/status/author), detail (view counting),
 * create, owner-only edit / status / delete, and the category seed set.
 * Screen spec: wiki/design/screens/exchange.md.
 */

const API_BASE = ""; // proxied by vite in dev

function authHeaders(): Record<string, string> {
  const token = localStorage.getItem("bytescape_access_token");
  return token ? { Authorization: `Bearer ${token}` } : {};
}

/** Listing status — lexicon values. */
export type ListingStatus = "active" | "sold" | "expired";

export type ListingSortMode = "newest" | "price-asc" | "price-desc" | "most-viewed";

export interface ListingEntry {
  uri: string;
  cid: string;
  author_did: string;
  author_handle: string;
  author_display_name?: string | null;
  author_avatar_url?: string | null;
  title: string;
  description?: string | null;
  /** Free-form price text — "Free", "Trade", "OBO", "$50" all valid. */
  price?: string | null;
  category?: string | null;
  image_urls: string[];
  status: ListingStatus;
  view_count: number;
  created_at: string;
  is_owner: boolean;
}

export interface ListingListResponse {
  listings: ListingEntry[];
  cursor?: string | null;
  sort: string;
}

/** GET /api/exchange/listings — browse with discovery filters. */
export async function listListings(params: {
  search?: string;
  category?: string;
  sort?: ListingSortMode;
  cursor?: string;
  limit?: number;
  /** "active" (default) | "all" | "sold" | "expired" */
  status?: string;
  /** Restrict to one author's listings (My Listings). */
  author?: string;
}): Promise<ListingListResponse> {
  const sp = new URLSearchParams();
  if (params.search?.trim()) sp.set("search", params.search.trim());
  if (params.category) sp.set("category", params.category);
  if (params.sort && params.sort !== "newest") sp.set("sort", params.sort);
  if (params.cursor) sp.set("cursor", params.cursor);
  if (params.limit) sp.set("limit", String(params.limit));
  if (params.status && params.status !== "active") sp.set("status", params.status);
  if (params.author) sp.set("author", params.author);
  const resp = await fetch(`${API_BASE}/api/exchange/listings?${sp}`, { headers: authHeaders() });
  if (!resp.ok) throw new Error(`Listings fetch failed (${resp.status})`);
  return resp.json();
}

/** GET /api/exchange/listings/{uri} — single listing detail (increments views). */
export async function getListing(uri: string): Promise<ListingEntry> {
  const resp = await fetch(`${API_BASE}/api/exchange/listings/${encodeURIComponent(uri)}`, {
    headers: authHeaders(),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => null);
    throw new Error(body?.message ?? `Listing fetch failed (${resp.status})`);
  }
  return resp.json();
}

export interface CreateListingInput {
  title: string;
  description?: string;
  price?: string;
  category?: string;
  /** `/api/blobs/{cid}` URLs from uploadListingImage, or http(s) URLs. Max 4. */
  image_urls?: string[];
}

/** POST /api/exchange/listings — create a listing record on the author's PDS. */
export async function createListing(input: CreateListingInput): Promise<ListingEntry> {
  const resp = await fetch(`${API_BASE}/api/exchange/listings`, {
    method: "POST",
    headers: { "Content-Type": "application/json", ...authHeaders() },
    body: JSON.stringify(input),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => null);
    throw new Error(body?.message ?? `Listing creation failed (${resp.status})`);
  }
  return resp.json();
}

/** PATCH /api/exchange/listings/{uri} — edit a listing (owner only). */
export async function updateListing(uri: string, input: CreateListingInput): Promise<ListingEntry> {
  const resp = await fetch(`${API_BASE}/api/exchange/listings/${encodeURIComponent(uri)}`, {
    method: "PATCH",
    headers: { "Content-Type": "application/json", ...authHeaders() },
    body: JSON.stringify(input),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => null);
    throw new Error(body?.message ?? `Listing update failed (${resp.status})`);
  }
  return resp.json();
}

/** POST /api/exchange/listings/{uri}/status — set active|sold|expired (owner). */
export async function setListingStatus(uri: string, status: ListingStatus): Promise<ListingEntry> {
  const resp = await fetch(`${API_BASE}/api/exchange/listings/${encodeURIComponent(uri)}/status`, {
    method: "POST",
    headers: { "Content-Type": "application/json", ...authHeaders() },
    body: JSON.stringify({ status }),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => null);
    throw new Error(body?.message ?? `Status change failed (${resp.status})`);
  }
  return resp.json();
}

/** DELETE /api/exchange/listings/{uri} — delete a listing (owner only). */
export async function deleteListing(uri: string): Promise<void> {
  const resp = await fetch(`${API_BASE}/api/exchange/listings/${encodeURIComponent(uri)}`, {
    method: "DELETE",
    headers: authHeaders(),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => null);
    throw new Error(body?.message ?? `Listing delete failed (${resp.status})`);
  }
}

/** GET /api/exchange/categories — marketplace category seed set. */
export async function fetchCategories(): Promise<string[]> {
  const resp = await fetch(`${API_BASE}/api/exchange/categories`, { headers: authHeaders() });
  if (!resp.ok) throw new Error(`Categories fetch failed (${resp.status})`);
  const data = await resp.json();
  return data.categories ?? [];
}

/** Upload a listing image via POST /api/media/upload → `/api/blobs/{cid}`. */
export async function uploadListingImage(file: File): Promise<{ cid: string; url: string }> {
  const form = new FormData();
  form.append("file", file, file.name);
  const resp = await fetch(`${API_BASE}/api/media/upload`, {
    method: "POST",
    headers: authHeaders(),
    body: form,
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => null);
    throw new Error(body?.message ?? `Image upload failed (${resp.status})`);
  }
  const data = await resp.json();
  return { cid: data.cid, url: data.url };
}

/** Persisted view preference (screen spec §1.4). */
export function getExchangeView(): "grid" | "list" {
  return localStorage.getItem("bytescape_exchange_view") === "list" ? "list" : "grid";
}

export function setExchangeView(view: "grid" | "list"): void {
  localStorage.setItem("bytescape_exchange_view", view);
}

/** Persisted sort preference. */
export function getExchangeSort(): ListingSortMode {
  const stored = localStorage.getItem("bytescape_exchange_sort");
  return stored === "price-asc" || stored === "price-desc" || stored === "most-viewed"
    ? stored
    : "newest";
}

export function setExchangeSort(sort: ListingSortMode): void {
  localStorage.setItem("bytescape_exchange_sort", sort);
}

/** Persisted filter prefs (screen spec §1.4). */
export function getExchangeFilters(): { search: string; category: string | null } {
  try {
    const raw = localStorage.getItem("bytescape_exchange_filters");
    const parsed = raw ? JSON.parse(raw) : null;
    return {
      search: typeof parsed?.search === "string" ? parsed.search : "",
      category: typeof parsed?.category === "string" ? parsed.category : null,
    };
  } catch {
    return { search: "", category: null };
  }
}

export function setExchangeFilters(filters: { search: string; category: string | null }): void {
  localStorage.setItem("bytescape_exchange_filters", JSON.stringify(filters));
}

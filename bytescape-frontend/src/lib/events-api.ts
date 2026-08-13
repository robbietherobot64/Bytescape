/**
 * Events API layer (FR-17, BYTES-62) — community.lexicon.calendar.event +
 * community.lexicon.calendar.rsvp records, served by the local AppView.
 *
 * Browse (sort/search/location), create, RSVP going|interested|not_going,
 * and clear RSVP. Comments and reactions on events reuse the shared feed
 * engagement endpoints (feed-api) — event URIs are accepted as subjects.
 */

const API_BASE = ""; // proxied by vite in dev

function authHeaders(): Record<string, string> {
  const token = localStorage.getItem("bytescape_access_token");
  return token ? { Authorization: `Bearer ${token}` } : {};
}

/** RSVP statuses — lexicon values (UI maps "maybe" → interested). */
export type RsvpStatus = "going" | "interested" | "not_going";

export interface EventLocation {
  name?: string;
  address?: string;
  lat?: number;
  lng?: number;
}

export interface EventEntry {
  uri: string;
  cid: string;
  author_did: string;
  author_handle: string;
  author_display_name?: string | null;
  author_avatar_url?: string | null;
  title: string;
  description?: string | null;
  start_time: string;
  end_time?: string | null;
  location?: EventLocation | null;
  image_url?: string | null;
  created_at: string;
  going_count: number;
  interested_count: number;
  not_going_count: number;
  viewer_rsvp?: RsvpStatus | null;
}

export interface EventListResponse {
  events: EventEntry[];
  cursor?: string | null;
  sort: string;
}

export type EventSortMode = "upcoming" | "past" | "all";

/** GET /api/events — browse with discovery filters. */
export async function listEvents(params: {
  sort?: EventSortMode;
  search?: string;
  location?: string;
  cursor?: string;
  limit?: number;
}): Promise<EventListResponse> {
  const sp = new URLSearchParams();
  if (params.sort) sp.set("sort", params.sort);
  if (params.search?.trim()) sp.set("search", params.search.trim());
  if (params.location?.trim()) sp.set("location", params.location.trim());
  if (params.cursor) sp.set("cursor", params.cursor);
  if (params.limit) sp.set("limit", String(params.limit));
  const resp = await fetch(`${API_BASE}/api/events?${sp}`, { headers: authHeaders() });
  if (!resp.ok) throw new Error(`Events fetch failed (${resp.status})`);
  return resp.json();
}

/** GET /api/events/{uri} — single event detail (+ viewer RSVP). */
export async function getEvent(uri: string): Promise<EventEntry> {
  const resp = await fetch(`${API_BASE}/api/events/${encodeURIComponent(uri)}`, {
    headers: authHeaders(),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => null);
    throw new Error(body?.message ?? `Event fetch failed (${resp.status})`);
  }
  return resp.json();
}

export interface CreateEventInput {
  title: string;
  description?: string;
  /** RFC3339 start timestamp */
  start_time: string;
  end_time?: string;
  location?: EventLocation;
  /** `/api/blobs/{cid}` URL from uploadEventImage, or any http(s) URL */
  image_url?: string;
}

/** POST /api/events — create an event record on the author's PDS. */
export async function createEvent(input: CreateEventInput): Promise<EventEntry> {
  const resp = await fetch(`${API_BASE}/api/events`, {
    method: "POST",
    headers: { "Content-Type": "application/json", ...authHeaders() },
    body: JSON.stringify(input),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => null);
    throw new Error(body?.message ?? `Event creation failed (${resp.status})`);
  }
  return resp.json();
}

export interface RsvpResponse {
  uri?: string | null;
  event_uri: string;
  status?: RsvpStatus | null;
  viewer_rsvp?: RsvpStatus | null;
  going_count: number;
  interested_count: number;
  not_going_count: number;
}

/** POST /api/events/{uri}/rsvp — set the viewer's RSVP status. */
export async function setRsvp(uri: string, status: RsvpStatus): Promise<RsvpResponse> {
  const resp = await fetch(`${API_BASE}/api/events/${encodeURIComponent(uri)}/rsvp`, {
    method: "POST",
    headers: { "Content-Type": "application/json", ...authHeaders() },
    body: JSON.stringify({ status }),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => null);
    throw new Error(body?.message ?? `RSVP failed (${resp.status})`);
  }
  return resp.json();
}

/** DELETE /api/events/{uri}/rsvp — clear the viewer's RSVP. */
export async function clearRsvp(uri: string): Promise<RsvpResponse> {
  const resp = await fetch(`${API_BASE}/api/events/${encodeURIComponent(uri)}/rsvp`, {
    method: "DELETE",
    headers: { "Content-Type": "application/json", ...authHeaders() },
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => null);
    throw new Error(body?.message ?? `RSVP clear failed (${resp.status})`);
  }
  return resp.json();
}

/** Upload an event image via POST /api/media/upload → `/api/blobs/{cid}`. */
export async function uploadEventImage(file: File): Promise<{ cid: string; url: string }> {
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

/** Persisted grid/list view preference (screen spec §7.1). */
export function getEventView(): "grid" | "list" {
  return localStorage.getItem("bytescape_events_view") === "list" ? "list" : "grid";
}

export function setEventView(view: "grid" | "list"): void {
  localStorage.setItem("bytescape_events_view", view);
}

/** Persisted sort preference. */
export function getEventSort(): EventSortMode {
  const stored = localStorage.getItem("bytescape_events_sort");
  return stored === "past" || stored === "all" ? stored : "upcoming";
}

export function setEventSort(sort: EventSortMode): void {
  localStorage.setItem("bytescape_events_sort", sort);
}

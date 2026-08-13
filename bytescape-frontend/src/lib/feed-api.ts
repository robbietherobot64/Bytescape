/**
 * Feed API layer — calls real backend endpoints mounted in api/mod.rs.
 * All feed data comes from the local AppView (appview_posts, appview_follows, etc.)
 */
import type {
  FeedPost,
  SortMode,
  ProfileSummary,
  SearchResult,
  SourceItem,
  CrossPostResult,
  ReactionSummary,
  PostComment,
} from "./types";

const API_BASE = ""; // proxied by vite in dev

function authHeaders(): Record<string, string> {
  const token = localStorage.getItem("bytescape_access_token");
  return token ? { Authorization: `Bearer ${token}` } : {};
}

/** Migrate old sort-mode values to the v2 default (New). */
export function getSortMode(): SortMode {
  const stored = localStorage.getItem("bytescape_feed_sort");
  if (stored === "popular") return "popular";
  return "new";
}

export function setSortMode(mode: SortMode): void {
  localStorage.setItem("bytescape_feed_sort", mode);
}

export interface FeedResponse {
  posts: FeedPost[];
  cursor?: string;
}

/** Fetch feed posts from GET /api/feed. */
export async function fetchFeed(params: {
  sort?: SortMode;
  cursor?: string;
  limit?: number;
  mutuals_only?: boolean;
  source_categories?: string[];
  /** Item-level additive filters: `{category}:{target}` ids, e.g. `hashtags:cats` */
  sources?: string[];
}): Promise<FeedResponse> {
  const sp = new URLSearchParams();
  if (params.sort) sp.set("sort", params.sort);
  if (params.cursor) sp.set("cursor", params.cursor);
  if (params.limit) sp.set("limit", String(params.limit));
  if (params.mutuals_only) sp.set("mutuals_only", "true");
  if (params.source_categories?.length)
    sp.set("source_categories", params.source_categories.join(","));
  if (params.sources?.length)
    sp.set("sources", params.sources.join(","));

  const resp = await fetch(`${API_BASE}/api/feed?${sp}`, { headers: authHeaders() });
  if (!resp.ok) throw new Error(`Feed fetch failed (${resp.status})`);
  return resp.json();
}

/** Like a post via POST /api/feed/like (writes an app.bsky.feed.like record). */
export async function toggleLike(
  postUri: string,
  postCid: string,
  currentlyLiked: boolean,
): Promise<LikeResponse> {
  const endpoint = currentlyLiked ? "/api/feed/like/delete" : "/api/feed/like";
  const resp = await fetch(`${API_BASE}${endpoint}`, {
    method: currentlyLiked ? "DELETE" : "POST",
    headers: { "Content-Type": "application/json", ...authHeaders() },
    body: JSON.stringify({ uri: postUri, cid: postCid }),
  });
  if (!resp.ok) throw new Error(`Like toggle failed (${resp.status})`);
  return resp.json();
}

export interface LikeResponse {
  uri: string | null;
  /** Reaction summary after the toggle (❤️ mirrors like_count). */
  reactions: ReactionSummary;
}

/** Toggle a repost/boost via POST /api/feed/repost (app.bsky.feed.repost). */
export async function toggleRepost(
  postUri: string,
  postCid: string,
): Promise<RepostResponse> {
  const resp = await fetch(`${API_BASE}/api/feed/repost`, {
    method: "POST",
    headers: { "Content-Type": "application/json", ...authHeaders() },
    body: JSON.stringify({ uri: postUri, cid: postCid }),
  });
  if (!resp.ok) throw new Error(`Repost toggle failed (${resp.status})`);
  return resp.json();
}

export interface RepostResponse {
  reposted: boolean;
  uri: string | null;
  repost_count: number;
}

/** Toggle an emoji reaction via POST /api/feed/react (FR-15). */
export async function toggleReaction(
  postUri: string,
  postCid: string,
  emoji: string,
): Promise<ReactResponse> {
  const resp = await fetch(`${API_BASE}/api/feed/react`, {
    method: "POST",
    headers: { "Content-Type": "application/json", ...authHeaders() },
    body: JSON.stringify({ uri: postUri, cid: postCid, emoji }),
  });
  if (!resp.ok) throw new Error(`Reaction toggle failed (${resp.status})`);
  return resp.json();
}

export interface ReactResponse {
  viewer_emoji: string | null;
  reactions: ReactionSummary;
}

/** Fetch all comments on a post via GET /api/feed/comments (FR-15). */
export async function fetchComments(postUri: string): Promise<PostComment[]> {
  const sp = new URLSearchParams({ uri: postUri });
  const resp = await fetch(`${API_BASE}/api/feed/comments?${sp}`, { headers: authHeaders() });
  if (!resp.ok) throw new Error(`Comments fetch failed (${resp.status})`);
  return resp.json();
}

/** Create a comment via POST /api/feed/comments (FR-15 threading). */
export async function createComment(
  postUri: string,
  text: string,
  parentId?: string | null,
): Promise<PostComment> {
  const resp = await fetch(`${API_BASE}/api/feed/comments`, {
    method: "POST",
    headers: { "Content-Type": "application/json", ...authHeaders() },
    body: JSON.stringify({ uri: postUri, text, parent_id: parentId ?? null }),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => null);
    throw new Error(body?.message ?? `Comment failed (${resp.status})`);
  }
  return resp.json();
}

/** Delete a comment via DELETE /api/feed/comment/{id}. */
export async function deleteComment(commentId: string): Promise<void> {
  const resp = await fetch(`${API_BASE}/api/feed/comment/${encodeURIComponent(commentId)}`, {
    method: "DELETE",
    headers: { "Content-Type": "application/json", ...authHeaders() },
  });
  if (!resp.ok) throw new Error(`Comment delete failed (${resp.status})`);
}

/** Delete a post via DELETE /api/feed/post. */
export async function deletePost(postUri: string): Promise<void> {
  const resp = await fetch(`${API_BASE}/api/feed/post`, {
    method: "DELETE",
    headers: { "Content-Type": "application/json", ...authHeaders() },
    body: JSON.stringify({ uri: postUri }),
  });
  if (!resp.ok) throw new Error(`Delete failed (${resp.status})`);
}

/** Create a post via POST /api/feed/post (FR-13 rich composer + FR-14 cross-post). */
export async function createPost(params: {
  text: string;
  /** @mentions with UTF-8 byte offsets into `text` (facet contract) */
  mentions?: Array<{ handle: string; did: string; start: number; end: number }>;
  /** Location check-in */
  check_in?: { name: string; url?: string; lat?: number; lon?: number };
  /** Mood/status prefix */
  mood?: string;
  /** Link attachment URL (server scrapes OG metadata) */
  link?: string;
  /** Media attachments (uploaded via uploadMedia) */
  images?: Array<{ cid: string; alt?: string; mime_type?: string; width?: number; height?: number }>;
  /** Quote post (FR-15): embed the referenced post via app.bsky.embed.record */
  quote?: { uri: string; cid: string };
  /** Cross-post to Bluesky (FR-14) */
  crosspost?: boolean;
}): Promise<CreatePostResponse> {
  const resp = await fetch(`${API_BASE}/api/feed/post`, {
    method: "POST",
    headers: { "Content-Type": "application/json", ...authHeaders() },
    body: JSON.stringify(params),
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => null);
    throw new Error(
      body?.message ?? `Post creation failed (${resp.status})`,
    );
  }
  return resp.json();
}

export interface CreatePostResponse {
  post: FeedPost;
  crosspost_results: CrossPostResult[];
}

/** Upload a media attachment via POST /api/media/upload (FR-13). */
export async function uploadMedia(
  file: File,
  alt?: string,
): Promise<{ cid: string; url: string; mime_type: string; size: number; alt?: string | null }> {
  const form = new FormData();
  form.append("file", file, file.name);
  if (alt) form.append("alt", alt);
  const resp = await fetch(`${API_BASE}/api/media/upload`, {
    method: "POST",
    headers: authHeaders(),
    body: form,
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => null);
    throw new Error(body?.message ?? `Media upload failed (${resp.status})`);
  }
  return resp.json();
}

/** Search profiles via GET /api/feed/search. */
export async function searchSources(
  query: string,
  mode: string = "all",
): Promise<SearchResult[]> {
  const sp = new URLSearchParams({ q: query, mode });
  const resp = await fetch(`${API_BASE}/api/feed/search?${sp}`, { headers: authHeaders() });
  if (!resp.ok) throw new Error(`Search failed (${resp.status})`);
  return resp.json();
}

/** The viewer's per-source control data, grouped by category (FR-10). */
export interface SourcesResponse {
  following: SourceItem[];
  feeds: SourceItem[];
  hashtags: SourceItem[];
  subscriptions: SourceItem[];
}

/** Fetch the viewer's feed sources via GET /api/feed/sources. */
export async function fetchSources(): Promise<SourcesResponse> {
  const resp = await fetch(`${API_BASE}/api/feed/sources`, { headers: authHeaders() });
  if (!resp.ok) throw new Error(`Sources fetch failed (${resp.status})`);
  return resp.json();
}

/** Add a source via POST /api/feed/sources. */
export async function addSource(params: {
  type: "follow" | "feed" | "hashtag" | "subscription";
  target: string;
  /** Display label for feeds/subscriptions; falls back to target server-side */
  label?: string;
}): Promise<void> {
  const resp = await fetch(`${API_BASE}/api/feed/sources`, {
    method: "POST",
    headers: { "Content-Type": "application/json", ...authHeaders() },
    body: JSON.stringify(params),
  });
  if (!resp.ok) throw new Error(`Add source failed (${resp.status})`);
}

/** Remove a source via DELETE /api/feed/sources. */
export async function removeSource(params: {
  type: "follow" | "feed" | "hashtag" | "subscription";
  target: string;
}): Promise<void> {
  const resp = await fetch(`${API_BASE}/api/feed/sources`, {
    method: "DELETE",
    headers: { "Content-Type": "application/json", ...authHeaders() },
    body: JSON.stringify(params),
  });
  if (!resp.ok) throw new Error(`Remove source failed (${resp.status})`);
}

/** Get friend/mutual list via GET /api/feed/friends. */
export async function fetchFriends(): Promise<ProfileSummary[]> {
  const resp = await fetch(`${API_BASE}/api/feed/friends`, { headers: authHeaders() });
  if (!resp.ok) throw new Error(`Friends fetch failed (${resp.status})`);
  return resp.json();
}

/** Count grapheme clusters (AT Proto 300 limit). */
export function countGraphemes(text: string): number {
  if (typeof Intl !== "undefined" && "Segmenter" in Intl) {
    // @ts-expect-error Intl.Segmenter is available in modern browsers but missing from TS lib
    const segmenter = new Intl.Segmenter("en", { granularity: "grapheme" });
    return [...segmenter.segment(text)].length;
  }
  return [...text].length;
}

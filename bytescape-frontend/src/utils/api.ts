const API = window.location.hostname === 'localhost' ? 'http://localhost:8080' : '';

let refreshPromise: Promise<string | null> | null = null;

export async function refreshAccessToken(): Promise<string | null> {
  if (refreshPromise) return refreshPromise;
  refreshPromise = (async () => {
    try {
      const refresh = localStorage.getItem('bytescape_refresh_token');
      if (!refresh) return null;
      const res = await fetch(`${API}/api/auth/refresh`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ refresh_token: refresh }),
      });
      if (!res.ok) {
        clearToken();
        window.location.href = '/app';
        return null;
      }
      const data = await res.json();
      setTokens(data.access_token, data.refresh_token);
      return data.access_token;
    } catch {
      return null;
    } finally {
      refreshPromise = null;
    }
  })();
  return refreshPromise;
}

export async function api<T>(path: string, opts?: RequestInit): Promise<T> {
  const h: Record<string, string> = { 'Content-Type': 'application/json' };
  const t = localStorage.getItem('bytescape_token');
  if (t) h['Authorization'] = `Bearer ${t}`;
  let res = await fetch(`${API}${path}`, { ...opts, headers: { ...h, ...(opts?.headers as Record<string, string> || {}) } });

  // Auto-refresh on 401
  if (res.status === 401) {
    const newToken = await refreshAccessToken();
    if (newToken) {
      h['Authorization'] = `Bearer ${newToken}`;
      res = await fetch(`${API}${path}`, { ...opts, headers: { ...h, ...(opts?.headers as Record<string, string> || {}) } });
    }
  }

  if (!res.ok) {
    let msg = await res.text();
    try { const j = JSON.parse(msg); msg = j.message || j.error || msg; } catch {}
    throw new Error(msg);
  }
  if (res.headers.get('content-type')?.includes('application/json')) {
    return res.json();
  }
  return res.text() as any;
}

export async function apiRaw(path: string, opts?: RequestInit): Promise<Response> {
  const h: Record<string, string> = {};
  const t = localStorage.getItem('bytescape_token');
  if (t) h['Authorization'] = `Bearer ${t}`;
  let res = await fetch(`${API}${path}`, { ...opts, headers: { ...h, ...(opts?.headers as Record<string, string> || {}) } });

  if (res.status === 401) {
    const newToken = await refreshAccessToken();
    if (newToken) {
      h['Authorization'] = `Bearer ${newToken}`;
      res = await fetch(`${API}${path}`, { ...opts, headers: { ...h, ...(opts?.headers as Record<string, string> || {}) } });
    }
  }

  return res;
}

export function setTokens(access: string, refresh: string) {
  localStorage.setItem('bytescape_token', access);
  localStorage.setItem('bytescape_refresh_token', refresh);
}
export function getToken(): string | null { return localStorage.getItem('bytescape_token'); }
export function clearToken() {
  localStorage.removeItem('bytescape_token');
  localStorage.removeItem('bytescape_refresh_token');
}

export function userFromToken(): { username: string; sub: string } | null {
  try {
    const t = getToken(); if (!t) return null;
    return JSON.parse(atob(t.split('.')[1]));
  } catch { return null; }
}

export function currentUserHandle(): string | null {
  const u = userFromToken();
  return u?.username || null;
}

// ── Types ──
export interface NewPostData {
  content: string;
  visibility: 'public' | 'followers' | 'friends';
  platforms: string[];
  media_urls: string[];
}
export interface AuthorInfo {
  handle: string;
  display_name?: string;
  avatar?: string;
}

export interface MediaAttachment {
  url: string;
  thumbnail_url?: string;
  mime_type?: string;
  width?: number;
  height?: number;
  alt_text?: string;
}

export interface EmbedInfo {
  kind: string;
  url: string;
  title?: string;
  description?: string;
  thumbnail?: string;
}

export interface FeedPost {
  id: string;
  /// AT Protocol record URI (fix 3.5/3.6) — the comment API keys on this,
  /// not the display id.
  uri?: string;
  source: string;
  author: AuthorInfo;
  content: string;
  content_type: string;
  media: MediaAttachment[];
  embeds: EmbedInfo[];
  likes_count: number;
  shares_count: number;
  replies_count: number;
  created_at: string;
  url?: string;
  thread_id?: string;
  author_url?: string;
  reaction_counts?: Record<string, number>;
  user_reaction?: string;
  cid?: string;
  reposted_by?: string;
  boosted_by?: string;
  quoted_post_uri?: string;
  group_name?: string;
  display_name?: string;
  action_text?: string;
  is_reshare?: boolean;
  original_post?: FeedPost;
  is_own?: boolean;
  is_following?: boolean;
  follow_pending?: boolean;
  cross_posts?: Array<{ platform: string; external_url: string; ok: boolean }>;
  author_external_id?: string;
}

export interface FeedResponse {
  items: FeedPost[];
  cursor?: string;
  has_more: boolean;
}

/// (fix 3.5/3.6) Shape returned by GET/POST /api/feed/comments — the DPoP
/// reply path. Field names follow the backend contract (`text`, `uri`).
export interface PostComment {
  id: string;
  post_uri: string;
  parent_id: string | null;
  author_handle: string | null;
  author_display_name?: string | null;
  author_avatar_url?: string | null;
  text: string;
  created_at: string;
}

export interface Subscription {
  id: string;
  source: string;
  source_id: string;
  label: string;
  icon: string;
  category: string;
  enabled: boolean;
}

export interface RssSubscription {
  id: string;
  source: string;
  source_id: string;
  label: string;
  icon: string;
  category: 'rss';
  enabled: boolean;
  url: string;
  lastFetchedAt?: string;
  fetchError?: string;
}

export interface ImportSession {
  id: string;
  source: string;
  status: string;
  totalPosts: number;
  importedPosts: number;
  totalMedia: number;
  importedMedia: number;
  errorMessage?: string;
  startedAt?: string;
  completedAt?: string;
}

export interface LinkedAccount {
  id: string;
  provider: string;
  external_username: string;
  created_at: string;
  following: number;
  followers: number;
  posts: number;
}

export interface SocialGraphMatch {
  user_id: string;
  display_name: string;
  handle: string;
  avatar: string | null;
  match_type: string;
  confidence: string;
  source: string;
}

export interface SocialGraphRssCandidate {
  contact_name: string;
  contact_handle: string | null;
  source: string;
  feed_url: string;
}

export interface SocialGraphUnmatched {
  contact_name: string;
  contact_handle: string | null;
  source: string;
}

export interface SocialGraphStats {
  total_contacts: number;
  matched_count: number;
  handle_matched: number;
  name_matched: number;
}

export interface SocialGraphResponse {
  stats: SocialGraphStats;
  matches: SocialGraphMatch[];
  rss_candidates: SocialGraphRssCandidate[];
  unmatched_with_handles: SocialGraphUnmatched[];
}

export interface MutualFriend {
  handle: string;
  display_name: string;
  avatar?: string;
}

export interface AccountStats {
  following: number;
  followers: number;
  posts: number;
}

export interface Widget {
  id: string;
  widget_type: string;
  x: number;
  y: number;
  w: number;
  h: number;
  data: Record<string, unknown>;
  theme_id: string;
}

export interface WidgetTheme {
  id: string;
  name: string;
  background?: string;
  border_color?: string;
  border_radius?: string;
  text_color?: string;
  font_family?: string;
  padding?: string;
  shadow?: string;
}

export interface WidgetData {
  [key: string]: unknown;
}

export interface ProfileData {
  id: string;
  username: string;
  display_name: string;
  bio: string;
  avatar_url: string | null;
  header_url: string | null;
  theme: string;
  custom_css: string;
  created_at: string;
  posts_count: number;
  followers_count: number;
  following_count: number;
  is_own_profile: boolean;
  is_following: boolean;
  visitor_count: number;
  location: string | null;
  website: string | null;
  pronouns: string | null;
  relationship_status: string | null;
  birthday: string | null;
  occupation: string | null;
  interests: string[];
  custom_profile_fields?: Array<{ field_key: string; label?: string; content?: string; visible: boolean }>;
  widget_layout: Widget[];
  widget_themes: WidgetTheme[];
}

export interface UpdateProfileRequest {
  display_name?: string;
  bio?: string;
  theme?: string;
  custom_css?: string;
  avatar_url?: string;
  header_url?: string;
  location?: string | null;
  website?: string | null;
  pronouns?: string | null;
  relationship_status?: string | null;
  birthday?: string | null;
  occupation?: string | null;
  interests?: string[];
  custom_profile_fields?: { field_key: string; label?: string; content?: string; visible: boolean }[];
  widget_layout?: Widget[];
  widget_themes?: WidgetTheme[];
}

export interface WallPost {
  id: string;
  author: AuthorInfo;
  content: string;
  created_at: string;
}

export interface FollowingView {
  username: string;
  handle: string;
  display_name?: string;
  avatar?: string;
  is_local: boolean;
}

export interface FriendView {
  username: string;
  handle: string;
  display_name?: string;
  avatar?: string;
}

export interface LocationView {
  name?: string;
  address?: string;
  latitude?: number;
  longitude?: number;
}

export interface EventData {
  id: string;
  name: string;
  content?: string;
  content_html?: string;
  start_time: string;
  end_time?: string;
  location?: LocationView;
  attributed_to: string;
  source_url?: string;
  picture_url?: string;
  source: string;
  is_upcoming: boolean;
  rsvp_status?: string;
  likes_count: number;
  shares_count: number;
  replies_count: number;
  reaction_counts?: Record<string, number>;
  user_reaction?: string;
}

export interface EventsFeedResponse {
  items: EventData[];
  has_more: boolean;
}

// ── Feed API ──
export const feedApi = {
  aggregated: () => api<FeedResponse>('/api/feed'),
  bluesky: () => api<FeedResponse>('/api/feed/bluesky'),
  mastodon: () => api<FeedResponse>('/api/feed/mastodon'),
  hashtag: (tag: string) => api<FeedResponse>(`/api/feed/hashtag?tag=${encodeURIComponent(tag)}`),
  search: (q: string) => api<FeedResponse>(`/api/feed/search?q=${encodeURIComponent(q)}`),
  discover: () => api<FeedResponse>('/api/discover'),
  interests: (ids: string[]) => api<FeedResponse>(`/api/feed/interests?ids=${ids.map(encodeURIComponent).join(',')}`),
  combined: (interestIds: string[], cursor?: string, phase?: 'seed' | 'full', since?: string, sort?: string, author?: string, sourceCategories?: string) => {
    const params = new URLSearchParams();
    if (interestIds.length > 0) params.set('ids', interestIds.map(encodeURIComponent).join(','));
    if (cursor) params.set('cursor', cursor);
    if (phase) params.set('phase', phase);
    if (since) params.set('since', since);
    if (sort) params.set('sort', sort);
    if (author) params.set('author', author);
    if (sourceCategories) params.set('source_categories', sourceCategories);
    // Cache-busting: unique timestamp prevents browser from serving stale response
    params.set('_t', Date.now().toString());
    return api<FeedResponse>(`/api/feed/combined?${params.toString()}`, { cache: 'no-store' });
  },
  sources: (sources: string, cursor?: string) =>
    api<FeedResponse>(
      `/api/feed/sources?sources=${encodeURIComponent(sources)}${cursor ? `&cursor=${encodeURIComponent(cursor)}` : ''}`
    ),
  searchPeople: (q: string) => {
    // Search Bluesky actors + Mastodon accounts
    return Promise.all([
      fetch(`https://public.api.bsky.app/xrpc/app.bsky.actor.searchActors?q=${encodeURIComponent(q)}&limit=10`)
        .then(r => r.json()).catch(() => ({ actors: [] })),
      fetch(`https://mastodon.social/api/v2/search?q=${encodeURIComponent(q)}&type=accounts&limit=5`)
        .then(r => r.json()).catch(() => ({ accounts: [] })),
    ]).then(([bsky, mast]) => {
      const bskyResults = (bsky.actors || []).map((a: any) => ({
        label: a.handle,
        source_id: a.did,
        description: a.description,
        avatar: a.avatar,
      }));
      const mastResults = (mast.accounts || []).map((a: any) => ({
        label: `@${a.acct}`,
        source_id: a.acct,
        description: a.display_name,
        avatar: a.avatar,
      }));
      return [...bskyResults, ...mastResults];
    });
  },
  searchHashtags: (q: string) => {
    // Search both Mastodon hashtags and Bluesky AppView posts with #q
    return Promise.all([
      fetch(`https://mastodon.social/api/v2/search?q=${encodeURIComponent(q)}&type=hashtags&limit=10`)
        .then(r => r.json()).catch(() => ({ hashtags: [] })),
      // Also search our local AppView for posts with this hashtag to verify content exists
      fetch(`${API}/api/feed/sources?sources=hashtag:${encodeURIComponent(q)}&limit=1`)
        .then(r => r.json()).catch(() => ({ items: [] })),
    ]).then(([mast, appview]) => {
      const mastResults = (mast.hashtags || []).map((t: any) => ({
        label: `#${t.name}`,
        source_id: t.name,
        description: `${t.history?.[0]?.uses || 0} recent uses (Mastodon)`,
        platform: 'mastodon',
      }));
      // If AppView has posts with this hashtag, add it as a Bluesky source
      const appviewCount = (appview.items || []).length;
      if (appviewCount > 0) {
        // Check if already in mastResults
        if (!mastResults.some((r: any) => r.source_id === q)) {
          mastResults.unshift({
            label: `#${q}`,
            source_id: q,
            description: `${appviewCount}+ posts (Bluesky)`,
            platform: 'bluesky',
          });
        }
      }
      return mastResults;
    });
  },
  searchFeeds: (q: string) => {
    // Search Bluesky feed generators by keyword + local AppView posts
    return Promise.all([
      fetch(`https://public.api.bsky.app/xrpc/app.bsky.unspecced.getPopularFeedGenerators?limit=25`)
        .then(r => r.json()).catch(() => ({ feeds: [] })),
      fetch(`${API}/api/feed/search?q=${encodeURIComponent(q)}&limit=5`)
        .then(r => r.json()).catch(() => ({ items: [] })),
    ]).then(([popular, appview]) => {
      // Filter popular feeds by keyword match on displayName or description
      const lowerQ = q.toLowerCase();
      const feedResults = (popular.feeds || [])
        .filter((f: any) => {
          const name = (f.displayName || '').toLowerCase();
          const desc = (f.description || '').toLowerCase();
          return name.includes(lowerQ) || desc.includes(lowerQ);
        })
        .map((f: any) => ({
          label: f.displayName,
          source_id: f.uri,
          description: f.description,
          avatar: f.avatar,
        }));
      // Add unique hashtag search terms from AppView posts
      const hashtagResult = {
        label: `#${q}`,
        source_id: q,
        description: `${(appview.items || []).length}+ posts on Bluesky`,
        platform: 'bluesky',
      };
      return [hashtagResult, ...feedResults];
    });
  },
  // (fix 3.5/3.6) Backend contract is POST /api/feed/comments with
  // {uri, text, parent_id} — the old {post_id, source, content,
  // parent_reply_id} body was silently dropped by serde, so replies never
  // persisted.
  reply: (postUri: string, content: string, parentId?: string) =>
    api<PostComment>('/api/feed/comments', {
      method: 'POST',
      body: JSON.stringify({ uri: postUri, text: content, parent_id: parentId ?? null }),
    }),
  // (fix 3.5/3.6) Comments are keyed by post URI: GET /api/feed/comments?uri=
  comments: (postUri: string) =>
    api<PostComment[]>(`/api/feed/comments?uri=${encodeURIComponent(postUri)}`),
  // (fix 3.1/3.2) Post creation hits POST /api/feed/post ({text, images:[{cid,
  // alt}], crosspost}) — /api/posts/create never existed.
  createPost: (text: string, images: Array<{ cid: string; alt?: string }> = [], crosspost = false) =>
    api<{ post: FeedPost; crosspost_results: Array<{ platform: string; ok: boolean; error?: string | null }> }>(
      '/api/feed/post',
      { method: 'POST', body: JSON.stringify({ text, images, crosspost }) },
    ),
};

// ── OAuth API ──
export const oauthApi = {
  blueskyAuthorize: () => api<{ url: string }>('/api/auth/bluesky/authorize'),
  blueskyCheck: () => api<{ linked: boolean; accounts: LinkedAccount[] }>('/api/oauth/bluesky/check'),
  mastodonAuthorize: (instance: string) =>
    api<{ url: string }>(`/api/auth/mastodon/authorize?instance=${encodeURIComponent(instance)}`),
  mastodonCheck: () => api<{ linked: boolean; accounts: LinkedAccount[] }>('/api/oauth/mastodon/check'),
  blueskySignup: () => api<{ url: string }>('/api/auth/oauth-signup/bluesky', { method: 'POST' }),
  mastodonSignup: (instance: string) =>
    api<{ url: string }>('/api/auth/oauth-signup/mastodon', {
      method: 'POST',
      body: JSON.stringify({ instance }),
    }),
  completeSignup: (tempToken: string, username: string) =>
    api<{ access_token: string; refresh_token: string }>('/api/auth/oauth-complete', {
      method: 'POST',
      body: JSON.stringify({ temp_token: tempToken, username }),
    }),
};

// ── Error Display Helper ──
const ERROR_MESSAGES: Record<string, string> = {
  ACCOUNT_DELETED: 'This account has been deleted.',
  ACCOUNT_PENDING: 'This account hasn\'t been verified yet.',
  TOO_MANY_ATTEMPTS: 'Too many attempts. Please try again later.',
  ACCOUNT_ALREADY_EXISTS: 'An account with this email already exists. Please log in.',
  BLUESKY_TOKEN_EXPIRED: 'Your Bluesky session has expired. Please try again.',
  INVALID_INSTANCE_URL: 'Not a valid Mastodon instance. Check the URL.',
  INVALID_CREDENTIALS: 'Invalid email or password.',
};

export function apiErrorDisplay(error: unknown): string {
  if (typeof error === 'string') {
    const known = ERROR_MESSAGES[error];
    if (known) return known;
    return error;
  }
  if (error && typeof error === 'object' && 'message' in error) {
    return (error as any).message || 'An error occurred';
  }
  return 'An error occurred';
}

// ── Account API ──
export const accountApi = {
  list: () => api<LinkedAccount[]>('/api/accounts'),
  unlink: (id: string) => apiRaw(`/api/accounts/${id}`, { method: 'DELETE' }),
  linkWithCredentials: (req: { provider: string; identifier: string; password: string; instance?: string }) =>
    api<{ id: string; provider: string; external_username: string; display_name: string; external_id: string; access_token?: string; refresh_token?: string; is_new_user?: boolean }>(
      '/api/accounts/link', { method: 'POST', body: JSON.stringify(req) }
    ),
  stats: () => api<AccountStats>('/api/accounts/stats'),
  refreshFollows: () => api<{ count: number }>('/api/accounts/refresh-follows', { method: 'POST' }),
  fediverseAuthorize: (instance: string) =>
    api<{ auth_url: string | null; platform: string; requires_credentials: boolean }>(
      '/api/auth/fediverse/authorize', { method: 'POST', body: JSON.stringify({ instance }) }
    ),
  deleteAccount: (immediate: boolean) =>
    api<{ status: string; deleted_at?: string }>('/api/account/delete', {
      method: 'POST',
      body: JSON.stringify({ immediate }),
    }),
  restoreAccount: () =>
    api<{ status: string }>('/api/account/restore', { method: 'POST' }),
  exportData: async () => {
    const token = getToken();
    const resp = await fetch(`${API}/api/account/export`, {
      headers: { Authorization: `Bearer ${token}` },
    });
    if (!resp.ok) throw new Error('Export failed');
    const blob = await resp.blob();
    const url = window.URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = resp.headers.get('content-disposition')?.match(/filename="(.+)"/)?.[1] || 'bytescape-export.zip';
    document.body.appendChild(a);
    a.click();
    a.remove();
    window.URL.revokeObjectURL(url);
  },
};

// ── Friends API ──
export const friendsApi = {
  mutual: () => api<MutualFriend[]>('/api/friends'),
};

// ── Subscription API ──
export const subscriptionApi = {
  list: () => api<Subscription[]>('/api/subscriptions'),
  create: (sub: { source: string; source_id: string; label: string; icon?: string; category?: string }) =>
    api<Subscription>('/api/subscriptions', { method: 'POST', body: JSON.stringify(sub) }),
  bootstrap: (interest_ids: string[]) =>
    api<Subscription[]>('/api/subscriptions/bootstrap', { method: 'POST', body: JSON.stringify({ interest_ids }) }),
  toggle: (id: string, enabled: boolean) =>
    api<Subscription>(`/api/subscriptions/${id}`, { method: 'PATCH', body: JSON.stringify({ enabled }) }),
  delete: (id: string) => apiRaw(`/api/subscriptions/${id}`, { method: 'DELETE' }),
};

// ── RSS API ──
export const rssApi = {
  list: () => api<RssSubscription[]>('/api/rss/subscriptions'),
  create: (url: string, label?: string) =>
    api<RssSubscription>('/api/rss/subscriptions', {
      method: 'POST',
      body: JSON.stringify({ url, label }),
    }),
  delete: (id: string) => apiRaw(`/api/rss/subscriptions/${id}`, { method: 'DELETE' }),
  feed: () => api<FeedResponse>('/api/rss/feed'),
};

// ── Import API ──
export const importApi = {
  googleUpload: async (file: File) => {
    const fd = new FormData();
    fd.append('file', file);
    const res = await apiRaw('/api/import/google', { method: 'POST', body: fd });
    if (!res.ok) {
      const msg = await res.text();
      throw new Error(msg);
    }
    return res.json() as Promise<{ imported: number; session_id: string; errors: string[] }>;
  },
  facebookUpload: async (file: File) => {
    const fd = new FormData();
    fd.append('file', file);
    const res = await apiRaw('/api/import/facebook', { method: 'POST', body: fd });
    if (!res.ok) {
      const msg = await res.text();
      throw new Error(msg);
    }
    return res.json() as Promise<{ imported: number; session_id: string; errors: string[] }>;
  },
  instagramUpload: async (file: File) => {
    const fd = new FormData();
    fd.append('file', file);
    const res = await apiRaw('/api/import/instagram', { method: 'POST', body: fd });
    if (!res.ok) {
      const msg = await res.text();
      throw new Error(msg);
    }
    return res.json() as Promise<{ imported: number; session_id: string; errors: string[] }>;
  },
  upload: async (file: File) => {
    const fd = new FormData();
    fd.append('file', file);
    // Auto-detect source by trying unified endpoint first
    const res = await apiRaw('/api/import', { method: 'POST', body: fd });
    if (!res.ok) {
      const msg = await res.text();
      throw new Error(msg);
    }
    return res.json() as Promise<{ imported: number; session_id: string; errors: string[]; source?: string }>;
  },
  uploadStream: async (file: File, onEvent: (event: any) => void): Promise<{ imported: number; errors: string[]; session_id?: string; source?: string }> => {
    const fd = new FormData();
    fd.append('file', file);
    const t = localStorage.getItem('bytescape_token');
    const res = await fetch(`${API}/api/import/stream`, {
      method: 'POST',
      headers: t ? { 'Authorization': `Bearer ${t}` } : {},
      body: fd,
    });
    if (!res.ok || !res.body) {
      const msg = await res.text();
      throw new Error(msg);
    }
    const reader = res.body.getReader();
    const decoder = new TextDecoder();
    let buffer = '';
    let imported = 0;
    let errors: string[] = [];
    let session_id: string | undefined;
    let source: string | undefined;
    let complete = false;

    while (!complete) {
      const { done, value } = await reader.read();
      if (done) break;
      buffer += decoder.decode(value, { stream: true });

      const lines = buffer.split('\n');
      buffer = lines.pop() || '';

      for (const line of lines) {
        if (line.startsWith('data: ')) {
          try {
            const event = JSON.parse(line.slice(6));
            if (event.type === 'complete') {
              imported = event.imported || 0;
              errors = event.errors || [];
              session_id = event.session_id;
              source = event.source;
              complete = true;
            }
            onEvent(event);
          } catch {}
        }
      }
    }
    return { imported, errors, session_id, source };
  },
  socialGraph: async (sessionId: string) => {
    return api<SocialGraphResponse>(`/api/import/${sessionId}/social-graph`);
  },
};

// ── Vault API ──
export interface MediaItem {
  id: string;
  storage_url: string;
  thumbnail_url: string | null;
  mime_type: string;
  width: number | null;
  height: number | null;
  alt_text: string | null;
  file_size: number | null;
  created_at: string;
}

export interface VaultResponse {
  items: MediaItem[];
  has_more: boolean;
}

export const vaultApi = {
  list: (limit?: number, offset?: number) =>
    api<VaultResponse>(`/api/vault?limit=${limit || 20}&offset=${offset || 0}`),
  detail: (id: string) => api<MediaItem>(`/api/vault/media/${id}`),
};

// The v2 backend returns the profile in its own snake_case shape (`stats.posts`,
// `is_own`, nullable `widget_layout`/`widget_themes`, `visitor_count`), which
// differs from the v1 frontend's `ProfileData` field names. Normalize once at
// the API boundary so every widget consumer keeps reading `ProfileData`.
function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

function asStr(value: unknown, fallback = ''): string {
  return typeof value === 'string' ? value : fallback;
}

function asNum(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) ? value : 0;
}

function asStrOrNull(value: unknown): string | null {
  return typeof value === 'string' ? value : null;
}

function asStrArray(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((v): v is string => typeof v === 'string') : [];
}

function normalizeProfile(raw: unknown): ProfileData {
  const root = isRecord(raw) ? raw : {};
  const stats = isRecord(root.stats) ? root.stats : {};
  const theme = root.theme;

  let themeId = 'terminal';
  if (typeof theme === 'string') themeId = theme;
  else if (isRecord(theme)) themeId = asStr(theme.id, asStr(theme.name, 'terminal'));

  // Round-tripped JSONB the frontend itself persisted — cast is structural only.
  const widgetLayout = (Array.isArray(root.widget_layout) ? root.widget_layout : []) as unknown as Widget[];
  const widgetThemes = (Array.isArray(root.widget_themes) ? root.widget_themes : []) as unknown as WidgetTheme[];

  // (fix 2.8/2.9) `custom_profile_fields` persists in two shapes: the v1
  // frontend shape ({field_key, label, content, visible}) and the backend's
  // own upserts ({key, label, value} — used for occupation/relationship,
  // which have no DB columns). Unify to the frontend shape so the header
  // widget round-trips instead of rendering `{key,…}` entries it can't read.
  const customProfileFields: NonNullable<ProfileData['custom_profile_fields']> = [];
  for (const item of Array.isArray(root.custom_profile_fields) ? root.custom_profile_fields : []) {
    if (!isRecord(item)) continue;
    const fieldKey = asStr(item.field_key ?? item.key);
    if (!fieldKey) continue;
    customProfileFields.push({
      field_key: fieldKey,
      label: asStr(item.label, fieldKey) || undefined,
      content: item.content !== undefined ? asStr(item.content) : asStr(item.value) || undefined,
      visible: item.visible !== false,
    });
  }
  const customFieldValue = (key: string): string | null =>
    customProfileFields.find(f => f.field_key === key)?.content ?? null;

  return {
    id: asStr(root.id),
    username: asStr(root.username),
    display_name: asStr(root.display_name, asStr(root.username)),
    bio: asStr(root.bio),
    avatar_url: asStrOrNull(root.avatar_url),
    header_url: asStrOrNull(root.header_url),
    theme: themeId,
    custom_css: asStr(root.custom_css),
    created_at: asStr(root.created_at),
    posts_count: asNum(stats.posts ?? root.posts_count),
    followers_count: asNum(stats.followers ?? root.followers_count),
    following_count: asNum(stats.following ?? root.following_count),
    is_own_profile: root.is_own === true || root.is_own_profile === true,
    is_following: root.is_following === true,
    visitor_count: asNum(root.visitor_count),
    location: asStrOrNull(root.location),
    website: asStrOrNull(root.website),
    pronouns: asStrOrNull(root.pronouns),
    // (fix 2.8/2.9) The backend never returns these as top-level fields —
    // they live in custom_profile_fields under the backend's own keys, so
    // derive them there or they read back null after every reload.
    relationship_status: asStrOrNull(root.relationship_status) ?? customFieldValue('relationship'),
    birthday: asStrOrNull(root.birthday),
    occupation: asStrOrNull(root.occupation) ?? customFieldValue('occupation'),
    interests: asStrArray(root.interests),
    custom_profile_fields: customProfileFields,
    widget_layout: widgetLayout,
    widget_themes: widgetThemes,
  };
}

/// (fix 3.2/2.4) Map one backend `ProfilePost` (uri/text/author_handle/…)
/// onto the v1 `FeedPost` shape every feed consumer renders.
function normalizeProfilePost(raw: unknown): FeedPost {
  const p = isRecord(raw) ? raw : {};
  const uri = asStr(p.uri ?? p.id);
  const mediaUrls = asStrArray(p.media_urls);
  const embedRaw = Array.isArray(p.embeds) ? p.embeds : [];
  const embeds: EmbedInfo[] = embedRaw
    .filter(isRecord)
    .map(e => ({
      kind: asStr(e.kind, 'unknown'),
      url: asStr(e.url),
      title: asStr(e.title) || undefined,
      description: asStr(e.description) || undefined,
      thumbnail: asStr(e.thumbnail) || undefined,
    }));
  return {
    id: uri,
    uri,
    cid: asStr(p.cid) || undefined,
    source: asStr(p.source, 'live'),
    author: {
      handle: asStr(p.author_handle, 'unknown'),
      display_name: asStr(p.author_display_name) || asStr(p.author_handle) || undefined,
    },
    content: asStr(p.text),
    content_type: 'text',
    // Imported-post media arrives as blob CIDs — resolve to the blob route.
    media: mediaUrls.map(cid => ({ url: `/api/blobs/${cid}`, thumbnail_url: `/api/blobs/${cid}` })),
    embeds,
    likes_count: asNum(p.like_count),
    shares_count: asNum(p.repost_count),
    replies_count: asNum(p.reply_count),
    created_at: asStr(p.created_at),
  };
}

/// (fix 3.2/2.4) Backend feed shape `{posts, cursor}` → v1 `FeedResponse`
/// `{items, cursor, has_more}`.
function normalizeProfileFeed(raw: unknown): FeedResponse {
  const root = isRecord(raw) ? raw : {};
  const posts = Array.isArray(root.posts) ? root.posts : [];
  const cursor = asStr(root.cursor) || undefined;
  return {
    items: posts.map(normalizeProfilePost),
    cursor,
    has_more: Boolean(cursor),
  };
}

export const profileApi = {
  me: () => api<ProfileData>('/api/profile/me').then(normalizeProfile),
  get: (username: string) => api<ProfileData>(`/api/profile/${encodeURIComponent(username)}`).then(normalizeProfile),
  // (fix 2.8/2.9) Map v1 field names onto the backend PUT contract at the
  // API boundary so every edited field actually persists: the backend wants
  // `relationship` (not `relationship_status`) and dedupes custom fields by
  // `key` — without the mirrored `key` every save appended a duplicate entry
  // instead of replacing it.
  update: (req: UpdateProfileRequest) => {
    const body: Record<string, unknown> = { ...req };
    if ('relationship_status' in body) {
      body.relationship = body.relationship_status;
      delete body.relationship_status;
    }
    if (Array.isArray(body.custom_profile_fields)) {
      const list = body.custom_profile_fields as Array<Record<string, unknown>>;
      const managed = ['relationship', 'relationship_status', 'occupation'];
      const keyed = new Map<string, Record<string, unknown>>();
      for (const f of list) {
        // v1 widgets write {field_key, content}; the backend's own upserts
        // write {key, value}. Normalize each entry to the canonical
        // {key, field_key, label, value, content, visible} so its dedup
        // matches regardless of which side last wrote it.
        const key = String(f.field_key ?? f.key ?? '');
        if (!key || managed.includes(key)) continue;
        const label = f.label ?? key;
        const value = f.content ?? f.value ?? '';
        keyed.set(key, {
          key,
          field_key: key,
          label,
          value,
          content: value,
          visible: f.visible !== false,
        });
      }
      body.custom_profile_fields = Array.from(keyed.values());
    }
    return api<ProfileData>('/api/profile/me', { method: 'PUT', body: JSON.stringify(body) }).then(normalizeProfile);
  },
  // (fix 3.2/2.4) The backend returns {posts: ProfilePost[], cursor} in its
  // own shape (uri/text/author_handle/…) and paginates by cursor — the old
  // code read `items`/`has_more`/`offset` that don't exist, so the profile
  // feed rendered nothing and "Load more" re-fetched page one.
  feed: (username: string, limit = 20, cursor?: string, filters?: { source?: string; dateFrom?: string; dateTo?: string }) => {
    const params = new URLSearchParams({ limit: String(limit) });
    if (cursor) params.set('cursor', cursor);
    if (filters?.source) params.set('source', filters.source);
    if (filters?.dateFrom) params.set('date_from', filters.dateFrom);
    if (filters?.dateTo) params.set('date_to', filters.dateTo);
    return api<unknown>(`/api/profile/${encodeURIComponent(username)}/feed?${params.toString()}`)
      .then(normalizeProfileFeed);
  },
  follow: (username: string) =>
    api<{ status: string }>(`/api/profile/${encodeURIComponent(username)}/follow`, { method: 'POST' }),
  unfollow: (username: string) =>
    api<{ status: string }>(`/api/profile/${encodeURIComponent(username)}/unfollow`, { method: 'POST' }),
  relationships: (usernames: string[]) =>
    api<Record<string, boolean>>(`/api/profile/relationships?usernames=${usernames.map(encodeURIComponent).join(',')}`),
  wall: (username: string, limit = 50, offset = 0) =>
    api<{ items: WallPost[]; has_more: boolean }>(`/api/profile/${encodeURIComponent(username)}/wall?limit=${limit}&offset=${offset}`),
  postWall: (username: string, content: string) =>
    api<WallPost>(`/api/profile/${encodeURIComponent(username)}/wall`, { method: 'POST', body: JSON.stringify({ content }) }),
  following: (username: string) =>
    api<FollowingView[]>(`/api/profile/${encodeURIComponent(username)}/following`),
  friends: (username: string) =>
    api<FriendView[]>(`/api/profile/${encodeURIComponent(username)}/friends`),
  uploadAvatar: async (file: File) => {
    const fd = new FormData();
    fd.append('file', file);
    const res = await apiRaw('/api/profile/me/avatar', { method: 'POST', body: fd });
    if (!res.ok) {
      const msg = await res.text();
      throw new Error(msg);
    }
    return res.json() as Promise<{ avatar_url: string }>;
  },
  uploadHeader: async (file: File) => {
    const fd = new FormData();
    fd.append('file', file);
    const res = await apiRaw('/api/profile/me/header', { method: 'POST', body: fd });
    if (!res.ok) {
      const msg = await res.text();
      throw new Error(msg);
    }
    return res.json() as Promise<{ header_url: string }>;
  },
};

// ── Follow API (by user ID / handle) ──
export const followApi = {
  follow: (handle: string) => {
    const username = handle.startsWith('@') ? handle.slice(1) : handle;
    return api<{ status: string }>(`/api/profile/${encodeURIComponent(username)}/follow`, { method: 'POST' });
  },
  unfollow: (handle: string) => {
    const username = handle.startsWith('@') ? handle.slice(1) : handle;
    return api<{ status: string }>(`/api/profile/${encodeURIComponent(username)}/unfollow`, { method: 'POST' });
  },
};

// ── Mute API ──
export interface MutedAccount {
  id: string;
  muted_did: string | null;
  muted_handle: string | null;
  muted_type: string;
  muted_at: string;
}

export const muteApi = {
  mute: (did: string | null, handle: string | null, type: 'mute' | 'block' = 'mute') =>
    api<{ ok: boolean; muted_did: string | null; muted_handle: string | null; type: string }>('/api/mute', {
      method: 'POST',
      body: JSON.stringify({ did, handle, type }),
    }),
  unmute: (did: string) =>
    api<{ ok: boolean; unmuted_did: string }>('/api/unmute', {
      method: 'POST',
      body: JSON.stringify({ did }),
    }),
  list: () => api<{ accounts: MutedAccount[] }>('/api/muted'),
};

// ── Events API ──
export const eventsApi = {
  list: (status: 'upcoming' | 'past' | 'all' = 'all', limit = 20, offset = 0) =>
    api<EventsFeedResponse>(`/api/events?status=${status}&limit=${limit}&offset=${offset}`),
  discover: (limit = 20, offset = 0) =>
    api<EventsFeedResponse>(`/api/events/discover?limit=${limit}&offset=${offset}`),
  rsvp: (eventId: string, status: string) =>
    api<{ status: string }>(`/api/events/${encodeURIComponent(eventId)}/rsvp`,
      { method: 'POST', body: JSON.stringify({ status }) }),
  myRsvps: () => api<EventsFeedResponse>('/api/events/my-rsvps'),
  deleteRsvp: (eventId: string) =>
    apiRaw(`/api/events/${encodeURIComponent(eventId)}/rsvp`, { method: 'DELETE' }),
  addReaction: (eventId: string, emoji: string) =>
    api<any>(`/api/events/${encodeURIComponent(eventId)}/reaction`,
      { method: 'POST', body: JSON.stringify({ emoji }) }),
  removeReaction: (eventId: string) =>
    apiRaw(`/api/events/${encodeURIComponent(eventId)}/reaction`, { method: 'DELETE' }),
  listComments: (eventId: string, limit = 20, offset = 0) =>
    api<any>(`/api/events/${encodeURIComponent(eventId)}/comments?limit=${limit}&offset=${offset}`),
  postComment: (eventId: string, content: string) =>
    api<any>(`/api/events/${encodeURIComponent(eventId)}/comments`,
      { method: 'POST', body: JSON.stringify({ content }) }),
  deleteComment: (eventId: string, commentId: string) =>
    apiRaw(`/api/events/${encodeURIComponent(eventId)}/comments/${encodeURIComponent(commentId)}`,
      { method: 'DELETE' }),
};

// ── Forums API ──
export interface ForumTopicData {
  id: string;
  title: string;
  content: string;
  content_html?: string;
  tags: string[];
  community?: string;
  pinned: boolean;
  locked: boolean;
  reply_count: number;
  view_count: number;
  last_reply_at?: string;
  created_at: string;
  author: { handle: string; display_name: string; avatar?: string };
}

export interface ForumTopicListResponse {
  items: ForumTopicData[];
  has_more: boolean;
}

export interface ForumReplyData {
  id: string;
  topic_id: string;
  content: string;
  content_html?: string;
  parent_reply_id?: string;
  created_at: string;
  author: { handle: string; display_name: string; avatar?: string };
}

// ── Exchange API ──
export interface ExchangeListingData {
  id: string;
  user_id: string;
  title: string;
  description: string;
  listing_type: string;
  category: string;
  price_cents: number | null;
  currency: string | null;
  location: string | null;
  tags: string[];
  image_urls: string[];
  status: string;
  view_count: number;
  created_at: string;
  updated_at: string;
  author?: { handle: string; display_name: string; avatar?: string };
}

export interface ExchangeMessageData {
  id: string;
  listing_id: string;
  sender_id: string;
  recipient_id: string;
  content: string;
  read: boolean;
  created_at: string;
  sender?: { handle: string; display_name: string; avatar?: string };
  recipient?: { handle: string; display_name: string; avatar?: string };
}

export interface ExchangeListResponse {
  items: ExchangeListingData[];
  has_more: boolean;
}

export const exchangeApi = {
  listListings: (params: string) =>
    api<ExchangeListResponse>(`/api/exchange/listings?${params}`),
  createListing: (data: {
    title: string; description: string; listing_type?: string;
    category?: string; price_cents?: number | null; currency?: string;
    location?: string; tags?: string[]; image_urls?: string[];
  }) =>
    api<ExchangeListingData>('/api/exchange/listings', { method: 'POST', body: JSON.stringify(data) }),
  getListing: (id: string) =>
    api<ExchangeListingData>(`/api/exchange/listings/${encodeURIComponent(id)}`),
  updateStatus: (id: string, status: string) =>
    api<ExchangeListingData>(`/api/exchange/listings/${encodeURIComponent(id)}`, {
      method: 'PUT', body: JSON.stringify({ status }),
    }),
  deleteListing: (id: string) =>
    apiRaw(`/api/exchange/listings/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  sendMessage: (listingId: string, content: string) =>
    api<ExchangeMessageData>(`/api/exchange/listings/${encodeURIComponent(listingId)}/messages`, {
      method: 'POST', body: JSON.stringify({ content }),
    }),
  listMessages: (listingId: string, params: string) =>
    api<ExchangeMessageData[]>(`/api/exchange/listings/${encodeURIComponent(listingId)}/messages?${params}`),
  listInbox: (params: string) =>
    api<ExchangeMessageData[]>(`/api/exchange/messages/inbox?${params}`),
};

export const forumsApi = {
  listTopics: (params: string) =>
    api<ForumTopicListResponse>(`/api/forums/topics?${params}`),
  createTopic: (data: { title: string; content: string; community?: string; tags?: string[] }) =>
    api<ForumTopicData>('/api/forums/topics', { method: 'POST', body: JSON.stringify(data) }),
  getTopic: (id: string) =>
    api<ForumTopicData>(`/api/forums/topics/${encodeURIComponent(id)}`),
  addReply: (topicId: string, data: { content: string; parent_reply_id?: string }) =>
    api<ForumReplyData>(`/api/forums/topics/${encodeURIComponent(topicId)}/replies`, { method: 'POST', body: JSON.stringify(data) }),
  listReplies: (topicId: string, params: string) =>
    api<ForumReplyData[]>(`/api/forums/topics/${encodeURIComponent(topicId)}/replies?${params}`),
};

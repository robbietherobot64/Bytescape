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
  text: string;
  images: { cid: string; alt?: string }[];
  crosspost: boolean;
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
  source: string;
  /// AT Protocol record URI (fix 3.5/3.6) — the comment API keys on this,
  /// not the display id.
  uri?: string;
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

export interface SocialGraphMatch {
  user_id: string;
  display_name: string;
  handle: string;
  avatar: string | null;
  match_type: string;
  confidence: string;
  source: string;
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
  unmatched_with_handles: SocialGraphUnmatched[];
}

export interface MutualFriend {
  handle: string;
  display_name: string;
  avatar?: string;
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
  did?: string | null;
  theme: string;
  custom_css: string;
  created_at: string;
  posts_count: number;
  followers_count: number;
  following_count: number;
  visitor_count: number;
  is_own_profile: boolean;
  is_following: boolean;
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
  relationship?: string | null;
  /** Frontend alias — mapped to `relationship` in the save handler */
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

// ── Feed API ──

/// Backend `FeedPost` is flat (`author_handle`, `text`, `like_count`,
/// `embeds` JSON); the UI renders the nested shape (`author: {handle}`,
/// `content`, `likes_count`, `media[]`). This adapter is the single
/// translation point — every feed endpoint maps through it.
const mapFeedPost = (r: any): FeedPost => {
  const images = (r.embeds?.images || []).map((i: any) => ({
    url: i.fullsize || i.thumb,
    mime_type: 'image/jpeg',
    alt_text: i.alt,
  }));
  const embeds: EmbedInfo[] = [
    ...(r.embeds?.images || []).map((i: any) => ({ kind: 'image', url: i.fullsize || i.thumb })),
  ];
  if (r.embeds?.external) {
    const ex = r.embeds.external;
    embeds.push({
      kind: 'link',
      url: ex.uri || ex.url || '',
      title: ex.title,
      description: ex.description,
      thumbnail: ex.thumb,
    });
  }
  if (r.embeds?.record) {
    embeds.push({ kind: 'quote', url: r.embeds.record.uri || '' });
  }
  return {
    id: r.uri || r.cid,
    source: (r.author_did || '').startsWith('did:web:') ? 'bytescape' : 'bluesky',
    uri: r.uri,
    cid: r.cid,
    author: {
      handle: r.author_handle,
      display_name: r.author_display_name,
      avatar: r.author_avatar_url,
    },
    content: r.text,
    content_type: r.content_type || 'short',
    media: images,
    embeds,
    likes_count: r.like_count || 0,
    shares_count: r.repost_count || 0,
    replies_count: r.reply_count || 0,
    created_at: r.created_at,
    reaction_counts: r.reactions?.counts,
    user_reaction: r.reactions?.viewer_emoji,
    is_own: r.is_own,
    display_name: r.author_display_name,
  };
};

const mapFeedResponse = (d: any): FeedResponse => ({
  items: (d.items || []).map(mapFeedPost),
  cursor: d.cursor,
  has_more: !!d.has_more,
});

export const feedApi = {
  search: (q: string) => api<FeedResponse>(`/api/feed/search?q=${encodeURIComponent(q)}`),
  discover: () => api<any>('/api/discover').then(mapFeedResponse),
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
    return api<any>(`/api/feed/combined?${params.toString()}`, { cache: 'no-store' }).then(mapFeedResponse);
  },
  sources: (sources: string, cursor?: string) =>
    api<any>(
      `/api/feed?sources=${encodeURIComponent(sources)}${cursor ? `&cursor=${encodeURIComponent(cursor)}` : ''}`
    ).then(mapFeedResponse),
  searchPeople: (q: string) => {
    // Search Bluesky actors
    return fetch(`https://public.api.bsky.app/xrpc/app.bsky.actor.searchActors?q=${encodeURIComponent(q)}&limit=10`)
      .then(r => r.json()).catch(() => ({ actors: [] }))
      .then((bsky) => {
        return (bsky.actors || []).map((a: any) => ({
          label: a.handle,
          source_id: a.did,
          description: a.description,
          avatar: a.avatar,
        }));
      });
  },
  searchHashtags: (q: string) => {
    // Search Bluesky AppView posts with #q
    return fetch(`${API}/api/feed/sources?sources=hashtag:${encodeURIComponent(q)}&limit=1`)
      .then(r => r.json()).catch(() => ({ items: [] }))
      .then((appview) => {
        const results: { label: string; source_id: string; description: string; platform: string }[] = [];
        const appviewCount = (appview.items || []).length;
        if (appviewCount > 0) {
          results.push({
            label: `#${q}`,
            source_id: q,
            description: `${appviewCount}+ posts (Bluesky)`,
            platform: 'bluesky',
          });
        }
        return results;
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
  reply: (postUri: string, content: string, parentId?: string) =>
    api<PostComment>('/api/feed/comments', {
      method: 'POST',
      body: JSON.stringify({ uri: postUri, text: content, parent_id: parentId ?? null }),
    }),
  comments: (postUri: string) =>
    api<PostComment[]>(`/api/feed/comments?uri=${encodeURIComponent(postUri)}`),
};

// ── OAuth API ──
export const oauthApi = {
  blueskyAuthorize: () => api<{ url: string }>('/api/auth/bluesky/authorize'),
  blueskySignup: () => api<{ url: string }>('/api/auth/oauth-signup/bluesky', { method: 'POST' }),
};

// ── Error Display Helper ──
const ERROR_MESSAGES: Record<string, string> = {
  ACCOUNT_DELETED: 'This account has been deleted.',
  ACCOUNT_PENDING: 'This account hasn\'t been verified yet.',
  TOO_MANY_ATTEMPTS: 'Too many attempts. Please try again later.',
  ACCOUNT_ALREADY_EXISTS: 'An account with this email already exists. Please log in.',
  BLUESKY_TOKEN_EXPIRED: 'Your Bluesky session has expired. Please try again.',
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
export interface LinkedAccount {
  id: string;
  provider: string;
  external_username: string;
  created_at: string;
  following: number;
  followers: number;
  posts: number;
}

export interface AccountInfo {
  id: string;
  handle: string;
  did: string | null;
  user_type: string;
  email: string | null;
  email_verified: boolean;
  display_name: string | null;
  avatar_url: string | null;
  linked_accounts: LinkedAccountView[];
  created_at: string;
  pds_endpoint: string | null;
  invite_code: { code: string; max_uses: number; use_count: number; remaining: number; is_active: boolean } | null;
  signing_key_fingerprint: string | null;
}

export interface LinkedAccountView {
  provider: string;
  external_id: string;
  external_username: string | null;
  can_crosspost: boolean;
}

export const accountApi = {
  me: () => api<AccountInfo>('/api/accounts/me'),
  list: async () => {
    const info = await api<AccountInfo>('/api/accounts/me');
    return (info.linked_accounts || []).map((la, i) => ({
      id: la.external_id || `${la.provider}-${i}`,
      provider: la.provider,
      external_username: la.external_username || la.external_id,
      created_at: info.created_at,
      following: 0,
      followers: 0,
      posts: 0,
    }));
  },
  unlink: (id: string) => apiRaw(`/api/accounts/link/bluesky`, { method: 'DELETE' }),
  deleteAccount: (password?: string) =>
    apiRaw('/api/auth/account', {
      method: 'DELETE',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ password: password || null }),
    }),
  exportData: async () => {
    const token = getToken();
    const resp = await fetch(`${API}/api/accounts/export`, {
      headers: { Authorization: `Bearer ${token}` },
    });
    if (!resp.ok) throw new Error('Export failed');
    // Backend returns a JSON snapshot (GDPR export) — serialize to a
    // downloadable .json file.
    const data = await resp.json();
    const blob = new Blob([JSON.stringify(data, null, 2)], { type: 'application/json' });
    const url = window.URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = 'bytescape-export.json';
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
export interface Subscription {
  id: string;
  source: string;
  source_id: string;
  label: string;
  icon: string;
  category: string;
  enabled: boolean;
}

interface SourceItem {
  id: string;
  label: string;
  icon: string | null;
  avatar_url: string | null;
  platform: string | null;
  mutual: boolean;
  did: string | null;
  handle: string | null;
  target: string | null;
}

interface SourcesResponse {
  following: SourceItem[];
  feeds: SourceItem[];
  hashtags: SourceItem[];
  subscriptions: SourceItem[];
}

const CATEGORY_MAP: Record<string, string> = {
  follows: 'follow',
  feeds: 'feed',
  hashtags: 'hashtag',
  subscriptions: 'subscription',
};

function sourceToSubscription(item: SourceItem, category: string): Subscription {
  return {
    id: item.id,
    source: category,
    source_id: item.target || item.did || item.handle || item.id,
    label: item.label,
    icon: item.icon || '',
    category,
    enabled: true,
  };
}

export const subscriptionApi = {
  list: async () => {
    const res = await api<SourcesResponse>('/api/feed/sources');
    return [
      ...(res.following || []).map(s => sourceToSubscription(s, 'follows')),
      ...(res.feeds || []).map(s => sourceToSubscription(s, 'feeds')),
      ...(res.hashtags || []).map(s => sourceToSubscription(s, 'hashtags')),
      ...(res.subscriptions || []).map(s => sourceToSubscription(s, 'subscriptions')),
    ];
  },
  create: async (sub: { source: string; source_id: string; label: string; icon?: string; category?: string }) => {
    const type = CATEGORY_MAP[sub.category || sub.source] || 'subscription';
    return api<{ added: boolean }>('/api/feed/sources', {
      method: 'POST',
      body: JSON.stringify({ type, target: sub.source_id, label: sub.label }),
    }).then(() => ({ ...sub, id: `${type}:${sub.source_id}`, enabled: true }));
  },
  bootstrap: async (interest_ids: string[]) => {
    // Seed hashtag subscriptions from interest IDs (no backend bootstrap
    // endpoint — create each as a hashtag source).
    await Promise.allSettled(interest_ids.map(id =>
      api('/api/feed/sources', {
        method: 'POST',
        body: JSON.stringify({ type: 'hashtag', target: id, label: id }),
      })
    ));
    return subscriptionApi.list();
  },
  toggle: (id: string, enabled: boolean) =>
    api<Subscription>(`/api/feed/sources`, { method: 'POST', body: JSON.stringify({ type: 'hashtag', target: id }) }),
  delete: async (id: string) => {
    // id is `{category}:{target}` from the backend SourceItem
    const sep = id.indexOf(':');
    const category = sep > 0 ? id.slice(0, sep) : 'subscription';
    const target = sep > 0 ? id.slice(sep + 1) : id;
    const type = CATEGORY_MAP[category] || 'subscription';
    return apiRaw('/api/feed/sources', {
      method: 'DELETE',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ type, target }),
    });
  },
};

// ── Import API ──
export const importApi = {
  upload: async (file: File) => {
    const fd = new FormData();
    fd.append('file', file);
    const res = await apiRaw('/api/import/upload', { method: 'POST', body: fd });
    if (!res.ok) {
      const msg = await res.text();
      throw new Error(msg);
    }
    return res.json() as Promise<{ session_id: string; status: string }>;
  },
  uploadStream: async (file: File, onEvent: (event: any) => void): Promise<{ imported: number; errors: string[]; session_id?: string; source?: string }> => {
    // 1. Upload → get session_id
    const { session_id } = await importApi.upload(file);
    // 2. Stream progress via SSE (EventSource can't set headers → ?token=)
    const token = localStorage.getItem('bytescape_token');
    return new Promise((resolve, reject) => {
      const es = new EventSource(`${API}/api/import/progress/${encodeURIComponent(session_id)}?token=${encodeURIComponent(token || '')}`);
      let imported = 0;
      let errors: string[] = [];
      let source: string | undefined;
      let settled = false;

      const finish = (fn: () => void) => {
        if (settled) return;
        settled = true;
        es.close();
        fn();
      };

      es.addEventListener('progress', (e) => {
        try {
          const ev = JSON.parse((e as MessageEvent).data);
          onEvent({ type: 'progress', imported: ev.imported, total: ev.total, skipped: ev.skipped, media: ev.media, contacts: ev.contacts, error_count: ev.error_count });
        } catch {}
      });
      es.addEventListener('complete', (e) => {
        try {
          const ev = JSON.parse((e as MessageEvent).data);
          imported = ev.imported || 0;
          source = ev.source;
          onEvent({ type: 'complete', imported: ev.imported, total: ev.total, skipped: ev.skipped, media: ev.media, contacts: ev.contacts, error_count: ev.error_count });
          finish(() => resolve({ imported, errors, session_id, source }));
        } catch (err) {
          finish(() => reject(err));
        }
      });
      es.addEventListener('failed', (e) => {
        try {
          const ev = JSON.parse((e as MessageEvent).data);
          finish(() => reject(new Error(ev.message || 'Import failed')));
        } catch (err) {
          finish(() => reject(err));
        }
      });
      es.addEventListener('item_error', (e) => {
        try {
          const ev = JSON.parse((e as MessageEvent).data);
          errors.push(ev.message || 'item error');
          onEvent({ type: 'error', message: ev.message });
        } catch {}
      });
      es.onerror = () => {
        finish(() => reject(new Error('Import progress stream disconnected')));
      };
    });
  },
  socialGraph: async (sessionId: string) => {
    return api<SocialGraphResponse>(`/api/social-graph/matches`);
  },
};

// ── Vault API ──
export interface VaultPost {
  uri: string;
  source_platform: string;
  content_type: string | null;
  content_text: string | null;
  media: string[];
  original_ts: string | null;
  original_url: string | null;
}

export interface VaultResponse {
  posts: VaultPost[];
  cursor: string | null;
}

export const vaultApi = {
  list: (limit?: number, cursor?: string) =>
    api<VaultResponse>(`/api/vault?limit=${limit || 20}${cursor ? `&cursor=${encodeURIComponent(cursor)}` : ''}`),
};

export const profileApi = {
  me: () => api<ProfileData>('/api/profile/me'),
  get: (username: string) => api<ProfileData>(`/api/profile/${encodeURIComponent(username)}`),
  update: (req: UpdateProfileRequest) =>
    api<ProfileData>('/api/profile/me', { method: 'PUT', body: JSON.stringify(req) }),
  feed: (username: string, limit = 20, offset = 0, filters?: { source?: string; dateFrom?: string; dateTo?: string }) => {
    let url = `/api/profile/${encodeURIComponent(username)}/feed?limit=${limit}&offset=${offset}`;
    if (filters?.source) url += `&source=${encodeURIComponent(filters.source)}`;
    if (filters?.dateFrom) url += `&date_from=${encodeURIComponent(filters.dateFrom)}`;
    if (filters?.dateTo) url += `&date_to=${encodeURIComponent(filters.dateTo)}`;
    return api<any>(url).then(mapFeedResponse);
  },
  follow: (username: string) =>
    api<{ status: string }>(`/api/profile/${encodeURIComponent(username)}/follow`, { method: 'POST' }),
  unfollow: (username: string) =>
    api<{ status: string }>(`/api/profile/${encodeURIComponent(username)}/follow`, { method: 'DELETE' }),
  wall: (username: string, limit = 50, offset = 0) =>
    api<{ items: WallPost[]; has_more: boolean }>(`/api/profile/${encodeURIComponent(username)}/wall?limit=${limit}&offset=${offset}`),
  postWall: (username: string, content: string) =>
    api<WallPost>(`/api/profile/${encodeURIComponent(username)}/wall`, { method: 'POST', body: JSON.stringify({ content }) }),
  following: (username: string) =>
    api<FollowingView[]>(`/api/profile/${encodeURIComponent(username)}/following`),
  followers: (username: string) =>
    api<FollowingView[]>(`/api/profile/${encodeURIComponent(username)}/followers`),
  uploadAvatar: async (file: File) => {
    const fd = new FormData();
    fd.append('file', file);
    const res = await apiRaw('/api/media/upload', { method: 'POST', body: fd });
    if (!res.ok) {
      const msg = await res.text();
      throw new Error(msg);
    }
    const data = await res.json() as { url: string };
    return { avatar_url: data.url };
  },
  uploadHeader: async (file: File) => {
    const fd = new FormData();
    fd.append('file', file);
    const res = await apiRaw('/api/media/upload', { method: 'POST', body: fd });
    if (!res.ok) {
      const msg = await res.text();
      throw new Error(msg);
    }
    const data = await res.json() as { url: string };
    return { header_url: data.url };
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
    return api<{ status: string }>(`/api/profile/${encodeURIComponent(username)}/follow`, { method: 'DELETE' });
  },
};

// ── Mute API ──
export interface MutedAccount {
  did: string;
  handle: string;
  display_name: string | null;
  avatar_url: string | null;
  created_at: string;
}

export const muteApi = {
  mute: (did: string | null, handle: string | null, type: 'mute' | 'block' = 'mute') =>
    api<{ ok: boolean; muted_did: string | null; muted_handle: string | null; type: string }>('/api/mutes', {
      method: 'POST',
      body: JSON.stringify({ did, handle, type }),
    }),
  unmute: (did: string) =>
    api<{ ok: boolean; unmuted_did: string }>(`/api/mutes/${encodeURIComponent(did)}`, {
      method: 'DELETE',
    }),
  list: () => api<{ muted: MutedAccount[] }>('/api/mutes'),
};

// ── Events API ──
export interface EventEntry {
  uri: string;
  cid: string;
  author_did: string;
  author_handle: string;
  author_display_name: string | null;
  author_avatar_url: string | null;
  title: string;
  description: string | null;
  start_time: string;
  end_time: string | null;
  location: { name?: string; address?: string; lat?: number; long?: number } | null;
  image_url: string | null;
  created_at: string;
  going_count: number;
  interested_count: number;
  not_going_count: number;
  viewer_rsvp: string | null;
}

export interface EventsFeedResponse {
  items: EventEntry[];
  cursor: string | null;
  sort: string;
}

export const eventsApi = {
  list: (status: 'upcoming' | 'past' | 'all' = 'all', limit = 20, offset = 0) =>
    api<EventsFeedResponse>(`/api/events?sort=${status}&limit=${limit}`),
  rsvp: (eventId: string, status: string) =>
    api<{ status: string; viewer_rsvp: string; going_count: number; interested_count: number; not_going_count: number }>(`/api/events/${encodeURIComponent(eventId)}/rsvp`,
      { method: 'POST', body: JSON.stringify({ status }) }),
  deleteRsvp: (eventId: string) =>
    apiRaw(`/api/events/${encodeURIComponent(eventId)}/rsvp`, { method: 'DELETE' }),
  addReaction: (eventId: string, emoji: string) =>
    api<{ viewer_emoji: string | null; reactions: Record<string, number> }>('/api/feed/react',
      { method: 'POST', body: JSON.stringify({ uri: eventId, cid: '', emoji }) }),
  removeReaction: (eventId: string) =>
    api<{ viewer_emoji: string | null; reactions: Record<string, number> }>('/api/feed/react',
      { method: 'POST', body: JSON.stringify({ uri: eventId, cid: '', emoji: '❤️' }) }),
  listComments: (eventId: string, limit = 20, offset = 0) =>
    api<{ id: string; author_handle: string; author_display_name: string | null; text: string; created_at: string }[]>(`/api/feed/comments?uri=${encodeURIComponent(eventId)}`),
  postComment: (eventId: string, content: string) =>
    api<{ id: string; author_handle: string; author_display_name: string | null; text: string; created_at: string }>('/api/feed/comments',
      { method: 'POST', body: JSON.stringify({ uri: eventId, text: content }) }),
  deleteComment: (eventId: string, commentId: string) =>
    apiRaw(`/api/feed/comment/${encodeURIComponent(commentId)}`, { method: 'DELETE' }),
};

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
      method: 'PATCH', body: JSON.stringify({ status }),
    }),
  deleteListing: (id: string) =>
    apiRaw(`/api/exchange/listings/${encodeURIComponent(id)}`, { method: 'DELETE' }),
};

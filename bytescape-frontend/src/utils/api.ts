const API = 'http://localhost:8080';

export async function api<T>(path: string, opts?: RequestInit): Promise<T> {
  const h: Record<string, string> = { 'Content-Type': 'application/json' };
  const t = localStorage.getItem('bytescape_token');
  if (t) h['Authorization'] = `Bearer ${t}`;
  const res = await fetch(`${API}${path}`, { ...opts, headers: { ...h, ...(opts?.headers as Record<string, string> || {}) } });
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
  return fetch(`${API}${path}`, { ...opts, headers: { ...h, ...(opts?.headers as Record<string, string> || {}) } });
}

export function setToken(token: string) { localStorage.setItem('bytescape_token', token); }
export function getToken(): string | null { return localStorage.getItem('bytescape_token'); }
export function clearToken() { localStorage.removeItem('bytescape_token'); }

export function userFromToken(): { username: string; sub: string } | null {
  try {
    const t = getToken(); if (!t) return null;
    return JSON.parse(atob(t.split('.')[1]));
  } catch { return null; }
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
}

export interface FeedResponse {
  items: FeedPost[];
  cursor?: string;
  has_more: boolean;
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

export interface LinkedAccount {
  id: string;
  provider: string;
  external_username: string;
  created_at: string;
  following: number;
  followers: number;
  posts: number;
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
  location: string | null;
  website: string | null;
  pronouns: string | null;
  relationship_status: string | null;
  birthday: string | null;
  occupation: string | null;
  interests: string[];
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
  combined: (interestIds: string[]) =>
    api<FeedResponse>(
      interestIds.length > 0
        ? `/api/feed/combined?ids=${interestIds.map(encodeURIComponent).join(',')}`
        : '/api/feed/combined'
    ),
};

// ── OAuth API ──
export const oauthApi = {
  blueskyAuthorize: () => api<{ url: string }>('/api/auth/bluesky/authorize'),
  blueskyCheck: () => api<{ linked: boolean; accounts: LinkedAccount[] }>('/api/oauth/bluesky/check'),
  mastodonAuthorize: (instance: string) =>
    api<{ url: string }>(`/api/auth/mastodon/authorize?instance=${encodeURIComponent(instance)}`),
  mastodonCheck: () => api<{ linked: boolean; accounts: LinkedAccount[] }>('/api/oauth/mastodon/check'),
};

// ── Account API ──
export const accountApi = {
  list: () => api<LinkedAccount[]>('/api/accounts'),
  unlink: (id: string) => apiRaw(`/api/accounts/${id}`, { method: 'DELETE' }),
  linkWithCredentials: (req: { provider: string; identifier: string; password: string; instance?: string }) =>
    api<{ id: string; provider: string; external_username: string; display_name: string; external_id: string }>(
      '/api/accounts/link', { method: 'POST', body: JSON.stringify(req) }
    ),
  stats: () => api<AccountStats>('/api/accounts/stats'),
  refreshFollows: () => api<{ count: number }>('/api/accounts/refresh-follows', { method: 'POST' }),
  fediverseAuthorize: (instance: string) =>
    api<{ auth_url: string | null; platform: string; requires_credentials: boolean }>(
      '/api/auth/fediverse/authorize', { method: 'POST', body: JSON.stringify({ instance }) }
    ),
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

export const profileApi = {
  me: () => api<ProfileData>('/api/profile/me'),
  get: (username: string) => api<ProfileData>(`/api/profile/${encodeURIComponent(username)}`),
  update: (req: UpdateProfileRequest) =>
    api<ProfileData>('/api/profile/me', { method: 'PUT', body: JSON.stringify(req) }),
  feed: (username: string, limit = 20, offset = 0) =>
    api<FeedResponse>(`/api/profile/${encodeURIComponent(username)}/feed?limit=${limit}&offset=${offset}`),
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

/** Shared types for the Bytescape feed system. */

export interface FeedPost {
  uri: string;
  cid: string;
  author_did: string;
  author_handle: string;
  author_display_name?: string;
  author_avatar_url?: string;
  text: string;
  created_at: string;
  embeds?: PostEmbeds;
  reply_parent?: string;
  reply_root?: string;
  like_count: number;
  repost_count: number;
  reply_count: number;
  labels?: string[];
  /** Viewer's like URI if they've liked this post */
  viewer_like?: string;
  /** Viewer's repost URI if they've reposted this post (FR-15) */
  viewer_repost?: string;
  /** Emoji reaction summary (FR-15): per-emoji counts + viewer's emoji */
  reactions?: ReactionSummary;
  /** Repost attribution — who reposted this */
  reposted_by?: {
    did: string;
    handle: string;
    display_name?: string;
    avatar_url?: string;
  };
  /** True if this is a repost record (app.bsky.feed.repost) */
  is_repost?: boolean;
}

/**
 * Emoji reaction summary (FR-15). `counts` includes ❤️ (mirrors
 * `like_count`); the other emojis are Bytescape-local reactions.
 */
export interface ReactionSummary {
  counts: Record<string, number>;
  viewer_emoji?: string | null;
}

/** One comment on a post (FR-15 threading). `parent_id` nests replies. */
export interface PostComment {
  id: string;
  post_uri: string;
  parent_id: string | null;
  author_did: string;
  author_handle?: string | null;
  author_display_name?: string | null;
  author_avatar_url?: string | null;
  text: string;
  created_at: string;
}

export interface PostEmbeds {
  images?: EmbedImage[];
  video?: EmbedVideo;
  external?: EmbedExternal;
  record?: EmbedRecord;
  /** Bluesky: app.bsky.embed.recordWithMedia */
  record_with_media?: {
    record: EmbedRecord;
    media?: { images?: EmbedImage[]; video?: EmbedVideo; external?: EmbedExternal };
  };
  /** Bytescape composer metadata (FR-13): mood, check-in, mention facets */
  bytescape?: {
    mood?: string;
    check_in?: { name: string; url?: string; lat?: number; lon?: number };
    facets?: PostFacet[];
    /** FR-14: cross-post outcome, persisted so cards can show a badge */
    crosspost?: {
      platform: string;
      ok: boolean;
      uri?: string | null;
      error?: string | null;
    };
  };
}

/** app.bsky.richtext.facet — mention/entity ranges over post text. */
export interface PostFacet {
  index: { byteStart: number; byteEnd: number };
  features: Array<{ $type: string; did?: string; handle?: string }>;
}

/** Per-platform cross-post outcome (FR-14). */
export interface CrossPostResult {
  platform: string;
  ok: boolean;
  uri?: string | null;
  error?: string | null;
}

export interface EmbedImage {
  thumb: string;
  fullsize: string;
  alt?: string;
  aspect_ratio?: { width: number; height: number };
}

export interface EmbedVideo {
  playlist: string;
  thumbnail?: string;
  alt?: string;
  aspect_ratio?: { width: number; height: number };
}

export interface EmbedExternal {
  uri: string;
  title?: string;
  description?: string;
  thumb?: string;
}

export interface EmbedRecord {
  uri: string;
  cid?: string;
  /** Resolved quoted post (from appview) */
  post?: FeedPost;
}

export type SortMode = "new" | "popular";

export type SourceCategory = "following" | "feeds" | "hashtags" | "subscriptions";

export interface SourceItem {
  id: string;
  label: string;
  icon?: string;
  avatar_url?: string;
  platform?: string;
  mutual?: boolean;
}

export interface SourceCategoryData {
  key: SourceCategory;
  label: string;
  icon: string;
  items: SourceItem[];
  enabled: boolean;
}

export interface FeedFilter {
  id: string;
  label: string;
  icon: string;
  category: SourceCategory;
}

export interface ProfileSummary {
  did: string;
  handle: string;
  display_name?: string;
  avatar_url?: string;
  is_mutual?: boolean;
}

export interface SearchResult {
  did: string;
  handle: string;
  display_name?: string;
  avatar_url?: string;
  description?: string;
  platform?: string;
  /** `people` | `hashtag` | `feed` — decides the source type on add */
  kind?: string;
}

export interface Notification {
  id: string;
  type: "like" | "repost" | "follow" | "reply" | "mention" | "profile_comment";
  actor_did: string;
  actor_handle: string;
  actor_display_name?: string;
  actor_avatar_url?: string;
  subject_uri?: string;
  subject_text?: string;
  created_at: string;
  read: boolean;
}

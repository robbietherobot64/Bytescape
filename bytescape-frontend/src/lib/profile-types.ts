/** Shared types for the Bytescape profile system (v2). */

/** A widget placed on the profile grid. Shape matches the v1 `Widget[]` model
 *  stored in `users.widget_layout` (decision 2026-08-09 — app DB, not PDS). */
export interface ProfileWidget {
  i: string;
  x: number;
  y: number;
  w: number;
  h: number;
  type: string;
  data?: Record<string, unknown>;
  theme_id?: string | null;
}

/** Per-widget theme. Shape matches v1 `WidgetTheme[]` in `users.widget_themes`. */
export interface WidgetTheme {
  id: string;
  name: string;
  background: string;
  border_color: string;
  border_radius: number;
  text_color: string;
  font_family: string;
  padding: number;
  shadow: string;
}

/** A custom profile field (built-in or user-defined section). */
export interface CustomProfileField {
  key: string;
  label: string;
  value: string;
  icon?: string;
  builtin?: boolean;
}

export interface ProfileStats {
  posts: number;
  followers: number;
  following: number;
}

export interface Profile {
  id: string;
  username: string;
  display_name: string | null;
  user_type: string;
  did: string | null;
  bio: string | null;
  avatar_url: string | null;
  header_url: string | null;
  location: string | null;
  website: string | null;
  pronouns: string | null;
  birthday: string | null;
  interests: string[];
  theme: Record<string, unknown> | null;
  theme_app_wide: boolean;
  custom_css: string | null;
  widget_layout: ProfileWidget[] | null;
  widget_themes: WidgetTheme[] | null;
  custom_profile_fields: CustomProfileField[] | null;
  status: string;
  visitor_count: number;
  stats: ProfileStats;
  is_own: boolean;
  is_following: boolean;
}

/** A post in the unified profile feed (FR-11: live + imported interleaved). */
export interface ProfilePost {
  uri: string;
  cid: string;
  author_did: string;
  author_handle: string;
  text: string;
  created_at: string;
  embeds: unknown | null;
  /** Media blob CIDs for imported posts (resolved via /api/blobs/{cid});
   *  live post media lives inside `embeds`. */
  media_urls: string[] | null;
  /** "live" (app.bsky.feed.post) or "imported" (com.bytescape.archive.post) */
  source: string;
  source_platform: string | null;
  like_count: number;
  repost_count: number;
  reply_count: number;
}

export interface ProfileFeedResponse {
  posts: ProfilePost[];
  cursor: string | null;
}

export interface FollowEntry {
  did: string;
  handle: string;
  display_name: string | null;
  avatar_url: string | null;
}

export interface CommentEntry {
  id: string;
  author_handle: string;
  author_display_name: string | null;
  author_avatar_url: string | null;
  text: string;
  media_urls: string[] | null;
  created_at: string;
  deletable: boolean;
}

export interface WallEntry {
  id: string;
  author_handle: string;
  author_display_name: string | null;
  author_avatar_url: string | null;
  text: string;
  media_urls: string[] | null;
  created_at: string;
  deletable: boolean;
  /** True when the profile owner has promoted this entry to their feed
   *  (FR-24 promote-to-post). */
  promoted: boolean;
}

/** Identity + customization fields editable by the owner (ProfileEditForm). */
export interface ProfileEditInput {
  display_name?: string | null;
  bio?: string | null;
  avatar_url?: string | null;
  header_url?: string | null;
  location?: string | null;
  website?: string | null;
  pronouns?: string | null;
  birthday?: string | null;
  relationship?: string | null;
  occupation?: string | null;
  interests?: string[];
  theme?: Record<string, unknown> | null;
  theme_app_wide?: boolean;
  custom_css?: string | null;
  widget_layout?: ProfileWidget[];
  widget_themes?: WidgetTheme[];
  custom_profile_fields?: CustomProfileField[];
}

/** Nav item for the navigation widget (ProfileNav). */
export interface NavItem {
  id: string;
  label: string;
  type: "default" | "custom";
  icon?: string;
  pageKind?: "profile" | "followers" | "following" | "blog" | "gallery" | "link";
  url?: string;
}

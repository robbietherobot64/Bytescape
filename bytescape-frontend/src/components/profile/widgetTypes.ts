export type WidgetType =
  | 'profile_header'
  | 'navigation'
  | 'friends'
  | 'followers'
  | 'following'
  | 'music_player'
  | 'photo_gallery'
  | 'custom_links'
  | 'status'
  | 'interests'
  | 'posts'
  | 'stats'
  | 'wall';

/** Default grid size (w × h on the 20-col grid, rowHeight=10px) per widget
 *  type. Used when adding a widget so it appears at a sensible size instead
 *  of a generic huge block (user feedback 5.6). */
export const WIDGET_DEFAULT_SIZE: Record<WidgetType, { w: number; h: number }> = {
  profile_header: { w: 10, h: 20 },
  navigation: { w: 5, h: 30 },
  friends: { w: 5, h: 20 },
  followers: { w: 5, h: 20 },
  following: { w: 5, h: 20 },
  music_player: { w: 5, h: 12 },
  photo_gallery: { w: 5, h: 20 },
  custom_links: { w: 5, h: 12 },
  status: { w: 5, h: 8 },
  interests: { w: 5, h: 20 },
  posts: { w: 10, h: 30 },
  stats: { w: 10, h: 6 },
  wall: { w: 10, h: 20 },
};

import type {
  ApContentKind,
  BlueskyPost,
  FeedPage,
  GeneratorView,
  ThreadReply,
} from '../../types';

export interface GetTimelineParams { limit: number; cursor?: string | null }
export interface GetAuthorFeedParams { limit: number; cursor?: string | null }
export interface GetUnifiedFeedParams { tags: string[]; feedUris: string[]; limit: number; cursor: string | null }
export interface GetTimelineUnifiedParams {
  tags: string[];
  feedUris: string[];
  limit: number;
  cursor: string | null;
  vaultOffset: number;
  sourceFilter?: string | null;
  mediaFilter?: 'all' | 'images' | 'video' | 'short' | 'long' | 'articles' | null;
  /** Filter by content kind (v29) */
  kindFilter?: ApContentKind | null;
}
export interface GetGroupsFeedParams { limit: number; cursor?: string | null }
export interface GetForumsFeedParams { limit: number; cursor?: string | null }
export interface GetPostThreadParams { uri: string }
export interface FollowedHashtagParams { hashtag: string }
export interface VerifySyndicationsParams { itemId: string }

export interface FeedProvider {
  getTimeline(params: GetTimelineParams): Promise<[BlueskyPost[], string | null]>;
  getAuthorFeed(params: GetAuthorFeedParams): Promise<[BlueskyPost[], string | null]>;
  getUnifiedFeed(params: GetUnifiedFeedParams): Promise<[BlueskyPost[], string | null]>;
  getTimelineUnified(params: GetTimelineUnifiedParams): Promise<FeedPage>;
  listSavedFeeds(): Promise<GeneratorView[]>;
  listFollowedHashtags(): Promise<string[]>;
  addFollowedHashtag(params: FollowedHashtagParams): Promise<string[]>;
  removeFollowedHashtag(params: FollowedHashtagParams): Promise<string[]>;
  mastodonGetFollowedTags(): Promise<string[]>;
  getPostThread(params: GetPostThreadParams): Promise<ThreadReply[]>;
  verifySyndications(params: VerifySyndicationsParams): Promise<boolean>;
  getGroupsFeed(params: GetGroupsFeedParams): Promise<FeedPage>;
  getForumsFeed(params: GetForumsFeedParams): Promise<FeedPage>;
}

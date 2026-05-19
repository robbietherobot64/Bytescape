import type { BlueskyPost, FeedEntry, ProfileView } from '../../types';

export interface ResolveProfileParams { did: string }
export interface FetchRemoteActorParams { query: string }
export interface ListFollowsParams { actor: string }
export interface ListFollowersParams { actor: string }
export interface MastodonGetTimelineParams { limit?: number; maxId?: string | null }
export interface MastodonGetHashtagTimelineParams { hashtag: string; limit?: number }

export interface ProfileProvider {
  resolveProfile(params: ResolveProfileParams): Promise<ProfileView>;
  fetchRemoteActor(params: FetchRemoteActorParams): Promise<ProfileView>;
  listFollows(params: ListFollowsParams): Promise<ProfileView[]>;
  listFollowers(params: ListFollowersParams): Promise<ProfileView[]>;
  mastodonGetFollowing(): Promise<ProfileView[]>;
  listContacts(): Promise<ProfileView[]>;
  mastodonGetTimeline(params: MastodonGetTimelineParams): Promise<FeedEntry[]>;
  mastodonGetHashtagTimeline(params: MastodonGetHashtagTimelineParams): Promise<BlueskyPost[]>;
}

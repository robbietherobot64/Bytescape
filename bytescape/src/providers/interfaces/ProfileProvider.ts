import type { ProfileView } from '../../types';

export interface ResolveProfileParams { did: string }
export interface FetchRemoteActorParams { query: string }
export interface ListFollowsParams { actor: string }
export interface ListFollowersParams { actor: string }

export interface ProfileProvider {
  resolveProfile(params: ResolveProfileParams): Promise<ProfileView>;
  fetchRemoteActor(params: FetchRemoteActorParams): Promise<ProfileView>;
  listFollows(params: ListFollowsParams): Promise<ProfileView[]>;
  listFollowers(params: ListFollowersParams): Promise<ProfileView[]>;
  listContacts(): Promise<ProfileView[]>;
}

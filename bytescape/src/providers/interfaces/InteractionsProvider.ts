import type { LikeResult, RepostResult } from '../../types';

export interface LikePostParams { uri: string; cid: string }
export interface UnlikePostParams { likeUri: string }
export interface RepostPostParams { uri: string; cid: string }
export interface UnrepostPostParams { repostUri: string }

export interface InteractionsProvider {
  likePost(params: LikePostParams): Promise<LikeResult>;
  unlikePost(params: UnlikePostParams): Promise<boolean>;
  repostPost(params: RepostPostParams): Promise<RepostResult>;
  unrepostPost(params: UnrepostPostParams): Promise<boolean>;
}

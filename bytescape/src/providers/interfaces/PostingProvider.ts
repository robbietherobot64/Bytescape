import type { LinkCard, MentionSuggestion, PublishResult } from '../../types';

export interface PublishPostParams {
  content: string;
  audiences: string[];
  mediaBlobs?: string[];
  mediaMimes?: string[];
  title?: string | null;
  itemType?: string;
  replyTo?: string | null;
  linkCard?: LinkCard | null;
}
export interface SyndicateVaultItemParams { itemId: string; platforms: string[] }
export interface SearchMentionsParams { query: string }
export interface SearchHashtagsParams { prefix: string }
export interface UnfurlLinkParams { url: string }
export interface GetFileSizeParams { path: string }
export interface MastodonReplyParams { inReplyToId: string; text: string }
export interface ReplyToPostParams { parentUri: string; parentCid: string; text: string }

export interface PostingProvider {
  publishPostV2(params: PublishPostParams): Promise<PublishResult>;
  syndicateVaultItem(params: SyndicateVaultItemParams): Promise<string>;
  searchMentions(params: SearchMentionsParams): Promise<MentionSuggestion[]>;
  searchHashtagsAutocomplete(params: SearchHashtagsParams): Promise<string[]>;
  unfurlLink(params: UnfurlLinkParams): Promise<LinkCard>;
  getFileSize(params: GetFileSizeParams): Promise<number>;
  replyToPost(params: ReplyToPostParams): Promise<void>;
  mastodonReply(params: MastodonReplyParams): Promise<void>;
}

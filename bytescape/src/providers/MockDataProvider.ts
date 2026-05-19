import { vi } from 'vitest';
import type { DataProvider } from './DataProvider';
import type {
  AuthStatus,
  BlueskyPost,
  BytescapeItem,
  CollabDocMeta,
  CollabStateResponse,
  FeedEntry,
  FeedPage,
  GeneratorView,
  GuestbookEntry,
  IdentityInitResult,
  IdentityRecoveryFinalizeResult,
  IdentityRecoveryStartResult,
  IdentityRecoveryVerifyResult,
  LikeResult,
  LinkCard,
  LinkedAccount,
  MentionSuggestion,
  MigrationResult,
  MyPeerInfo,
  P2pConversation,
  ParseResult,
  PeerConnectResult,
  PeerFeedResponse,
  PeerInfo,
  ProfileLayout,
  ProfileView,
  PublishResult,
  RepostResult,
  Subscription,
  ThreadReply,
  VaultFile,
  VaultFileStats,
  VaultItemStats,
  VaultMessage,
  VaultMessageImportResult,
  P2pChatSendResult,
  BskyDmResult,
  ArchiveMessageImportResult,
  WillowMigrationResult,
} from '../types';
import type {
  GetTimelineParams,
  GetAuthorFeedParams,
  GetUnifiedFeedParams,
  GetTimelineUnifiedParams,
  GetGroupsFeedParams,
  GetForumsFeedParams,
  GetPostThreadParams,
  FollowedHashtagParams,
  VerifySyndicationsParams,
  LoginParams,
  StartBlueskyOauthParams,
  MastodonRegisterAppParams,
  MastodonCompleteAuthParams,
  UnlinkAccountParams,
  LinkThreadiverseAccountParams,
  ResolveProfileParams,
  FetchRemoteActorParams,
  ListFollowsParams,
  ListFollowersParams,
  MastodonGetTimelineParams,
  MastodonGetHashtagTimelineParams,
  ListVaultPostsPagedParams,
  VaultFileDataParams,
  VaultUploadFromPathsParams,
  VaultUploadFileParams,
  ExportVaultDataParams,
  ExportVaultDataResult,
  PublishPostParams,
  SyndicateVaultItemParams,
  SearchMentionsParams,
  SearchHashtagsParams,
  UnfurlLinkParams,
  GetFileSizeParams,
  ReplyToPostParams,
  MastodonReplyParams,
  LikePostParams,
  UnlikePostParams,
  RepostPostParams,
  UnrepostPostParams,
  MastodonInteractionParams,
  MastodonHashtagParams,
  GetMediaBlobParams,
  ResolveHlsVideoParams,
  CancelVideoResolveParams,
  ResolveBlobUrlsBatchParams,
  SendP2pChatMessageParams,
  GetOrCreateBskyConvoParams,
  SendMessageParams,
  SendBskyDmParams,
  BrowserCreateParams,
  BrowserNavigateParams,
  BrowserEvalParams,
  BrowserShowAtParams,
  BrowserLabelParams,
  BrowserSetBoundsParams,
  AddPeerParams,
  RemovePeerParams,
  CheckPeerConnectivityParams,
  RequestPeerFeedParams,
  DownloadPeerBlobParams,
  SaveProfileLayoutParams,
  SaveWidgetDataParams,
  AddGuestbookEntryParams,
  DeleteGuestbookEntryParams,
  SetLocalUsernameParams,
  IdentityInitRecoveryParams,
  IdentityStartRecoveryParams,
  IdentityVerifyRecoveryParams,
  ImportArchiveAutoParams,
  ImportArchiveMessagesParams,
  DebugZipContentsParams,
  JoinSyncDocParams,
  SyncDocResult,
  GetCollabStateParams,
  CreateCollabDocParams,
  ApplyCollabUpdateParams,
  SnapshotCollabToItemParams,
  VaultFileDeleteParams,
} from './DataProvider';
import type { RelaySyncStatus } from './DataProvider';

/**
 * MockDataProvider — Test double for DataProvider.
 *
 * Every method returns configurable mock data via vi.fn().
 * Tests can override return values per-method:
 *
 *   const mock = new MockDataProvider();
 *   mock._getTimeline.mockResolvedValue([mockPostItem]);
 *   render(<FeedScreen dataProvider={mock} />);
 *
 * Methods not explicitly configured return sensible empty defaults.
 */
export class MockDataProvider implements DataProvider {
  _getTimeline = vi.fn<(params: GetTimelineParams) => Promise<[BlueskyPost[], string | null]>>()
    .mockResolvedValue([[], null]);
  async getTimeline(params: GetTimelineParams) { return this._getTimeline(params); }

  _getAuthorFeed = vi.fn<(params: GetAuthorFeedParams) => Promise<[BlueskyPost[], string | null]>>()
    .mockResolvedValue([[], null]);
  async getAuthorFeed(params: GetAuthorFeedParams) { return this._getAuthorFeed(params); }

  _getUnifiedFeed = vi.fn<(params: GetUnifiedFeedParams) => Promise<[BlueskyPost[], string | null]>>()
    .mockResolvedValue([[], null]);
  async getUnifiedFeed(params: GetUnifiedFeedParams) { return this._getUnifiedFeed(params); }

  _getTimelineUnified = vi.fn<(params: GetTimelineUnifiedParams) => Promise<FeedPage>>()
    .mockResolvedValue({ items: [], cursor: null, has_more: false });
  async getTimelineUnified(params: GetTimelineUnifiedParams) { return this._getTimelineUnified(params); }

  _listSavedFeeds = vi.fn<() => Promise<GeneratorView[]>>().mockResolvedValue([]);
  async listSavedFeeds() { return this._listSavedFeeds(); }

  _listFollowedHashtags = vi.fn<() => Promise<string[]>>().mockResolvedValue([]);
  async listFollowedHashtags() { return this._listFollowedHashtags(); }

  _addFollowedHashtag = vi.fn<(params: FollowedHashtagParams) => Promise<string[]>>().mockResolvedValue([]);
  async addFollowedHashtag(params: FollowedHashtagParams) { return this._addFollowedHashtag(params); }

  _removeFollowedHashtag = vi.fn<(params: FollowedHashtagParams) => Promise<string[]>>().mockResolvedValue([]);
  async removeFollowedHashtag(params: FollowedHashtagParams) { return this._removeFollowedHashtag(params); }

  _mastodonGetFollowedTags = vi.fn<() => Promise<string[]>>().mockResolvedValue([]);
  async mastodonGetFollowedTags() { return this._mastodonGetFollowedTags(); }

  _getPostThread = vi.fn<(params: GetPostThreadParams) => Promise<ThreadReply[]>>().mockResolvedValue([]);
  async getPostThread(params: GetPostThreadParams) { return this._getPostThread(params); }

  _verifySyndications = vi.fn<(params: VerifySyndicationsParams) => Promise<boolean>>().mockResolvedValue(true);
  async verifySyndications(params: VerifySyndicationsParams) { return this._verifySyndications(params); }

  _getGroupsFeed = vi.fn<(params: GetGroupsFeedParams) => Promise<FeedPage>>()
    .mockResolvedValue({ items: [], cursor: null, has_more: false });
  async getGroupsFeed(params: GetGroupsFeedParams) { return this._getGroupsFeed(params); }

  _getForumsFeed = vi.fn<(params: GetForumsFeedParams) => Promise<FeedPage>>()
    .mockResolvedValue({ items: [], cursor: null, has_more: false });
  async getForumsFeed(params: GetForumsFeedParams) { return this._getForumsFeed(params); }

  // ─── Auth ──────────────────────────────────────────────────────────

  _checkAuthStatus = vi.fn<() => Promise<AuthStatus | null>>().mockResolvedValue(null);
  async checkAuthStatus() { return this._checkAuthStatus(); }

  _login = vi.fn<(params: LoginParams) => Promise<AuthStatus>>()
    .mockRejectedValue(new Error('Mock login not configured'));
  async login(params: LoginParams) { return this._login(params); }

  _logout = vi.fn<() => Promise<void>>().mockResolvedValue();
  async logout() { return this._logout(); }

  _startBlueskyOauth = vi.fn<(params: StartBlueskyOauthParams) => Promise<string>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async startBlueskyOauth(params: StartBlueskyOauthParams) { return this._startBlueskyOauth(params); }

  _cancelBlueskyOauth = vi.fn<() => Promise<void>>().mockResolvedValue();
  async cancelBlueskyOauth() { return this._cancelBlueskyOauth(); }

  _logoutBluesky = vi.fn<() => Promise<void>>().mockResolvedValue();
  async logoutBluesky() { return this._logoutBluesky(); }

  _mastodonRegisterApp = vi.fn<(params: MastodonRegisterAppParams) => Promise<string>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async mastodonRegisterApp(params: MastodonRegisterAppParams) { return this._mastodonRegisterApp(params); }

  _mastodonCompleteAuth = vi.fn<(params: MastodonCompleteAuthParams) => Promise<AuthStatus>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async mastodonCompleteAuth(params: MastodonCompleteAuthParams) { return this._mastodonCompleteAuth(params); }

  _mastodonGetSession = vi.fn<() => Promise<{ username: string; instance: string } | null>>().mockResolvedValue(null);
  async mastodonGetSession() { return this._mastodonGetSession(); }

  _mastodonDisconnect = vi.fn<() => Promise<void>>().mockResolvedValue();
  async mastodonDisconnect() { return this._mastodonDisconnect(); }

  _listLinkedAccounts = vi.fn<() => Promise<LinkedAccount[]>>().mockResolvedValue([]);
  async listLinkedAccounts() { return this._listLinkedAccounts(); }

  _unlinkAccount = vi.fn<(params: UnlinkAccountParams) => Promise<void>>().mockResolvedValue();
  async unlinkAccount(params: UnlinkAccountParams) { return this._unlinkAccount(params); }

  _linkThreadiverseAccount = vi.fn<(params: LinkThreadiverseAccountParams) => Promise<void>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async linkThreadiverseAccount(params: LinkThreadiverseAccountParams) { return this._linkThreadiverseAccount(params); }

  _deleteAccount = vi.fn<() => Promise<void>>().mockResolvedValue();
  async deleteAccount() { return this._deleteAccount(); }

  // ─── Profile ───────────────────────────────────────────────────────

  _resolveProfile = vi.fn<(params: ResolveProfileParams) => Promise<ProfileView>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async resolveProfile(params: ResolveProfileParams) { return this._resolveProfile(params); }

  _fetchRemoteActor = vi.fn<(params: FetchRemoteActorParams) => Promise<ProfileView>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async fetchRemoteActor(params: FetchRemoteActorParams) { return this._fetchRemoteActor(params); }

  _listFollows = vi.fn<(params: ListFollowsParams) => Promise<ProfileView[]>>().mockResolvedValue([]);
  async listFollows(params: ListFollowsParams) { return this._listFollows(params); }

  _listFollowers = vi.fn<(params: ListFollowersParams) => Promise<ProfileView[]>>().mockResolvedValue([]);
  async listFollowers(params: ListFollowersParams) { return this._listFollowers(params); }

  _mastodonGetFollowing = vi.fn<() => Promise<ProfileView[]>>().mockResolvedValue([]);
  async mastodonGetFollowing() { return this._mastodonGetFollowing(); }

  _listContacts = vi.fn<() => Promise<ProfileView[]>>().mockResolvedValue([]);
  async listContacts() { return this._listContacts(); }

  _mastodonGetTimeline = vi.fn<(params: MastodonGetTimelineParams) => Promise<FeedEntry[]>>().mockResolvedValue([]);
  async mastodonGetTimeline(params: MastodonGetTimelineParams) { return this._mastodonGetTimeline(params); }

  _mastodonGetHashtagTimeline = vi.fn<(params: MastodonGetHashtagTimelineParams) => Promise<BlueskyPost[]>>().mockResolvedValue([]);
  async mastodonGetHashtagTimeline(params: MastodonGetHashtagTimelineParams) { return this._mastodonGetHashtagTimeline(params); }

  // ─── Vault ─────────────────────────────────────────────────────────

  _listVaultPostsPaged = vi.fn<(params: ListVaultPostsPagedParams) => Promise<{ items: BytescapeItem[]; total: number }>>()
    .mockResolvedValue({ items: [], total: 0 });
  async listVaultPostsPaged(params: ListVaultPostsPagedParams) { return this._listVaultPostsPaged(params); }

  _listVaultSources = vi.fn<() => Promise<string[]>>().mockResolvedValue([]);
  async listVaultSources() { return this._listVaultSources(); }

  _vaultListFiles = vi.fn<() => Promise<VaultFile[]>>().mockResolvedValue([]);
  async vaultListFiles() { return this._vaultListFiles(); }

  _vaultGetStats = vi.fn<() => Promise<VaultFileStats>>().mockResolvedValue({ total_files: 0, total_size: 0, by_kind: {}, by_source: {} });
  async vaultGetStats() { return this._vaultGetStats(); }

  _getVaultStats = vi.fn<() => Promise<VaultItemStats>>().mockResolvedValue({ total: 0, by_source: {}, by_type: {} } as VaultItemStats);
  async getVaultStats() { return this._getVaultStats(); }

  _vaultGetFileData = vi.fn<(params: VaultFileDataParams) => Promise<number[]>>().mockResolvedValue([]);
  async vaultGetFileData(params: VaultFileDataParams) { return this._vaultGetFileData(params); }

  _vaultGetThumbnail = vi.fn<(params: VaultFileDataParams) => Promise<number[]>>().mockResolvedValue([]);
  async vaultGetThumbnail(params: VaultFileDataParams) { return this._vaultGetThumbnail(params); }

  _vaultUploadFilesFromPaths = vi.fn<(params: VaultUploadFromPathsParams) => Promise<VaultFile[]>>().mockResolvedValue([]);
  async vaultUploadFilesFromPaths(params: VaultUploadFromPathsParams) { return this._vaultUploadFilesFromPaths(params); }

  _vaultUploadFile = vi.fn<(params: VaultUploadFileParams) => Promise<VaultFile>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async vaultUploadFile(params: VaultUploadFileParams) { return this._vaultUploadFile(params); }

  _vaultDeleteFile = vi.fn<(params: VaultFileDeleteParams) => Promise<void>>().mockResolvedValue();
  async vaultDeleteFile(params: VaultFileDeleteParams) { return this._vaultDeleteFile(params); }

  _vaultDeduplicateFiles = vi.fn<() => Promise<number>>().mockResolvedValue(0);
  async vaultDeduplicateFiles() { return this._vaultDeduplicateFiles(); }

  _countArchivePosts = vi.fn<() => Promise<number>>().mockResolvedValue(0);
  async countArchivePosts() { return this._countArchivePosts(); }

  _exportVaultData = vi.fn<(params: ExportVaultDataParams) => Promise<ExportVaultDataResult>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async exportVaultData(params: ExportVaultDataParams) { return this._exportVaultData(params); }

  // ─── Posting ───────────────────────────────────────────────────────

  _publishPostV2 = vi.fn<(params: PublishPostParams) => Promise<PublishResult>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async publishPostV2(params: PublishPostParams) { return this._publishPostV2(params); }

  _syndicateVaultItem = vi.fn<(params: SyndicateVaultItemParams) => Promise<string>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async syndicateVaultItem(params: SyndicateVaultItemParams) { return this._syndicateVaultItem(params); }

  _searchMentions = vi.fn<(params: SearchMentionsParams) => Promise<MentionSuggestion[]>>().mockResolvedValue([]);
  async searchMentions(params: SearchMentionsParams) { return this._searchMentions(params); }

  _searchHashtagsAutocomplete = vi.fn<(params: SearchHashtagsParams) => Promise<string[]>>().mockResolvedValue([]);
  async searchHashtagsAutocomplete(params: SearchHashtagsParams) { return this._searchHashtagsAutocomplete(params); }

  _unfurlLink = vi.fn<(params: UnfurlLinkParams) => Promise<LinkCard>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async unfurlLink(params: UnfurlLinkParams) { return this._unfurlLink(params); }

  _getFileSize = vi.fn<(params: GetFileSizeParams) => Promise<number>>().mockResolvedValue(0);
  async getFileSize(params: GetFileSizeParams) { return this._getFileSize(params); }

  _replyToPost = vi.fn<(params: ReplyToPostParams) => Promise<void>>().mockResolvedValue();
  async replyToPost(params: ReplyToPostParams) { return this._replyToPost(params); }

  _mastodonReply = vi.fn<(params: MastodonReplyParams) => Promise<void>>().mockResolvedValue();
  async mastodonReply(params: MastodonReplyParams) { return this._mastodonReply(params); }

  // ─── Interactions ──────────────────────────────────────────────────

  _likePost = vi.fn<(params: LikePostParams) => Promise<LikeResult>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async likePost(params: LikePostParams) { return this._likePost(params); }

  _unlikePost = vi.fn<(params: UnlikePostParams) => Promise<boolean>>().mockResolvedValue(true);
  async unlikePost(params: UnlikePostParams) { return this._unlikePost(params); }

  _repostPost = vi.fn<(params: RepostPostParams) => Promise<RepostResult>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async repostPost(params: RepostPostParams) { return this._repostPost(params); }

  _unrepostPost = vi.fn<(params: UnrepostPostParams) => Promise<boolean>>().mockResolvedValue(true);
  async unrepostPost(params: UnrepostPostParams) { return this._unrepostPost(params); }

  _mastodonFavourite = vi.fn<(params: MastodonInteractionParams) => Promise<void>>().mockResolvedValue();
  async mastodonFavourite(params: MastodonInteractionParams) { return this._mastodonFavourite(params); }

  _mastodonUnfavourite = vi.fn<(params: MastodonInteractionParams) => Promise<void>>().mockResolvedValue();
  async mastodonUnfavourite(params: MastodonInteractionParams) { return this._mastodonUnfavourite(params); }

  _mastodonReblog = vi.fn<(params: MastodonInteractionParams) => Promise<void>>().mockResolvedValue();
  async mastodonReblog(params: MastodonInteractionParams) { return this._mastodonReblog(params); }

  _mastodonUnreblog = vi.fn<(params: MastodonInteractionParams) => Promise<void>>().mockResolvedValue();
  async mastodonUnreblog(params: MastodonInteractionParams) { return this._mastodonUnreblog(params); }

  _mastodonFollowHashtag = vi.fn<(params: MastodonHashtagParams) => Promise<void>>().mockResolvedValue();
  async mastodonFollowHashtag(params: MastodonHashtagParams) { return this._mastodonFollowHashtag(params); }

  _mastodonUnfollowHashtag = vi.fn<(params: MastodonHashtagParams) => Promise<void>>().mockResolvedValue();
  async mastodonUnfollowHashtag(params: MastodonHashtagParams) { return this._mastodonUnfollowHashtag(params); }

  // ─── Media ─────────────────────────────────────────────────────────

  _getMediaBlob = vi.fn<(params: GetMediaBlobParams) => Promise<string>>().mockResolvedValue('');
  async getMediaBlob(params: GetMediaBlobParams) { return this._getMediaBlob(params); }

  _getMediaServerPort = vi.fn<() => Promise<number>>().mockResolvedValue(0);
  async getMediaServerPort() { return this._getMediaServerPort(); }

  _resolveHlsVideo = vi.fn<(params: ResolveHlsVideoParams) => Promise<string>>().mockResolvedValue('');
  async resolveHlsVideo(params: ResolveHlsVideoParams) { return this._resolveHlsVideo(params); }

  _cancelVideoResolve = vi.fn<(params: CancelVideoResolveParams) => Promise<void>>().mockResolvedValue();
  async cancelVideoResolve(params: CancelVideoResolveParams) { return this._cancelVideoResolve(params); }

  _resolveBlobUrlsBatch = vi.fn<(params: ResolveBlobUrlsBatchParams) => Promise<Record<string, string>>>()
    .mockResolvedValue({});
  async resolveBlobUrlsBatch(params: ResolveBlobUrlsBatchParams) { return this._resolveBlobUrlsBatch(params); }

  // ─── Chat ──────────────────────────────────────────────────────────

  _listVaultMessages = vi.fn<() => Promise<VaultMessage[]>>().mockResolvedValue([]);
  async listVaultMessages() { return this._listVaultMessages(); }

  _importVaultMessages = vi.fn<() => Promise<VaultMessageImportResult>>()
    .mockResolvedValue({ count: 0 });
  async importVaultMessages() { return this._importVaultMessages(); }

  _listP2pConversations = vi.fn<() => Promise<P2pConversation[]>>().mockResolvedValue([]);
  async listP2pConversations() { return this._listP2pConversations(); }

  _sendP2pChatMessage = vi.fn<(params: SendP2pChatMessageParams) => Promise<P2pChatSendResult>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async sendP2pChatMessage(params: SendP2pChatMessageParams) { return this._sendP2pChatMessage(params); }

  _getOrCreateBskyConvo = vi.fn<(params: GetOrCreateBskyConvoParams) => Promise<string>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async getOrCreateBskyConvo(params: GetOrCreateBskyConvoParams) { return this._getOrCreateBskyConvo(params); }

  _sendMessage = vi.fn<(params: SendMessageParams) => Promise<void>>().mockResolvedValue();
  async sendMessage(params: SendMessageParams) { return this._sendMessage(params); }

  _sendBskyDm = vi.fn<(params: SendBskyDmParams) => Promise<BskyDmResult>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async sendBskyDm(params: SendBskyDmParams) { return this._sendBskyDm(params); }

  // ─── Browser ───────────────────────────────────────────────────────

  _browserCreate = vi.fn<(params: BrowserCreateParams) => Promise<void>>().mockResolvedValue();
  async browserCreate(params: BrowserCreateParams) { return this._browserCreate(params); }

  _browserNavigate = vi.fn<(params: BrowserNavigateParams) => Promise<void>>().mockResolvedValue();
  async browserNavigate(params: BrowserNavigateParams) { return this._browserNavigate(params); }

  _browserEval = vi.fn<(params: BrowserEvalParams) => Promise<void>>().mockResolvedValue();
  async browserEval(params: BrowserEvalParams) { return this._browserEval(params); }

  _browserShowAt = vi.fn<(params: BrowserShowAtParams) => Promise<void>>().mockResolvedValue();
  async browserShowAt(params: BrowserShowAtParams) { return this._browserShowAt(params); }

  _browserHide = vi.fn<(params: BrowserLabelParams) => Promise<void>>().mockResolvedValue();
  async browserHide(params: BrowserLabelParams) { return this._browserHide(params); }

  _browserClose = vi.fn<(params: BrowserLabelParams) => Promise<void>>().mockResolvedValue();
  async browserClose(params: BrowserLabelParams) { return this._browserClose(params); }

  _browserSetBounds = vi.fn<(params: BrowserSetBoundsParams) => Promise<void>>().mockResolvedValue();
  async browserSetBounds(params: BrowserSetBoundsParams) { return this._browserSetBounds(params); }

  // ─── Peer ──────────────────────────────────────────────────────────

  _setupIrohNode = vi.fn<() => Promise<string>>().mockResolvedValue('mock-node-id');
  async setupIrohNode() { return this._setupIrohNode(); }

  _listPeers = vi.fn<() => Promise<PeerInfo[]>>().mockResolvedValue([]);
  async listPeers() { return this._listPeers(); }

  _getMyPeerInfo = vi.fn<() => Promise<MyPeerInfo>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async getMyPeerInfo() { return this._getMyPeerInfo(); }

  _addPeer = vi.fn<(params: AddPeerParams) => Promise<PeerInfo>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async addPeer(params: AddPeerParams) { return this._addPeer(params); }

  _removePeer = vi.fn<(params: RemovePeerParams) => Promise<void>>().mockResolvedValue();
  async removePeer(params: RemovePeerParams) { return this._removePeer(params); }

  _checkPeerConnectivity = vi.fn<(params: CheckPeerConnectivityParams) => Promise<PeerConnectResult>>()
    .mockResolvedValue({ online: false, profile: null } as PeerConnectResult);
  async checkPeerConnectivity(params: CheckPeerConnectivityParams) { return this._checkPeerConnectivity(params); }

  _requestPeerFeed = vi.fn<(params: RequestPeerFeedParams) => Promise<PeerFeedResponse>>()
    .mockResolvedValue({ items: [], cursor: null, profile: {} as PeerFeedResponse['profile'], total_count: 0 } as PeerFeedResponse);
  async requestPeerFeed(params: RequestPeerFeedParams) { return this._requestPeerFeed(params); }

  _downloadPeerBlob = vi.fn<(params: DownloadPeerBlobParams) => Promise<boolean>>().mockResolvedValue(false);
  async downloadPeerBlob(params: DownloadPeerBlobParams) { return this._downloadPeerBlob(params); }

  // ─── Widget ────────────────────────────────────────────────────────

  _getProfileLayout = vi.fn<() => Promise<ProfileLayout | null>>().mockResolvedValue(null);
  async getProfileLayout() { return this._getProfileLayout(); }

  _saveProfileLayout = vi.fn<(params: SaveProfileLayoutParams) => Promise<void>>().mockResolvedValue();
  async saveProfileLayout(params: SaveProfileLayoutParams) { return this._saveProfileLayout(params); }

  _deleteProfileLayout = vi.fn<() => Promise<void>>().mockResolvedValue();
  async deleteProfileLayout() { return this._deleteProfileLayout(); }

  _getWidgetData = vi.fn<() => Promise<string | null>>().mockResolvedValue(null);
  async getWidgetData() { return this._getWidgetData(); }

  _saveWidgetData = vi.fn<(params: SaveWidgetDataParams) => Promise<void>>().mockResolvedValue();
  async saveWidgetData(params: SaveWidgetDataParams) { return this._saveWidgetData(params); }

  _listGuestbookEntries = vi.fn<() => Promise<GuestbookEntry[]>>().mockResolvedValue([]);
  async listGuestbookEntries() { return this._listGuestbookEntries(); }

  _addGuestbookEntry = vi.fn<(params: AddGuestbookEntryParams) => Promise<GuestbookEntry>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async addGuestbookEntry(params: AddGuestbookEntryParams) { return this._addGuestbookEntry(params); }

  _deleteGuestbookEntry = vi.fn<(params: DeleteGuestbookEntryParams) => Promise<void>>().mockResolvedValue();
  async deleteGuestbookEntry(params: DeleteGuestbookEntryParams) { return this._deleteGuestbookEntry(params); }

  // ─── Identity ──────────────────────────────────────────────────────

  _setLocalUsername = vi.fn<(params: SetLocalUsernameParams) => Promise<AuthStatus>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async setLocalUsername(params: SetLocalUsernameParams) { return this._setLocalUsername(params); }

  _createLocalIdentity = vi.fn<() => Promise<AuthStatus>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async createLocalIdentity() { return this._createLocalIdentity(); }

  _identityInitFullRecovery = vi.fn<(params: IdentityInitRecoveryParams) => Promise<IdentityInitResult>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async identityInitFullRecovery(params: IdentityInitRecoveryParams) { return this._identityInitFullRecovery(params); }

  _identityStartRecovery = vi.fn<(params: IdentityStartRecoveryParams) => Promise<IdentityRecoveryStartResult>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async identityStartRecovery(params: IdentityStartRecoveryParams) { return this._identityStartRecovery(params); }

  _identityVerifyRecovery = vi.fn<(params: IdentityVerifyRecoveryParams) => Promise<IdentityRecoveryVerifyResult>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async identityVerifyRecovery(params: IdentityVerifyRecoveryParams) { return this._identityVerifyRecovery(params); }

  _identityFinalizeRecovery = vi.fn<() => Promise<IdentityRecoveryFinalizeResult>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async identityFinalizeRecovery() { return this._identityFinalizeRecovery(); }

  // ─── Import ────────────────────────────────────────────────────────

  _importBlueskyPosts = vi.fn<() => Promise<number>>().mockResolvedValue(0);
  async importBlueskyPosts() { return this._importBlueskyPosts(); }

  _importArchiveAuto = vi.fn<(params: ImportArchiveAutoParams) => Promise<ParseResult>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async importArchiveAuto(params: ImportArchiveAutoParams) { return this._importArchiveAuto(params); }

  _commitMemories = vi.fn<() => Promise<number>>().mockResolvedValue(0);
  async commitMemories() { return this._commitMemories(); }

  _importArchiveMessages = vi.fn<(params: ImportArchiveMessagesParams) => Promise<ArchiveMessageImportResult>>()
    .mockResolvedValue({ count: 0 });
  async importArchiveMessages(params: ImportArchiveMessagesParams) { return this._importArchiveMessages(params); }

  _debugZipContents = vi.fn<(params: DebugZipContentsParams) => Promise<string[]>>().mockResolvedValue([]);
  async debugZipContents(params: DebugZipContentsParams) { return this._debugZipContents(params); }

  // ─── Sync ──────────────────────────────────────────────────────────

  _createSyncDoc = vi.fn<() => Promise<SyncDocResult>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async createSyncDoc() { return this._createSyncDoc(); }

  _joinSyncDoc = vi.fn<(params: JoinSyncDocParams) => Promise<string>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async joinSyncDoc(params: JoinSyncDocParams) { return this._joinSyncDoc(params); }

  _migrateWillowPaths = vi.fn<() => Promise<WillowMigrationResult>>()
    .mockResolvedValue({ scanned: 0, migrated: 0 });
  async migrateWillowPaths() { return this._migrateWillowPaths(); }

  // ─── Collab ────────────────────────────────────────────────────────

  _getCollabState = vi.fn<(params: GetCollabStateParams) => Promise<CollabStateResponse>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async getCollabState(params: GetCollabStateParams) { return this._getCollabState(params); }

  _createCollabDoc = vi.fn<(params: CreateCollabDocParams) => Promise<CollabDocMeta>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async createCollabDoc(params: CreateCollabDocParams) { return this._createCollabDoc(params); }

  _applyCollabUpdate = vi.fn<(params: ApplyCollabUpdateParams) => Promise<void>>().mockResolvedValue();
  async applyCollabUpdate(params: ApplyCollabUpdateParams) { return this._applyCollabUpdate(params); }

  _snapshotCollabToItem = vi.fn<(params: SnapshotCollabToItemParams) => Promise<string>>()
    .mockRejectedValue(new Error('Not implemented in mock'));
  async snapshotCollabToItem(params: SnapshotCollabToItemParams) { return this._snapshotCollabToItem(params); }

  // ─── Relay ─────────────────────────────────────────────────────────

  _relaySyncStatus = vi.fn<() => Promise<RelaySyncStatus>>()
    .mockResolvedValue({ status: 'offline' });
  async relaySyncStatus() { return this._relaySyncStatus(); }

  // ─── Subscriptions & Migration (v29) ───────────────────────────────

  _addSubscription = vi.fn<(address: string, label?: string | null) => Promise<Subscription>>()
    .mockResolvedValue({
      id: 'mock-sub-1',
      address: '@test@mastodon.social',
      resolved_url: 'https://mastodon.social/users/test',
      protocol: 'activitypub',
      label: null,
      ap_kind: 'Microblog',
      subscribed_at: Date.now() / 1000,
      last_fetched_at: 0,
      last_cursor: null,
      active: true,
    });
  async addSubscription(address: string, label?: string | null) { return this._addSubscription(address, label); }

  _removeSubscription = vi.fn<(id: string) => Promise<void>>().mockResolvedValue();
  async removeSubscription(id: string) { return this._removeSubscription(id); }

  _listSubscriptions = vi.fn<() => Promise<Subscription[]>>().mockResolvedValue([]);
  async listSubscriptions() { return this._listSubscriptions(); }

  _refreshSubscription = vi.fn<(id: string) => Promise<Subscription>>()
    .mockResolvedValue({
      id: 'mock-sub-1',
      address: '@test@mastodon.social',
      resolved_url: 'https://mastodon.social/users/test',
      protocol: 'activitypub',
      label: null,
      ap_kind: 'Microblog',
      subscribed_at: Date.now() / 1000,
      last_fetched_at: Date.now() / 1000,
      last_cursor: null,
      active: true,
    });
  async refreshSubscription(id: string) { return this._refreshSubscription(id); }

  _migrateFromPlatform = vi.fn<(platform: string, instance: string, authToken?: string | null) => Promise<MigrationResult>>()
    .mockResolvedValue({
      posts_imported: 0,
      follows_migrated: 0,
      subscriptions_created: 0,
      identity_linked: false,
      imported_identities: [],
    });
  async migrateFromPlatform(platform: string, instance: string, authToken?: string | null) { return this._migrateFromPlatform(platform, instance, authToken); }
}

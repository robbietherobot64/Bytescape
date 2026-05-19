/**
 * DataProvider — The universal data access interface for Bytescape.
 *
 * Every data operation the UI needs goes through this interface.
 * Implementations:
 *   - TauriDataProvider  (desktop — uses invoke())
 *   - RestDataProvider   (web    — uses fetch() against bytescape.social REST API)
 *   - WasmProvider       (portal — uses WASM-compiled subset)
 *
 * HOW IT WORKS:
 *   1. UI components obtain a DataProvider via DataProviderContext (React context).
 *   2. Components call typed async methods (e.g. getTimeline, publishPostV2).
 *   3. The active implementation (TauriDataProvider on desktop) translates each
 *      call to the appropriate backend transport (Tauri invoke, fetch, WASM).
 *   4. Parameters are typed objects; return types from types/index.ts.
 *   5. Errors propagate as rejected Promises — callers use try/catch.
 *
 * This barrel combines 15 domain-specific sub-interfaces.
 * Each sub-interface lives in providers/interfaces/.
 *
 * RELATED FILES:
 *   - providers/TauriDataProvider.ts   — Desktop implementation (Tauri invoke)
 *   - providers/DataProviderContext.tsx — React context that supplies the provider
 *   - providers/interfaces/*           — Domain-specific sub-interfaces
 *   - types/index.ts                   — Shared TS interfaces mirroring Rust structs
 */

import type { FeedProvider } from './interfaces/FeedProvider';
import type { AuthProvider } from './interfaces/AuthProvider';
import type { ProfileProvider } from './interfaces/ProfileProvider';
import type { VaultProvider } from './interfaces/VaultProvider';
import type { PostingProvider } from './interfaces/PostingProvider';
import type { InteractionsProvider } from './interfaces/InteractionsProvider';
import type { MediaProvider } from './interfaces/MediaProvider';
import type { ChatProvider } from './interfaces/ChatProvider';
import type { BrowserProvider } from './interfaces/BrowserProvider';
import type { PeerProvider } from './interfaces/PeerProvider';
import type { IdentityProvider } from './interfaces/IdentityProvider';
import type { ImportProvider } from './interfaces/ImportProvider';
import type { SyncProvider } from './interfaces/SyncProvider';
import type { CollabProvider } from './interfaces/CollabProvider';
import type { WidgetProvider } from './interfaces/WidgetProvider';
import type { RelayProvider } from './interfaces/RelayProvider';
import type { SubscriptionProvider } from './interfaces/SubscriptionProvider';

export interface DataProvider extends
  FeedProvider,
  AuthProvider,
  ProfileProvider,
  VaultProvider,
  PostingProvider,
  InteractionsProvider,
  MediaProvider,
  ChatProvider,
  BrowserProvider,
  PeerProvider,
  IdentityProvider,
  ImportProvider,
  SyncProvider,
  CollabProvider,
  WidgetProvider,
  RelayProvider,
  SubscriptionProvider {}

// Re-export all parameter types from sub-interfaces for backward compatibility
export type {
  GetTimelineParams,
  GetAuthorFeedParams,
  GetUnifiedFeedParams,
  GetTimelineUnifiedParams,
  GetGroupsFeedParams,
  GetForumsFeedParams,
  GetPostThreadParams,
  FollowedHashtagParams,
  VerifySyndicationsParams,
} from './interfaces/FeedProvider';

export type {
  LoginParams,
  StartBlueskyOauthParams,
  MastodonRegisterAppParams,
  MastodonCompleteAuthParams,
  UnlinkAccountParams,
  LinkThreadiverseAccountParams,
} from './interfaces/AuthProvider';

export type {
  ResolveProfileParams,
  FetchRemoteActorParams,
  ListFollowsParams,
  ListFollowersParams,
  MastodonGetTimelineParams,
  MastodonGetHashtagTimelineParams,
} from './interfaces/ProfileProvider';

export type {
  ListVaultPostsPagedParams,
  VaultFileDataParams,
  VaultUploadFromPathsParams,
  VaultUploadFileParams,
  ExportVaultDataParams,
  ExportVaultDataResult,
  VaultFileDeleteParams,
  PagedVaultResult,
} from './interfaces/VaultProvider';

export type {
  PublishPostParams,
  SyndicateVaultItemParams,
  SearchMentionsParams,
  SearchHashtagsParams,
  UnfurlLinkParams,
  GetFileSizeParams,
  MastodonReplyParams,
  ReplyToPostParams,
} from './interfaces/PostingProvider';

export type {
  LikePostParams,
  UnlikePostParams,
  RepostPostParams,
  UnrepostPostParams,
  MastodonInteractionParams,
  MastodonHashtagParams,
} from './interfaces/InteractionsProvider';

export type {
  GetMediaBlobParams,
  ResolveHlsVideoParams,
  CancelVideoResolveParams,
  ResolveBlobUrlsBatchParams,
} from './interfaces/MediaProvider';

export type {
  SendP2pChatMessageParams,
  GetOrCreateBskyConvoParams,
  SendMessageParams,
  SendBskyDmParams,
} from './interfaces/ChatProvider';

export type {
  BrowserCreateParams,
  BrowserNavigateParams,
  BrowserEvalParams,
  BrowserShowAtParams,
  BrowserLabelParams,
  BrowserSetBoundsParams,
} from './interfaces/BrowserProvider';

export type {
  AddPeerParams,
  RemovePeerParams,
  CheckPeerConnectivityParams,
  RequestPeerFeedParams,
  DownloadPeerBlobParams,
} from './interfaces/PeerProvider';

export type {
  SetLocalUsernameParams,
  IdentityInitRecoveryParams,
  IdentityStartRecoveryParams,
  IdentityVerifyRecoveryParams,
} from './interfaces/IdentityProvider';

export type {
  ImportArchiveAutoParams,
  ImportArchiveMessagesParams,
  DebugZipContentsParams,
} from './interfaces/ImportProvider';

export type {
  JoinSyncDocParams,
  SyncDocResult,
} from './interfaces/SyncProvider';

export type {
  GetCollabStateParams,
  CreateCollabDocParams,
  ApplyCollabUpdateParams,
  SnapshotCollabToItemParams,
} from './interfaces/CollabProvider';

export type {
  SaveProfileLayoutParams,
  SaveWidgetDataParams,
  AddGuestbookEntryParams,
  DeleteGuestbookEntryParams,
} from './interfaces/WidgetProvider';

export type {
  RelayStatus,
  RelaySyncStatus,
} from './interfaces/RelayProvider';

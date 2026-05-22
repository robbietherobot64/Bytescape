const API = 'http://localhost:8080';

function token() { try { return localStorage.getItem('bytescape_token') } catch { return null } }

function authFromToken(): any {
  try {
    const t = token(); if (!t) return null;
    const p = JSON.parse(atob(t.split('.')[1]));
    return { handle: p.username, did: `did:web:${p.username}.bytescape.social`, source: 'local', local_username: p.username, identity_ready: true, web_did: `did:web:${p.username}.bytescape.social` };
  } catch { return null }
}

/** Creates a RestDataProvider that hits the server for live methods
 *  and falls back to Tauri IPC (or returns sensible defaults) for everything else. */
export function createRestProvider() {
  const api = {
    fetch: async <T>(path: string, opts?: RequestInit): Promise<T> => {
      const h: Record<string, string> = {};
      const t = token(); if (t) h['Authorization'] = `Bearer ${t}`;
      if (opts?.method !== 'GET' && opts?.method !== 'DELETE') h['Content-Type'] = 'application/json';
      const res = await fetch(`${API}${path}`, { ...opts, headers: { ...h, ...(opts?.headers as any || {}) } });
      if (!res.ok) throw new Error(await res.text());
      return res.json();
    },
  };

  // We return a proxy that intercepts DataProvider method calls.
  return new Proxy({} as any, {
    get(_target, prop: string) {
      // Auth — live against server
      if (prop === 'checkAuthStatus') return () => authFromToken();
      if (prop === 'login') return (p: any) =>
        api.fetch<{ token: string }>('/api/auth/login', { method: 'POST', body: JSON.stringify({ email: p.identifier, password: p.password }) })
          .then(r => { localStorage.setItem('bytescape_token', r.token); return authFromToken() });
      if (prop === 'logout') return () => { localStorage.removeItem('bytescape_token') };
      if (prop === 'deleteAccount') return () => { localStorage.removeItem('bytescape_token') };
      if (prop === 'setupIrohNode') return () => '';
      if (prop === 'createLocalIdentity') return () => authFromToken();

      // Vault — stubs
      if (prop === 'getVaultFileStats' || prop === 'vaultGetStats') return () => ({ total_files: 0, total_size: 0, by_kind: {}, by_source: {}, total: 0, media_count: 0 });
      if (prop === 'listVaultSources') return () => [];
      if (prop === 'countArchivePosts') return () => 0;
      if (prop === 'vaultListFiles') return () => [];
      if (prop === 'getMediaProvenance') return () => null;
      if (prop === 'exportVaultData') return () => { throw Error('Not available') };
      if (prop === 'importBlueskyPosts') return () => 0;
      if (prop === 'importMastodonPosts') return () => 0;
      if (prop === 'migrateWillowPaths') return () => ({ scanned: 0, migrated: 0 });
      if (prop === 'importFacebookZip') return () => { throw Error('Not available') };
      if (prop === 'importInstagramZip') return () => { throw Error('Not available') };
      if (prop === 'unfurlLink') return () => ({ url: '' });
      if (prop === 'migrateFromPlatform') return () => ({ posts_imported: 0, follows_migrated: 0, subscriptions_created: 0, identity_linked: false, imported_identities: [] });

      // P2P — stubs
      if (prop === 'getMyPeerInfo') return () => ({ node_id: 'web', username: null, did: null });
      if (prop === 'listPeers') return () => [];
      if (prop === 'checkPeerConnectivity') return () => ({ online: false });
      if (prop === 'downloadPeerBlob') return () => false;
      if (prop === 'requestPeerFeed') return () => { throw Error('Not available') };
      if (prop === 'sendP2pMessage') return () => {};
      if (prop === 'listP2pConversations') return () => [];

      // Feed — stubs
      if (prop === 'getTimeline' || prop === 'getAuthorFeed' || prop === 'getUnifiedFeed') return () => [[], null];
      if (prop === 'getTimelineUnified' || prop === 'getGroupsFeed') return () => ({ items: [], cursor: null, has_more: false });
      if (prop === 'getPostThread') return () => [];
      if (prop === 'listSavedFeeds') return () => [];
      if (prop === 'listFollowedHashtags') return () => [];
      if (prop === 'getGroupsFeed') return () => ({ items: [], cursor: null, has_more: false });
      if (prop === 'verifySyndications') return () => true;

      // Profile — stubs
      if (prop === 'resolveProfile' || prop === 'fetchRemoteActor') return () => { throw Error('Not available') };
      if (prop === 'listFollows' || prop === 'listFollowers' || prop === 'listContacts') return () => [];

      // Identity — stubs
      if (prop === 'setLocalUsername') return () => authFromToken();
      if (prop === 'identityInitFullRecovery') return () => { throw Error('Not available') };
      if (prop === 'identityGetRecoveryStatus') return () => ({ has_local_identity: false, has_escrow: false, recovery_pending: false, recovery_verified_pending_finalize: false });
      if (prop === 'identityStartRecovery') return () => { throw Error('Not available') };
      if (prop === 'identityVerifyRecovery') return () => { throw Error('Not available') };
      if (prop === 'identityFinalizeRecovery') return () => { throw Error('Not available') };

      // Posting/Interactions — stubs
      if (prop === 'publishPostV2') return () => { throw Error('Not available') };
      if (prop === 'syndicateVaultItem') return () => '';
      if (prop === 'searchMentions') return () => [];
      if (prop === 'searchHashtagsAutocomplete') return () => [];
      if (prop === 'replyToPost') return () => {};
      if (prop === 'quotePostToBluesky') return () => {};
      if (prop === 'likePost' || prop === 'unlikePost' || prop === 'repostPost' || prop === 'unrepostPost') return () => {};

      // Media — stubs
      if (prop === 'getMediaBlob') return () => '';
      if (prop === 'getMediaServerPort') return () => 0;
      if (prop === 'resolveHlsVideo') return () => '';
      if (prop === 'cancelVideoResolve') return () => {};
      if (prop === 'resolveBlobUrlsBatch') return () => ({});

      // Chat — stubs
      if (prop === 'listVaultMessages') return () => [];
      if (prop === 'importVaultMessages') return () => ({ count: 0 });
      if (prop === 'sendP2pChatMessage') return () => ({ messageId: '' });
      if (prop === 'getOrCreateBskyConvo') return () => '';
      if (prop === 'sendMessage' || prop === 'sendBskyDm') return () => {};

      // Groups — stubs
      if (prop === 'getTopicTree' || prop === 'getSubscribedTopics') return () => [];
      if (prop === 'createTopic' || prop === 'updateTopic') return () => { throw Error('Not available') };
      if (prop === 'deleteTopic') return () => {};
      if (prop === 'subscribeTopic' || prop === 'unsubscribeTopic') return () => {};
      if (prop === 'createGroup' || prop === 'updateGroup' || prop === 'getGroup') return () => { throw Error('Not available') };
      if (prop === 'deleteGroup') return () => {};
      if (prop === 'searchGroups') return () => [];
      if (prop === 'joinGroup' || prop === 'leaveGroup') return () => {};
      if (prop === 'getGroupMembers') return () => [];
      if (prop === 'getUserGroupMemberships') return () => [];
      if (prop === 'postToGroup' || prop === 'shareToGroup') return () => {};

      // Collab — stubs
      if (prop === 'getCollabState' || prop === 'createCollabDoc') return () => { throw Error('Not available') };
      if (prop === 'applyCollabUpdate') return () => {};
      if (prop === 'snapshotCollabToItem' || prop === 'snapshotToItem') return () => '';

      // Browser — stubs
      if (prop === 'browserCreate' || prop === 'browserNavigate' || prop === 'browserEval' || prop === 'browserShowAt' || prop === 'browserHide' || prop === 'browserClose' || prop === 'browserSetBounds' || prop === 'browserClearData') return () => {};
      if (prop === 'browserGetUrl') return () => '';

      // Widgets — stubs
      if (prop === 'getProfileLayout') return () => null;
      if (prop === 'saveProfileLayout' || prop === 'deleteProfileLayout' || prop === 'saveWidgetData') return () => {};
      if (prop === 'getWidgetData') return () => null;
      if (prop === 'listGuestbookEntries') return () => [];
      if (prop === 'addGuestbookEntry') return () => ({ id: '', author: '', message: '', timestamp: 0 });
      if (prop === 'deleteGuestbookEntry') return () => {};
      if (prop === 'saveProfileSections' || prop === 'getProfileSections') return () => [];
      if (prop === 'saveProfileSettings') return () => {};
      if (prop === 'getProfileSettings') return () => ({ theme: 'default', widgets: [] });
      if (prop === 'saveProfilePage' || prop === 'deleteProfilePage') return () => {};
      if (prop === 'getProfilePages') return () => [];
      if (prop === 'saveAvatarImage') return () => '';
      if (prop === 'exportProfileData') return () => '';

      // Subscriptions — stubs
      if (prop === 'listSubscriptions') return () => [];
      if (prop === 'addSubscription' || prop === 'refreshSubscription') return () => { throw Error('Not available') };
      if (prop === 'removeSubscription') return () => {};
      if (prop === 'getLinkedFeedSources') return () => [];

      // Vault extra — stubs
      if (prop === 'listVaultPostsPaged') return () => ({ items: [], total: 0 });
      if (prop === 'vaultGetFileData' || prop === 'vaultGetThumbnail') return () => [];
      if (prop === 'vaultUploadFilesFromPaths') return () => [];
      if (prop === 'vaultUploadFile') return () => { throw Error('Not available') };
      if (prop === 'vaultDeleteFile') return () => {};
      if (prop === 'vaultDeduplicateFiles') return () => 0;
      if (prop === 'vaultGetFileUrl' || prop === 'vaultGetThumbnailUrl') return () => '';
      if (prop === 'vaultGetFileData' || prop === 'vaultGetThumbnail') return () => { throw Error('Not available') };
      if (prop === 'vaultCleanupRepostMedia' || prop === 'vaultGcTombstones') return () => {};
      if (prop === 'deleteVaultItem') return () => {};
      if (prop === 'resolveReplyParent') return () => null;
      if (prop === 'saveHashtag' || prop === 'deleteHashtag') return () => {};
      if (prop === 'getVaultFile' || prop === 'vaultGetFile' || prop === 'vaultGetItem') return () => { throw Error('Not available') };

      // Import extra — stubs
      if (prop === 'importArchiveAuto' || prop === 'debugZipContents' || prop === 'importArchiveMessages') return () => { throw Error('Not available') };
      if (prop === 'commitMemories') return () => 0;
      if (prop === 'mastodonRegisterApp' || prop === 'mastodonCompleteAuth') return () => { throw Error('Not available') };
      if (prop === 'startBlueskyOauth') return () => { throw Error('Not available') };
      if (prop === 'mastodonGetSession') return () => null;
      if (prop === 'listLinkedAccounts') return () => [];
      if (prop === 'unlinkAccount' || prop === 'linkThreadiverseAccount' || prop === 'mastodonDisconnect' || prop === 'cancelBlueskyOauth' || prop === 'logoutBluesky') return () => {};
      if (prop === 'createSyncDoc') return () => ({ ticket: '', namespace_id: '' });
      if (prop === 'joinSyncDoc') return () => '';

      // Relay — stubs
      if (prop === 'relayConnect' || prop === 'relayPushBlob' || prop === 'relayRegisterPushToken') return () => {};
      if (prop === 'relayPullPending') return () => null;
      if (prop === 'relaySyncStatus') return () => ({ status: 'offline' });
      if (prop === 'provisionPdsAccount') return () => null;
      if (prop === 'provisionApActor') return () => '';
      if (prop === 'reclassifyVaultItems') return () => 0;
      if (prop === 'fetchBlogFeed') return () => null;
      if (prop === 'backfillMediaMimes') return () => {};
      if (prop === 'resolveMediaUrl' || prop === 'storeMediaBlob') return () => '';
      if (prop === 'getMediaDir') return () => '';
      if (prop === 'diagnoseMediaRef') return () => null;
      if (prop === 'getMediaRuntimeDiagnostics') return () => ({});
      if (prop === 'getFileSize') return () => 0;

      // Mastodon commands — stubs
      if (prop.startsWith('mastodon')) return () => [];
      if (prop === 'sendApFollow' || prop === 'sendApUnfollow') return () => {};
      if (prop === 'sendApDm') return () => {};
      if (prop.startsWith('fetch')) return () => [];
      if (prop.startsWith('login')) return () => '';
      if (prop.startsWith('subscribe')) return () => {};

      // Fallback for anything else
      if (typeof prop === 'string' && !prop.startsWith('__')) {
        console.warn(`[RestDataProvider] Unhandled method: ${prop}, returning empty`);
        return () => null;
      }
      return undefined;
    },
  });
}

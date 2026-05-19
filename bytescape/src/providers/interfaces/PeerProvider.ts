import type { MyPeerInfo, PeerConnectResult, PeerFeedResponse, PeerInfo } from '../../types';

export interface AddPeerParams { nodeId: string; displayName?: string | null }
export interface RemovePeerParams { nodeId: string }
export interface CheckPeerConnectivityParams { nodeId: string }
export interface RequestPeerFeedParams { nodeId: string; offset?: number; limit?: number }
export interface DownloadPeerBlobParams { nodeId: string; hash: string }

export interface PeerProvider {
  setupIrohNode(): Promise<string>;
  listPeers(): Promise<PeerInfo[]>;
  getMyPeerInfo(): Promise<MyPeerInfo>;
  addPeer(params: AddPeerParams): Promise<PeerInfo>;
  removePeer(params: RemovePeerParams): Promise<void>;
  checkPeerConnectivity(params: CheckPeerConnectivityParams): Promise<PeerConnectResult>;
  requestPeerFeed(params: RequestPeerFeedParams): Promise<PeerFeedResponse>;
  downloadPeerBlob(params: DownloadPeerBlobParams): Promise<boolean>;
}

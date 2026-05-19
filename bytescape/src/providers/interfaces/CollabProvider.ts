import type { CollabDocMeta, CollabStateResponse } from '../../types';

export interface GetCollabStateParams { docId: string }
export interface CreateCollabDocParams { title?: string | null }
export interface ApplyCollabUpdateParams { docId: string; updateB64: string }
export interface SnapshotCollabToItemParams { docId: string }

export interface CollabProvider {
  getCollabState(params: GetCollabStateParams): Promise<CollabStateResponse>;
  createCollabDoc(params: CreateCollabDocParams): Promise<CollabDocMeta>;
  applyCollabUpdate(params: ApplyCollabUpdateParams): Promise<void>;
  snapshotCollabToItem(params: SnapshotCollabToItemParams): Promise<string>;
}

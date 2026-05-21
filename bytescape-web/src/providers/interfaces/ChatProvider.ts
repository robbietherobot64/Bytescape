import type { P2pConversation, VaultMessage } from '../../types';

export interface SendP2pChatMessageParams { nodeId: string; text: string }
export interface GetOrCreateBskyConvoParams { did: string }
export interface SendMessageParams { convoId: string; text: string }
export interface SendBskyDmParams { convoId: string; text: string }
export interface P2pChatSendResult { messageId: string }
export interface BskyDmResult { convoId: string; messageId: string }
export interface VaultMessageImportResult { count: number }

export interface ChatProvider {
  listVaultMessages(): Promise<VaultMessage[]>;
  importVaultMessages(): Promise<VaultMessageImportResult>;
  listP2pConversations(): Promise<P2pConversation[]>;
  sendP2pChatMessage(params: SendP2pChatMessageParams): Promise<P2pChatSendResult>;
  getOrCreateBskyConvo(params: GetOrCreateBskyConvoParams): Promise<string>;
  sendMessage(params: SendMessageParams): Promise<void>;
  sendBskyDm(params: SendBskyDmParams): Promise<BskyDmResult>;
}

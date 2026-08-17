import { apiRaw } from './api';

export interface Conversation {
  id: string;
  platform: string;
  name: string;
  avatar?: string;
  last_message?: string;
  last_sent_at?: string;
  unread_count: number;
}

export interface ChatMessage {
  id: string;
  sender_id: string;
  sender_name: string;
  sender_avatar?: string;
  content: string;
  sent_at: string;
  platform: string;
}

// Bluesky chat.bsky.convo.defs shapes (passed through by the backend proxy)
interface BskyConvo {
  id: string;
  rev?: string;
  members?: { did: string; handle?: string; displayName?: string; avatar?: string }[];
  lastMessage?: { id: string; text?: string; sentAt?: string };
  unreadCount?: number;
  muted?: boolean;
  status?: string;
}

interface BskyMessage {
  id: string;
  text?: string;
  sender?: { did: string };
  sentAt?: string;
}

function convoToConversation(c: BskyConvo): Conversation {
  const other = (c.members || []).find(m => m.did !== c.id.split('/')[0]) || (c.members || [])[0];
  return {
    id: c.id,
    platform: 'bluesky',
    name: other?.displayName || other?.handle || 'Unknown',
    avatar: other?.avatar,
    last_message: c.lastMessage?.text,
    last_sent_at: c.lastMessage?.sentAt,
    unread_count: c.unreadCount || 0,
  };
}

function messageToChatMessage(m: BskyMessage): ChatMessage {
  return {
    id: m.id,
    sender_id: m.sender?.did || '',
    sender_name: m.sender?.did || 'Unknown',
    content: m.text || '',
    sent_at: m.sentAt || new Date().toISOString(),
    platform: 'bluesky',
  };
}

export const chatApi = {
  async conversations(): Promise<Conversation[]> {
    const res = await apiRaw('/api/chat/convos?limit=50');
    if (!res.ok) throw new Error('Failed to fetch conversations');
    const data = await res.json();
    return (data.convos || []).map(convoToConversation);
  },

  async messages(convoId: string, limit = 50): Promise<ChatMessage[]> {
    const res = await apiRaw(`/api/chat/convos/${encodeURIComponent(convoId)}/messages?limit=${limit}`);
    if (!res.ok) throw new Error('Failed to fetch messages');
    const data = await res.json();
    // Backend returns newest first; the UI renders oldest-first
    return (data.messages || []).slice().reverse().map(messageToChatMessage);
  },

  async sendMessage(convoId: string, text: string): Promise<ChatMessage> {
    const res = await apiRaw(`/api/chat/convos/${encodeURIComponent(convoId)}/messages`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ text }),
    });
    if (!res.ok) throw new Error('Failed to send message');
    const data = await res.json();
    return messageToChatMessage(data);
  },

  async startConversation(handle: string): Promise<Conversation> {
    // Resolve the handle to a DID via the AppView resolver, then find-or-create
    const res = await apiRaw('/api/chat/convos', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ members: [handle] }),
    });
    if (!res.ok) throw new Error('Failed to start conversation');
    const data = await res.json();
    return convoToConversation(data.convo || data);
  },
};

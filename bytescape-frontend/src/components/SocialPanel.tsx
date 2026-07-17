import { useState, useEffect } from 'react';
import { friendsApi, api as authedFetch, type MutualFriend } from '../utils/api';
import { chatApi, type Conversation, type ChatMessage } from '../utils/apiChat';

type SocialTab = 'friends' | 'chat';

interface Props {
  onExpandChat?: () => void;
}

export default function SocialPanel({ onExpandChat }: Props) {
  const [activeTab, setActiveTab] = useState<SocialTab>('friends');
  const [friends, setFriends] = useState<MutualFriend[]>([]);
  const [loading, setLoading] = useState(true);
  const [conversations, setConversations] = useState<Conversation[]>([]);
  const [activeConvoId, setActiveConvoId] = useState<string | null>(null);
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [chatLoading, setChatLoading] = useState(true);
  const [chatInput, setChatInput] = useState('');
  const [statusMsg, setStatusMsg] = useState<string | null>(null);

  useEffect(() => {
    // Load mutual friends AND native follows
    Promise.all([
      friendsApi.mutual().catch(() => []),
      authedFetch<{ follows: any[] }>('/api/feed/follows').catch(() => ({ follows: [] })),
    ]).then(([mutuals, followsData]) => {
      const follows = (followsData.follows || []).map((f: any) => ({
        handle: f.label || f.actor?.split('/').pop() || 'Unknown',
        display_name: f.label || f.handle || 'Unknown',
        avatar: undefined,
      } as MutualFriend));
      // Merge, dedup by handle
      const seen = new Set<string>();
      const all = [...mutuals, ...follows].filter((f: MutualFriend) => {
        const key = f.handle.toLowerCase();
        if (seen.has(key)) return false;
        seen.add(key);
        return true;
      });
      setFriends(all);
    }).catch(() => {}).finally(() => setLoading(false));
  }, []);

  useEffect(() => {
    chatApi.conversations().then(c => {
      setConversations(c);
      setChatLoading(false);
    }).catch(() => setChatLoading(false));
  }, []);

  useEffect(() => {
    if (activeConvoId) {
      chatApi.messages(activeConvoId).then(m => {
        setMessages(m);
      });
    }
  }, [activeConvoId]);

  const handleSend = async (text: string) => {
    if (!activeConvoId || !text.trim()) return;
    try {
      const msg = await chatApi.sendMessage(activeConvoId, text.trim());
      setMessages(prev => [...prev, msg]);
    } catch (e) {
      console.error('Failed to send message:', e);
    }
  };

  const handleFriendClick = async (friend: MutualFriend) => {
    const handle = friend.handle.replace(/^@+/, '');
    const match = conversations.find(c =>
      c.name === handle || c.name === friend.display_name
    );
    if (match) {
      setActiveConvoId(match.id);
      setActiveTab('chat');
    } else {
      // Try to start a new DM via the backend
      setChatLoading(true);
      try {
        const convo = await chatApi.startConversation(handle);
        setConversations(prev => [...prev, convo]);
        setActiveConvoId(convo.id);
        setActiveTab('chat');
      } catch (e: any) {
        setStatusMsg(e.message || 'Failed to start conversation');
        setTimeout(() => setStatusMsg(null), 5000);
      } finally {
        setChatLoading(false);
      }
    }
  };

  const statusIndicator = (i: number) => {
    const statuses = ['online', 'online', 'idle'];
    return statuses[i % statuses.length];
  };

  return (
    <div className="social-column">
      {statusMsg && (
        <div className="chat-placeholder" style={{ padding: 8, fontSize: 11, color: 'var(--accent)' }}>
          {statusMsg}
        </div>
      )}
      <div className="social-tabs">
        <button
          className={`social-tab ${activeTab === 'friends' ? 'active' : ''}`}
          onClick={() => setActiveTab('friends')}
        >
          FRIENDS
        </button>
        <button
          className={`social-tab ${activeTab === 'chat' ? 'active' : ''}`}
          onClick={() => setActiveTab('chat')}
        >
          CHAT
        </button>
      </div>

      <div className="social-content">
        {activeTab === 'friends' ? (
          <div className="friends-list">
            {loading ? (
              <div className="friend-item"><span className="friend-handle" style={{ color: 'var(--text-muted)' }}>Loading...</span></div>
            ) : friends.length === 0 ? (
              <div className="friend-item"><span className="friend-handle" style={{ color: 'var(--text-muted)' }}>No mutual connections yet</span></div>
            ) : (
              friends.map((f, i) => (
                <div key={f.handle} className="friend-item" onClick={() => handleFriendClick(f)}>
                  {f.avatar ? (
                    <img src={f.avatar} alt="" className="friend-avatar" />
                  ) : (
                    <span className={`friend-status ${statusIndicator(i)}`} />
                  )}
                  <span className="friend-handle">{f.display_name || f.handle}</span>
                </div>
              ))
            )}
          </div>
        ) : (
          <div className="chat-area">
            {activeConvoId ? (
              <>
                <div className="chat-header">
                  <button className="chat-back" onClick={() => setActiveConvoId(null)}>←</button>
                  <span className="chat-title">
                    {conversations.find(c => c.id === activeConvoId)?.name || 'Chat'}
                  </span>
                  <button className="chat-expand" onClick={onExpandChat}>⛶</button>
                </div>
                <div className="chat-messages">
                  {messages.length === 0 ? (
                    <div className="chat-placeholder">No messages yet</div>
                  ) : (
                    messages.map(msg => (
                      <div key={msg.id} className="chat-message">
                        <span className="chat-author">{msg.sender_name}</span>
                        <span className="chat-text">{msg.content}</span>
                        <span className="chat-ts">{new Date(msg.sent_at).toLocaleTimeString()}</span>
                      </div>
                    ))
                  )}
                </div>
                <div className="chat-input-area">
                  <input
                    className="input-field chat-input"
                    type="text"
                    placeholder="> TYPE A MESSAGE..."
                    value={chatInput}
                    onChange={e => setChatInput(e.target.value)}
                    onKeyDown={e => {
                      if (e.key === 'Enter' && chatInput.trim()) {
                        handleSend(chatInput.trim());
                        setChatInput('');
                      }
                    }}
                  />
                </div>
              </>
            ) : (
              <div className="chat-room-list">
                {chatLoading ? (
                  <div className="chat-placeholder">Loading...</div>
                ) : conversations.length > 0 ? (
                  conversations.map(convo => (
                    <button key={convo.id} className="chat-room-item" onClick={() => setActiveConvoId(convo.id)}>
                      <span className="chat-room-name">{convo.name}</span>
                      <span className="chat-room-preview">{convo.last_message ? convo.last_message.substring(0, 30) : ''}</span>
                    </button>
                  ))
                ) : (
                  <div className="chat-empty-rooms">No conversations yet. Click a friend to start a DM.</div>
                )}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

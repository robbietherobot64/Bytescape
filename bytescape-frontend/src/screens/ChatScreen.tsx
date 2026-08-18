import { useState, useEffect, useRef } from 'react';
import { chatApi, type Conversation, type ChatMessage } from '../utils/apiChat';

interface Props {
  onClose: () => void;
}

export default function ChatScreen({ onClose }: Props) {
  const [conversations, setConversations] = useState<Conversation[]>([]);
  const [filterPlatform, setFilterPlatform] = useState('all');
  const [activeConvoId, setActiveConvoId] = useState<string | null>(null);
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [loading, setLoading] = useState(true);
  const [chatInput, setChatInput] = useState('');
  const messagesEndRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    chatApi.conversations().then(c => {
      setConversations(c);
      setLoading(false);
    }).catch(() => setLoading(false));
  }, []);

  useEffect(() => {
    if (activeConvoId) {
      chatApi.messages(activeConvoId).then(m => {
        setMessages(m);
      });
    }
  }, [activeConvoId]);

  useEffect(() => {
    messagesEndRef.current?.scrollIntoView({ behavior: 'smooth' });
  }, [messages]);

  const filteredConversations = filterPlatform === 'all'
    ? conversations
    : conversations.filter(c => c.platform === filterPlatform);

  const activeConvo = conversations.find(c => c.id === activeConvoId);

  const handleSend = async () => {
    if (!activeConvoId || !chatInput.trim()) return;
    try {
      const msg = await chatApi.sendMessage(activeConvoId, chatInput.trim());
      setMessages(prev => [...prev, msg]);
      setChatInput('');
    } catch (e) {
      console.error('Failed to send message:', e);
    }
  };

  return (
    <div className="chat-screen">
      <div className="chat-sidebar">
        <div className="chat-sidebar-header">
          <h3>Conversations</h3>
          <button className="chat-close" onClick={onClose} aria-label="Close chat">×</button>
        </div>
        <div style={{ padding: '8px 14px', borderBottom: '1px solid var(--border-dim)' }}>
          <select
            value={filterPlatform}
            onChange={e => setFilterPlatform(e.target.value)}
            className="input-field"
            style={{ width: '100%', fontSize: 12, padding: '4px 6px' }}
          >
            <option value="all">All Platforms</option>
            <option value="bluesky">Bluesky</option>
          </select>
        </div>
        <div className="chat-room-list">
          {loading ? (
            <div className="chat-placeholder">Loading...</div>
          ) : filteredConversations.length === 0 ? (
            <div className="chat-empty-rooms">No conversations yet.</div>
          ) : (
            filteredConversations.map(convo => (
              <button
                key={convo.id}
                className={`chat-room-item ${convo.id === activeConvoId ? 'active' : ''}`}
                onClick={() => setActiveConvoId(convo.id)}
              >
                <span className="chat-room-name">{convo.name}</span>
                <span className="chat-room-last-msg">
                  {convo.last_sent_at ? new Date(convo.last_sent_at).toLocaleDateString() : ''}
                </span>
              </button>
            ))
          )}
        </div>
      </div>

      <div className="chat-main">
        {activeConvo ? (
          <>
            <div className="chat-main-header">
              <h3>{activeConvo.name}</h3>
            </div>
            <div className="chat-main-messages">
              {messages.map(msg => (
                <div key={msg.id} className="chat-msg">
                  <div className="chat-msg-author">{msg.sender_name}</div>
                  <div className="chat-msg-body">{msg.content}</div>
                  <div className="chat-msg-ts">{new Date(msg.sent_at).toLocaleTimeString()}</div>
                </div>
              ))}
              <div ref={messagesEndRef} />
            </div>
            <div className="chat-main-composer">
              <input
                type="text"
                placeholder="Type a message..."
                value={chatInput}
                onChange={e => setChatInput(e.target.value)}
                onKeyDown={e => {
                  if (e.key === 'Enter') {
                    handleSend();
                  }
                }}
              />
            </div>
          </>
        ) : (
          <div className="chat-empty-state">Select a conversation from the sidebar.</div>
        )}
      </div>
    </div>
  );
}

import { useState, useEffect, useRef, useCallback } from 'react';
import { chatApi, type Conversation, type ChatMessage } from '../utils/apiChat';
import { feedApi } from '../utils/api';

// ── one popup per open conversation ─────────────────────────────────────────

interface PopupProps {
  convo: Conversation;
  onClose: (id: string) => void;
}

function ChatPopup({ convo, onClose }: PopupProps) {
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [input, setInput] = useState('');
  const messagesEndRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    chatApi.messages(convo.id).then(setMessages).catch(() => {});
  }, [convo.id]);

  useEffect(() => {
    messagesEndRef.current?.scrollIntoView({ behavior: 'smooth' });
  }, [messages]);

  const send = async () => {
    const text = input.trim();
    if (!text) return;
    setInput('');
    try {
      const msg = await chatApi.sendMessage(convo.id, text);
      setMessages((prev) => [...prev, msg]);
    } catch {
      setInput(text);
    }
  };

  return (
    <div className="chat-popup">
      <div className="chat-popup-header">
        <span className="chat-popup-name">{convo.name}</span>
        <button className="chat-popup-close" onClick={() => onClose(convo.id)} aria-label="Close chat">
          ×
        </button>
      </div>
      <div className="chat-popup-messages">
        {messages.map((msg) => (
          <div
            key={msg.id}
            className={`chat-msg${msg.sender_id === 'me' ? ' mine' : ''}`}
          >
            <div className="chat-msg-body">{msg.content}</div>
            <div className="chat-msg-ts">{new Date(msg.sent_at).toLocaleTimeString()}</div>
          </div>
        ))}
        <div ref={messagesEndRef} />
      </div>
      <div className="chat-popup-composer">
        <input
          type="text"
          placeholder="Type a message…"
          value={input}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') send();
          }}
        />
        <button onClick={send} disabled={!input.trim()}>
          Send
        </button>
      </div>
    </div>
  );
}

// ── the dock: launcher + selector panel + tiled popups ─────────────────────

export default function ChatDock() {
  const [panelOpen, setPanelOpen] = useState(false);
  const [conversations, setConversations] = useState<Conversation[]>([]);
  const [openConvos, setOpenConvos] = useState<Conversation[]>([]);
  const [loading, setLoading] = useState(false);
  const [query, setQuery] = useState('');
  const [results, setResults] = useState<{ handle: string; displayName?: string; avatar?: string }[]>([]);
  const [searching, setSearching] = useState(false);

  const refresh = useCallback(() => {
    chatApi.conversations().then(setConversations).catch(() => {});
  }, []);

  useEffect(() => {
    if (panelOpen) {
      setLoading(true);
      refresh();
      setLoading(false);
    }
  }, [panelOpen, refresh]);

  useEffect(() => {
    const handler = () => setPanelOpen(true);
    window.addEventListener('bytescape:openChatPanel', handler);
    return () => window.removeEventListener('bytescape:openChatPanel', handler);
  }, []);

  // user search for starting new chats
  useEffect(() => {
    const q = query.trim();
    if (q.length < 2) {
      setResults([]);
      return;
    }
    let cancelled = false;
    setSearching(true);
    const t = setTimeout(() => {
      feedApi
        .searchPeople(q)
        .then((people: { handle: string; displayName?: string; avatar?: string }[]) => {
          if (!cancelled) setResults(people.slice(0, 6));
        })
        .catch(() => {
          if (!cancelled) setResults([]);
        })
        .finally(() => {
          if (!cancelled) setSearching(false);
        });
    }, 350);
    return () => {
      cancelled = true;
      clearTimeout(t);
    };
  }, [query]);

  const unread = conversations.reduce((sum, c) => sum + (c.unread_count || 0), 0);

  const openConvo = (convo: Conversation) => {
    setOpenConvos((prev) => (prev.some((c) => c.id === convo.id) ? prev : [...prev, convo]));
    setPanelOpen(false);
  };

  const startNew = async (handle: string) => {
    try {
      const convo = await chatApi.startConversation(handle);
      setQuery('');
      setResults([]);
      setConversations((prev) => (prev.some((c) => c.id === convo.id) ? prev : [convo, ...prev]));
      openConvo(convo);
    } catch {}
  };

  return (
    <>
      <button className="chat-launcher" onClick={() => setPanelOpen((o) => !o)}>
        <span className="chat-launcher-label">💬 Open chat</span>
        {unread > 0 && <span className="sidebar-nav-badge">{unread > 99 ? '99+' : unread}</span>}
      </button>

      {panelOpen && (
        <div className="chat-selector">
          <div className="chat-selector-header">
            <strong>Messages</strong>
            <button className="chat-popup-close" onClick={() => setPanelOpen(false)} aria-label="Close">
              ×
            </button>
          </div>
          <div className="chat-selector-search">
            <input
              type="text"
              placeholder="Search people to chat…"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
            {searching && <div className="chat-selector-hint">Searching…</div>}
            {results.map((p) => (
              <button key={p.handle} className="chat-selector-person" onClick={() => startNew(p.handle)}>
                {p.avatar && <img src={p.avatar} alt="" />} @{p.handle}
              </button>
            ))}
          </div>
          <div className="chat-selector-list">
            {loading ? (
              <div className="chat-selector-hint">Loading…</div>
            ) : conversations.length === 0 ? (
              <div className="chat-selector-hint">No conversations yet.</div>
            ) : (
              conversations.map((c) => (
                <button key={c.id} className="chat-selector-item" onClick={() => openConvo(c)}>
                  <span className="chat-selector-name">{c.name}</span>
                  {c.unread_count > 0 && <span className="sidebar-nav-badge">{c.unread_count}</span>}
                  {c.last_message && <span className="chat-selector-last">{c.last_message}</span>}
                </button>
              ))
            )}
          </div>
        </div>
      )}

      {openConvos.length > 0 && (
        <div className="chat-dock">
          {openConvos.map((c) => (
            <ChatPopup
              key={c.id}
              convo={c}
              onClose={(id) => setOpenConvos((prev) => prev.filter((x) => x.id !== id))}
            />
          ))}
        </div>
      )}
    </>
  );
}

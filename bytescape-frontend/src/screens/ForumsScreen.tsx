import { useState, useEffect, useCallback } from 'react';
import { api, apiRaw } from '../utils/api';

interface SpaceEntry {
  uri: string;
  cid: string;
  author_did: string;
  author_handle: string;
  author_display_name: string | null;
  author_avatar_url: string | null;
  name: string;
  description: string | null;
  handle: string | null;
  member_count: number;
  created_at: string;
  my_role: string | null;
}

interface RoomEntry {
  uri: string;
  cid: string;
  space_uri: string;
  author_did: string;
  author_handle: string;
  author_display_name: string | null;
  author_avatar_url: string | null;
  name: string;
  description: string | null;
  created_at: string;
}

interface MessageEntry {
  uri: string;
  cid: string;
  room_uri: string;
  author_did: string;
  author_handle: string;
  author_display_name: string | null;
  author_avatar_url: string | null;
  content: string;
  reply_to: string | null;
  reply_preview: string | null;
  created_at: string;
}

interface SpaceListResponse {
  spaces: SpaceEntry[];
  cursor: string | null;
  mine: boolean;
}

export default function ForumsScreen() {
  const [spaces, setSpaces] = useState<SpaceEntry[]>([]);
  const [selectedSpace, setSelectedSpace] = useState<SpaceEntry | null>(null);
  const [rooms, setRooms] = useState<RoomEntry[]>([]);
  const [selectedRoom, setSelectedRoom] = useState<RoomEntry | null>(null);
  const [messages, setMessages] = useState<MessageEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [showMine, setShowMine] = useState(false);
  const [showCreateSpace, setShowCreateSpace] = useState(false);
  const [newSpaceName, setNewSpaceName] = useState('');
  const [newSpaceDesc, setNewSpaceDesc] = useState('');
  const [showCreateRoom, setShowCreateRoom] = useState(false);
  const [newRoomName, setNewRoomName] = useState('');
  const [newRoomDesc, setNewRoomDesc] = useState('');
  const [messageText, setMessageText] = useState('');
  const [sending, setSending] = useState(false);

  const loadSpaces = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const data = await api<SpaceListResponse>(`/api/chat/spaces?mine=${showMine ? 1 : 0}&limit=50`);
      setSpaces(data.spaces || []);
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : 'Failed to load spaces');
    } finally {
      setLoading(false);
    }
  }, [showMine]);

  useEffect(() => {
    loadSpaces();
  }, [loadSpaces]);

  const selectSpace = async (space: SpaceEntry) => {
    setSelectedSpace(space);
    setSelectedRoom(null);
    setMessages([]);
    try {
      const data = await api<{ rooms: RoomEntry[] }>(`/api/chat/spaces/${encodeURIComponent(space.uri)}/rooms`);
      setRooms(data.rooms || []);
    } catch {
      setRooms([]);
    }
  };

  const selectRoom = async (room: RoomEntry) => {
    setSelectedRoom(room);
    setMessages([]);
    try {
      const data = await api<{ messages: MessageEntry[] }>(`/api/chat/rooms/${encodeURIComponent(room.uri)}/messages?limit=50`);
      setMessages((data.messages || []).reverse());
    } catch {
      setMessages([]);
    }
  };

  const handleCreateSpace = async () => {
    if (!newSpaceName.trim()) return;
    try {
      await apiRaw('/api/chat/spaces', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name: newSpaceName.trim(), description: newSpaceDesc.trim() || undefined }),
      });
      setShowCreateSpace(false);
      setNewSpaceName('');
      setNewSpaceDesc('');
      await loadSpaces();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : 'Failed to create space');
    }
  };

  const handleCreateRoom = async () => {
    if (!newRoomName.trim() || !selectedSpace) return;
    try {
      await apiRaw(`/api/chat/spaces/${encodeURIComponent(selectedSpace.uri)}/rooms`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name: newRoomName.trim(), description: newRoomDesc.trim() || undefined }),
      });
      setShowCreateRoom(false);
      setNewRoomName('');
      setNewRoomDesc('');
      await selectSpace(selectedSpace);
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : 'Failed to create room');
    }
  };

  const handleJoinSpace = async (space: SpaceEntry) => {
    try {
      await apiRaw(`/api/chat/spaces/${encodeURIComponent(space.uri)}/join`, { method: 'POST' });
      await loadSpaces();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : 'Failed to join space');
    }
  };

  const handleSendMessage = async () => {
    if (!messageText.trim() || !selectedRoom || sending) return;
    setSending(true);
    try {
      await apiRaw(`/api/chat/rooms/${encodeURIComponent(selectedRoom.uri)}/messages`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ text: messageText.trim() }),
      });
      setMessageText('');
      await selectRoom(selectedRoom);
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : 'Failed to send message');
    } finally {
      setSending(false);
    }
  };

  const formatTime = (ts: string) => {
    const d = new Date(ts);
    const now = new Date();
    const diff = now.getTime() - d.getTime();
    if (diff < 60000) return 'just now';
    if (diff < 3600000) return `${Math.floor(diff / 60000)}m ago`;
    if (diff < 86400000) return `${Math.floor(diff / 3600000)}h ago`;
    return d.toLocaleDateString();
  };

  return (
    <div className="screen">
      <div className="forums-layout">
        {/* Left sidebar: spaces */}
        <div className="forums-sidebar">
          <div className="sidebar-header">
            <span className="sidebar-title">Spaces</span>
          </div>
          <div className="sidebar-categories">
            <div
              className={`category-item ${!showMine ? 'forums-cat-active' : ''}`}
              onClick={() => { setShowMine(false); setSelectedSpace(null); }}
            >
              <span className="category-icon">🌐</span>
              <span className="category-item-label">All Spaces</span>
            </div>
            <div
              className={`category-item ${showMine ? 'forums-cat-active' : ''}`}
              onClick={() => { setShowMine(true); setSelectedSpace(null); }}
            >
              <span className="category-icon">👤</span>
              <span className="category-item-label">My Spaces</span>
            </div>
          </div>
          <button className="post-action-btn" style={{ margin: 12 }} onClick={() => setShowCreateSpace(true)}>
            + New Space
          </button>
        </div>

        {/* Center: space list */}
        <div className="forums-center">
          <div className="feed-column-header">
            <div className="feed-header-row">
              <div>
                <h1>{showMine ? 'My Spaces' : 'All Spaces'}</h1>
                <p>Group chat spaces</p>
              </div>
            </div>
          </div>

          <div className="forums-topic-list">
            {loading && <div className="forums-loading">Loading spaces...</div>}
            {error && <div className="forums-error">{error}</div>}
            {!loading && !error && spaces.length === 0 && (
              <div className="forums-empty">
                <p>No spaces yet. Create one to start a group!</p>
              </div>
            )}
            {!loading && spaces.map(space => (
              <div
                key={space.uri}
                className={`forums-topic-card ${selectedSpace?.uri === space.uri ? 'forums-topic-active' : ''}`}
                onClick={() => selectSpace(space)}
              >
                <div className="forums-topic-header">
                  <span className="forums-topic-title">{space.name}</span>
                  {space.my_role && <span className="forums-tag">{space.my_role}</span>}
                </div>
                <div className="forums-topic-meta">
                  <span className="forums-topic-author">by {space.author_display_name || space.author_handle}</span>
                  <span className="forums-topic-stats">👥 {space.member_count} members</span>
                  <span className="forums-topic-time">{formatTime(space.created_at)}</span>
                </div>
                {space.description && (
                  <div className="forums-topic-tags" style={{ marginTop: 6 }}>
                    <span className="forums-tag" style={{ fontSize: 12, color: 'var(--text-muted)' }}>{space.description}</span>
                  </div>
                )}
                {!space.my_role && (
                  <button
                    className="btn"
                    style={{ marginTop: 8, padding: '4px 10px', fontSize: 11 }}
                    onClick={(e) => { e.stopPropagation(); handleJoinSpace(space); }}
                  >
                    + Join
                  </button>
                )}
              </div>
            ))}
          </div>
        </div>

        {/* Right: space detail / rooms / messages */}
        <div className="forums-detail">
          {selectedSpace ? (
            <div className="forums-detail-content">
              <div className="forums-detail-header">
                <h2>{selectedSpace.name}</h2>
                <div className="forums-topic-meta">
                  <span className="forums-topic-author">by {selectedSpace.author_display_name || selectedSpace.author_handle}</span>
                  <span className="forums-topic-time">{formatTime(selectedSpace.created_at)}</span>
                </div>
              </div>
              {selectedSpace.description && (
                <div className="forums-detail-body">
                  <p>{selectedSpace.description}</p>
                </div>
              )}

              <div className="forums-replies-section">
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
                  <h3>Rooms ({rooms.length})</h3>
                  <button className="btn" style={{ padding: '4px 10px', fontSize: 11 }} onClick={() => setShowCreateRoom(true)}>
                    + New Room
                  </button>
                </div>

                {rooms.length === 0 && (
                  <div className="forums-empty">No rooms yet. Create one to start chatting.</div>
                )}

                {rooms.map(room => (
                  <div
                    key={room.uri}
                    className={`forums-topic-card ${selectedRoom?.uri === room.uri ? 'forums-topic-active' : ''}`}
                    style={{ padding: 10, marginBottom: 6 }}
                    onClick={() => selectRoom(room)}
                  >
                    <div className="forums-topic-header">
                      <span className="forums-topic-title" style={{ fontSize: 14 }}>{room.name}</span>
                    </div>
                    {room.description && (
                      <div className="forums-topic-meta" style={{ fontSize: 12, color: 'var(--text-muted)' }}>
                        {room.description}
                      </div>
                    )}
                  </div>
                ))}

                {selectedRoom && (
                  <div style={{ marginTop: 16 }}>
                    <h3 style={{ marginBottom: 8 }}>#{selectedRoom.name}</h3>
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 8, maxHeight: 300, overflowY: 'auto', marginBottom: 12 }}>
                      {messages.length === 0 && (
                        <div className="forums-empty">No messages yet. Say hi!</div>
                      )}
                      {messages.map(msg => (
                        <div key={msg.uri} className="forums-reply">
                          <div className="forums-reply-header">
                            <span className="forums-reply-author">{msg.author_display_name || msg.author_handle}</span>
                            <span className="forums-reply-time">{formatTime(msg.created_at)}</span>
                          </div>
                          <div className="forums-reply-body">{msg.content}</div>
                        </div>
                      ))}
                    </div>
                    <div className="forums-composer">
                      <textarea
                        className="forums-reply-input"
                        placeholder="Write a message..."
                        value={messageText}
                        onChange={e => setMessageText(e.target.value)}
                        rows={2}
                      />
                      <button
                        className="btn"
                        onClick={handleSendMessage}
                        disabled={!messageText.trim() || sending}
                      >
                        {sending ? 'Sending...' : 'Send'}
                      </button>
                    </div>
                  </div>
                )}
              </div>
            </div>
          ) : (
            <div className="forums-detail-empty">
              <p>Select a space to view its rooms</p>
            </div>
          )}
        </div>
      </div>

      {/* New Space Modal */}
      {showCreateSpace && (
        <div className="modal-overlay" onClick={() => setShowCreateSpace(false)}>
          <div className="modal-box" onClick={e => e.stopPropagation()}>
            <h2>New Space</h2>
            <div className="form-group">
              <input
                className="input-field"
                placeholder="Space name"
                value={newSpaceName}
                onChange={e => setNewSpaceName(e.target.value)}
              />
              <textarea
                className="input-field"
                placeholder="Description (optional)"
                value={newSpaceDesc}
                onChange={e => setNewSpaceDesc(e.target.value)}
                rows={3}
                style={{ resize: 'vertical' }}
              />
              <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
                <button className="btn" onClick={() => setShowCreateSpace(false)}>Cancel</button>
                <button className="btn" onClick={handleCreateSpace} disabled={!newSpaceName.trim()}>Create</button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* New Room Modal */}
      {showCreateRoom && (
        <div className="modal-overlay" onClick={() => setShowCreateRoom(false)}>
          <div className="modal-box" onClick={e => e.stopPropagation()}>
            <h2>New Room</h2>
            <div className="form-group">
              <input
                className="input-field"
                placeholder="Room name"
                value={newRoomName}
                onChange={e => setNewRoomName(e.target.value)}
              />
              <textarea
                className="input-field"
                placeholder="Description (optional)"
                value={newRoomDesc}
                onChange={e => setNewRoomDesc(e.target.value)}
                rows={3}
                style={{ resize: 'vertical' }}
              />
              <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
                <button className="btn" onClick={() => setShowCreateRoom(false)}>Cancel</button>
                <button className="btn" onClick={handleCreateRoom} disabled={!newRoomName.trim()}>Create</button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

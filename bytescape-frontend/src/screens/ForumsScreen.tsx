/**
 * ForumsScreen — community forums (spec: groups-forums, FR-20; AD-01d L2).
 *
 * v1 forums (topics + replies per community) are redesigned onto the v2
 * Roomy-style group chat structure (space.bytescape.*): a **space** is a
 * forum community, a **room** is a topic/thread, and room messages are
 * replies. Browse public spaces (`mine=0`), create new communities, join /
 * leave, and read + post in rooms.
 *
 * No v1 patterns carried: no per-platform communities, no RSS, no
 * Matrix/AP (AD-00). Data comes entirely from the local AppView via the
 * chat spaces API.
 */
import { useCallback, useEffect, useState } from "react";
import { TabBar } from "../components/feed/TabBar";
import { MobileNav } from "../components/feed/MobileNav";
import {
  listSpaces,
  createSpace,
  getSpace,
  joinSpace,
  leaveSpace,
  listMessages,
  sendMessage,
  type SpaceEntry,
  type RoomEntry,
  type MessageEntry,
} from "../lib/chat-api";
import { displayHandle, formatTime } from "../lib/format";

function showToast(text: string, type: "success" | "error" = "success") {
  document.dispatchEvent(new CustomEvent("bytescape:toast", { detail: { text, type } }));
}

function SpaceAvatar({ space, size = 44 }: { space: SpaceEntry; size?: number }) {
  const initial = (space.name.trim()[0] ?? "?").toUpperCase();
  return (
    <span className="forum-avatar" style={{ width: size, height: size, fontSize: size * 0.5 }} aria-hidden="true">
      {initial}
    </span>
  );
}

export function ForumsScreen({ userHandle }: { userHandle?: string; viewerDid?: string | null }) {
  const [spaces, setSpaces] = useState<SpaceEntry[]>([]);
  const [mine, setMine] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [cursor, setCursor] = useState<string | null>(null);

  // Space detail state
  const [selected, setSelected] = useState<SpaceEntry | null>(null);
  const [isMember, setIsMember] = useState(false);
  const [rooms, setRooms] = useState<RoomEntry[]>([]);
  const [activeRoom, setActiveRoom] = useState<RoomEntry | null>(null);
  const [messages, setMessages] = useState<MessageEntry[]>([]);
  const [replyText, setReplyText] = useState("");

  // Create-space form
  const [showCreate, setShowCreate] = useState(false);
  const [newName, setNewName] = useState("");
  const [newDesc, setNewDesc] = useState("");
  const [creating, setCreating] = useState(false);

  const load = useCallback(async (nextCursor?: string | null) => {
    setLoading(true);
    setError(null);
    try {
      const res = await listSpaces({ mine, cursor: nextCursor ?? undefined });
      setSpaces((prev) => (nextCursor ? [...prev, ...res.spaces] : res.spaces));
      setCursor(res.cursor);
    } catch (e) {
      setError((e as Error).message || "Failed to load forums.");
    } finally {
      setLoading(false);
    }
  }, [mine]);

  useEffect(() => {
    setSpaces([]);
    setCursor(null);
    void load(null);
  }, [mine, load]);

  const openSpace = async (space: SpaceEntry) => {
    setSelected(space);
    setActiveRoom(null);
    setMessages([]);
    try {
      const detail = await getSpace(space.uri);
      setIsMember(detail.is_member);
      setRooms(detail.rooms ?? []);
      setSelected(detail.space ?? space);
    } catch {
      setIsMember(false);
      setRooms([]);
    }
  };

  const openRoom = async (room: RoomEntry) => {
    setActiveRoom(room);
    setMessages([]);
    try {
      const res = await listMessages(room.uri, { limit: 50 });
      // API returns newest-first; display oldest-first for reading.
      setMessages([...res.messages].reverse());
    } catch (e) {
      showToast((e as Error).message || "Failed to load messages", "error");
    }
  };

  const handleJoin = async () => {
    if (!selected) return;
    try {
      await joinSpace(selected.uri);
      setIsMember(true);
      showToast(`Joined ${selected.name}`);
      // Refresh member count in the list.
      setSpaces((prev) =>
        prev.map((s) => (s.uri === selected.uri ? { ...s, member_count: s.member_count + 1 } : s)),
      );
      if (mine) void load(null);
    } catch (e) {
      showToast((e as Error).message || "Failed to join", "error");
    }
  };

  const handleLeave = async () => {
    if (!selected) return;
    try {
      await leaveSpace(selected.uri);
      setIsMember(false);
      showToast(`Left ${selected.name}`);
      setSpaces((prev) =>
        prev.map((s) => (s.uri === selected.uri ? { ...s, member_count: Math.max(0, s.member_count - 1) } : s)),
      );
      if (mine) {
        setSelected(null);
        void load(null);
      }
    } catch (e) {
      showToast((e as Error).message || "Failed to leave", "error");
    }
  };

  const handleCreate = async () => {
    if (!newName.trim()) return;
    setCreating(true);
    try {
      const space = await createSpace({ name: newName.trim(), description: newDesc.trim() || undefined });
      showToast(`Forum “${space.name}” created`);
      setShowCreate(false);
      setNewName("");
      setNewDesc("");
      setMine(true);
      void load(null);
      await openSpace(space);
    } catch (e) {
      showToast((e as Error).message || "Failed to create forum", "error");
    } finally {
      setCreating(false);
    }
  };

  const handleSend = async () => {
    if (!activeRoom || !replyText.trim()) return;
    try {
      await sendMessage(activeRoom.uri, { text: replyText.trim() });
      setReplyText("");
      await openRoom(activeRoom);
    } catch (e) {
      showToast((e as Error).message || "Failed to post", "error");
    }
  };

  const backToList = () => {
    setSelected(null);
    setActiveRoom(null);
    setMessages([]);
  };

  return (
    <div className="forums-screen">
      <TabBar activeTab="" onTabChange={() => {}} userHandle={userHandle} />
      <div className="forums-shell">
        {!selected ? (
          <>
            <header className="forums-header">
              <div>
                <h1>🗂 Forums</h1>
                <p className="forums-sub">
                  Community forums on the AT Protocol — join a space to read and post.
                  Each forum is a <code>space.bytescape.*</code> space with room-based topics.
                </p>
              </div>
              <div className="forums-header-actions">
                <button
                  className={`forum-mine-toggle${mine ? " active" : ""}`}
                  onClick={() => setMine((v) => !v)}
                >
                  {mine ? "🌐 Browse all" : "📂 My forums"}
                </button>
                <button className="forum-create-btn" onClick={() => setShowCreate((v) => !v)}>
                  ＋ New forum
                </button>
              </div>
            </header>

            {showCreate && (
              <div className="forum-create-card">
                <h2>create a forum</h2>
                <input
                  value={newName}
                  onChange={(e) => setNewName(e.target.value)}
                  placeholder="forum name (e.g. AT Protocol Devs)"
                  maxLength={80}
                />
                <textarea
                  value={newDesc}
                  onChange={(e) => setNewDesc(e.target.value)}
                  placeholder="what is this forum about? (optional)"
                  rows={3}
                  maxLength={400}
                />
                <div className="forum-create-actions">
                  <button className="forum-cancel-btn" onClick={() => setShowCreate(false)}>Cancel</button>
                  <button className="forum-create-submit" disabled={creating || !newName.trim()} onClick={() => void handleCreate()}>
                    {creating ? "> creating…" : "> create forum"}
                  </button>
                </div>
              </div>
            )}

            {error && (
              <div className="forums-error">
                ⚠ {error}
                <button onClick={() => void load(null)}>Retry</button>
              </div>
            )}

            {loading && spaces.length === 0 ? (
              <div className="forum-grid">
                {Array.from({ length: 6 }).map((_, i) => (
                  <div key={i} className="forum-card skeleton" style={{ height: 130 }} />
                ))}
              </div>
            ) : (
              <>
                <div className="forum-grid">
                  {spaces.map((space) => (
                    <button key={space.uri} className="forum-card" onClick={() => void openSpace(space)}>
                      <div className="forum-card-top">
                        <SpaceAvatar space={space} />
                        <span className="forum-card-members">👥 {space.member_count}</span>
                      </div>
                      <div className="forum-card-title">{space.name}</div>
                      {space.description && <div className="forum-card-desc">{space.description}</div>}
                      <div className="forum-card-meta">
                        <span>by {displayHandle(space.author_handle)}</span>
                        {space.my_role && <span className="forum-my-role">{space.my_role === "owner" ? "👑 owner" : "member"}</span>}
                      </div>
                    </button>
                  ))}
                </div>

                {!loading && spaces.length === 0 && (
                  <div className="forums-empty">
                    <p>{mine ? "You haven't joined any forums yet." : "No public forums yet."}</p>
                    <span>{mine ? "Browse all forums or create your own above." : "Be the first — create a forum above."}</span>
                  </div>
                )}

                {cursor && (
                  <div className="forum-load-more-container">
                    <button className="forum-load-more" onClick={() => void load(cursor)}>Load more</button>
                  </div>
                )}
              </>
            )}
          </>
        ) : (
          /* ── Space detail ── */
          <div className="forum-detail">
            <button className="forum-back" onClick={backToList}>← Back to forums</button>
            <div className="forum-detail-header">
              <SpaceAvatar space={selected} size={52} />
              <div className="forum-detail-info">
                <h1>{selected.name}</h1>
                <p className="forums-sub">
                  by {displayHandle(selected.author_handle)} · 👥 {selected.member_count} members
                </p>
                {selected.description && <p className="forum-detail-desc">{selected.description}</p>}
              </div>
              <div className="forum-detail-actions">
                {isMember ? (
                  <button className="forum-leave-btn" onClick={() => void handleLeave()}>Leave</button>
                ) : (
                  <button className="forum-join-btn" onClick={() => void handleJoin()}>＋ Join forum</button>
                )}
              </div>
            </div>

            {!isMember ? (
              <div className="forums-empty">
                <p>Join this forum to see its topics and post.</p>
              </div>
            ) : !activeRoom ? (
              <div className="forum-rooms">
                <div className="forum-section-title">── Topics ({rooms.length}) ──</div>
                {rooms.length === 0 && (
                  <div className="forums-empty">
                    <p>No topics yet.</p>
                    <span>Topics appear here once members create rooms in this forum.</span>
                  </div>
                )}
                {rooms.map((room) => (
                  <button key={room.uri} className="forum-room-row" onClick={() => void openRoom(room)}>
                    <span className="forum-room-icon">💬</span>
                    <span className="forum-room-name">{room.name}</span>
                    {room.description && <span className="forum-room-desc">{room.description}</span>}
                    <span className="forum-room-chevron">›</span>
                  </button>
                ))}
              </div>
            ) : (
              /* ── Room thread ── */
              <div className="forum-thread">
                <button className="forum-back" onClick={() => setActiveRoom(null)}>← All topics</button>
                <div className="forum-thread-title">{activeRoom.name}</div>
                <div className="forum-thread-messages">
                  {messages.length === 0 && (
                    <div className="forums-empty">
                      <p>No replies yet — start the conversation.</p>
                    </div>
                  )}
                  {messages.map((msg) => (
                    <div key={msg.uri} className="forum-message">
                      <div className="forum-message-head">
                        <span className="forum-message-author">
                          {msg.author_display_name || displayHandle(msg.author_handle)}
                        </span>
                        <span className="forum-message-handle">@{msg.author_handle}</span>
                        <span className="forum-message-time">{formatTime(msg.created_at)}</span>
                      </div>
                      <div className="forum-message-body">{msg.content}</div>
                    </div>
                  ))}
                </div>
                <div className="forum-reply-box">
                  <textarea
                    value={replyText}
                    onChange={(e) => setReplyText(e.target.value)}
                    placeholder={`Reply in #${activeRoom.name}…`}
                    rows={2}
                    maxLength={1000}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && !e.shiftKey) {
                        e.preventDefault();
                        void handleSend();
                      }
                    }}
                  />
                  <button
                    className="forum-reply-send"
                    disabled={!replyText.trim()}
                    onClick={() => void handleSend()}
                  >
                    {"> post reply"}
                  </button>
                </div>
              </div>
            )}
          </div>
        )}
      </div>
      <MobileNav />
    </div>
  );
}

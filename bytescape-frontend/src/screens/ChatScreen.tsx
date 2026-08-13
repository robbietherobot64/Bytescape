/**
 * ChatScreen — 1:1 DMs + group chat (FR-19 + FR-20, BYTES-63).
 *
 * Two layers (AD-01d):
 *   DMs    — Bluesky chat client (`chat.bsky.convo.*`, proxied by the
 *            backend). Split-panel: conversation list + message view;
 *            mobile collapses to a drill-down. Requires a linked Bluesky
 *            account — the screen shows an upsell otherwise.
 *   Groups — Roomy-style spaces (space.bytescape.*): Space → Room →
 *            Message with reply_to threads. Create/join spaces, rooms,
 *            threaded messages, member roles.
 *
 * Screen spec: wiki/design/screens/chat-dms.md (v2). Stack: React 19 +
 * Vite + TS, custom DOM event bus (bytescape:toast).
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { TabBar } from "../components/feed/TabBar";
import { MobileNav } from "../components/feed/MobileNav";
import { displayHandle, formatTime } from "../lib/format";
import {
  listConvos,
  createConvo,
  getConvoMessages,
  sendDm,
  markConvoRead,
  muteConvo,
  unmuteConvo,
  leaveConvo,
  listSpaces,
  createSpace,
  getSpace,
  updateSpace,
  deleteSpace,
  joinSpace,
  leaveSpace,
  listMembers,
  updateMemberRole,
  createRoom,
  updateRoom,
  deleteRoom,
  listMessages,
  sendMessage,
  updateMessage,
  deleteMessage,
  type ChatConvo,
  type ChatMessageView,
  type SpaceEntry,
  type RoomEntry,
  type MessageEntry,
  type MemberEntry,
} from "../lib/chat-api";

// ── Shared helpers ─────────────────────────────────────────────────

function showToast(text: string, type: "success" | "error" = "success") {
  document.dispatchEvent(new CustomEvent("bytescape:toast", { detail: { text, type } }));
}

/** Avatar: image when available, else the initial in a retro square. */
function Avatar({
  src,
  name,
  size = 40,
}: {
  src?: string | null;
  name: string;
  size?: number;
}) {
  const initial = (name.trim().replace(/^@/, "")[0] ?? "?").toUpperCase();
  return (
    <span
      className="chat-avatar"
      style={{ width: size, height: size, fontSize: size * 0.45 }}
      aria-hidden="true"
    >
      {src ? <img src={src} alt="" /> : initial}
    </span>
  );
}

/** The other participant in a 1:1 convo. */
function convoPeer(convo: ChatConvo, viewerDid?: string | null): ChatConvo["members"][number] | undefined {
  const peers = convo.members.filter((m) => m.did !== viewerDid);
  return peers[0];
}

function peerName(convo: ChatConvo, viewerDid?: string | null): string {
  const peer = convoPeer(convo, viewerDid);
  if (!peer) return "Unknown";
  return peer.displayName ?? peer.handle ?? peer.did;
}

function peerAvatar(convo: ChatConvo, viewerDid?: string | null): string | null {
  return convoPeer(convo, viewerDid)?.avatar ?? null;
}

function formatClock(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  return d.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
}

/** Date separator label: Today / Yesterday / Aug 10. */
function dateLabel(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  const now = new Date();
  const startOfDay = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const diffDays = Math.round((startOfDay(now) - startOfDay(d)) / 86_400_000);
  if (diffDays === 0) return "Today";
  if (diffDays === 1) return "Yesterday";
  return d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

// ── DMs: conversation list item ────────────────────────────────────

function ConversationItem({
  convo,
  active,
  viewerDid,
  onClick,
}: {
  convo: ChatConvo;
  active: boolean;
  viewerDid?: string | null;
  onClick: () => void;
}) {
  const name = peerName(convo, viewerDid);
  const last = convo.lastMessage?.text;
  const preview = last ? last.slice(0, 80) : "No messages yet";
  return (
    <button
      className={`chat-convo-item${active ? " active" : ""}`}
      onClick={onClick}
      role="option"
      aria-selected={active}
      aria-label={`${name}: ${preview}, ${convo.unreadCount} unread`}
    >
      <Avatar src={peerAvatar(convo, viewerDid)} name={name} />
      <span className="chat-convo-main">
        <span className="chat-convo-name">{name}</span>
        <span className="chat-convo-preview">{preview}</span>
      </span>
      <span className="chat-convo-meta">
        {convo.lastMessage && <span className="chat-convo-time">{formatTime(convo.lastMessage.sentAt)}</span>}
        {convo.unreadCount > 0 && (
          <span className="chat-convo-unread">{convo.unreadCount > 9 ? "9+" : convo.unreadCount}</span>
        )}
      </span>
    </button>
  );
}

// ── DMs: new chat modal (search by handle/DID) ─────────────────────

function NewChatModal({
  onClose,
  onCreated,
}: {
  onClose: () => void;
  onCreated: (convo: ChatConvo) => void;
}) {
  const [value, setValue] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const start = async () => {
    const raw = value.trim();
    if (!raw || busy) return;
    setBusy(true);
    setError(null);
    try {
      // Handles resolve through the local AppView; DIDs pass straight through.
      let member = raw;
      if (!raw.startsWith("did:")) {
        const handle = raw.replace(/^@/, "").toLowerCase();
        const resp = await fetch(`/xrpc/com.bytescape.appview.resolveDid?handle=${encodeURIComponent(handle)}`, {
          headers: { Authorization: `Bearer ${localStorage.getItem("bytescape_access_token") ?? ""}` },
        });
        if (!resp.ok) throw new Error(`Could not resolve "${raw}" — check the handle`);
        const data = await resp.json();
        member = data.did as string;
      }
      const { convo } = await createConvo([member]);
      onCreated(convo);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Failed to start chat");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="chat-modal-backdrop" onClick={onClose} role="presentation">
      <div className="chat-modal" role="dialog" aria-label="Start a new conversation" onClick={(e) => e.stopPropagation()}>
        <div className="chat-modal-head">
          <h2>NEW CHAT</h2>
          <button className="chat-modal-close" onClick={onClose} aria-label="Close">✕</button>
        </div>
        <p className="chat-modal-hint">Enter a Bluesky handle (e.g. alice.bsky.social) or DID.</p>
        <input
          className="chat-modal-input"
          value={value}
          onChange={(e) => setValue(e.target.value)}
          placeholder="> alice.bsky.social"
          onKeyDown={(e) => e.key === "Enter" && void start()}
          aria-label="Search by handle or DID"
          autoFocus
        />
        {error && <p className="chat-modal-error">{error}</p>}
        <button className="chat-modal-primary" disabled={!value.trim() || busy} onClick={() => void start()}>
          {busy ? "STARTING…" : "> START CHAT"}
        </button>
      </div>
    </div>
  );
}

// ── DMs: message bubbles + chat view ───────────────────────────────

function MessageBubble({
  message,
  isOwn,
  showAvatar,
  avatarSrc,
  peerName,
}: {
  message: ChatMessageView;
  isOwn: boolean;
  showAvatar: boolean;
  avatarSrc?: string | null;
  peerName: string;
}) {
  return (
    <div className={`chat-bubble-row${isOwn ? " own" : ""}`}>
      {!isOwn && showAvatar && <Avatar src={avatarSrc} name={peerName} size={28} />}
      <div className="chat-bubble-wrap">
        {!isOwn && showAvatar && <span className="chat-bubble-author">{peerName}</span>}
        <div className="chat-bubble">
          <p>{message.text}</p>
          <span className="chat-bubble-time">{formatClock(message.sentAt)}</span>
        </div>
      </div>
    </div>
  );
}

function DmChatView({
  convo,
  viewerDid,
  onBack,
  onConvoChange,
}: {
  convo: ChatConvo;
  viewerDid?: string | null;
  onBack: () => void;
  onConvoChange: (convo: ChatConvo) => void;
}) {
  const [messages, setMessages] = useState<ChatMessageView[]>([]);
  const [loading, setLoading] = useState(true);
  const [sending, setSending] = useState(false);
  const [draft, setDraft] = useState("");
  const [menuOpen, setMenuOpen] = useState(false);
  const listRef = useRef<HTMLDivElement>(null);
  const name = peerName(convo, viewerDid);

  const load = useCallback(async () => {
    try {
      const data = await getConvoMessages(convo.id, { limit: 50 });
      setMessages(data.messages);
    } catch (e) {
      showToast(e instanceof Error ? e.message : "Could not load messages", "error");
    } finally {
      setLoading(false);
    }
  }, [convo.id]);

  useEffect(() => {
    setLoading(true);
    void load();
    const timer = setInterval(() => void load(), 15_000);
    return () => clearInterval(timer);
  }, [load]);

  useEffect(() => {
    if (convo.unreadCount > 0) {
      const lastId = messages[0]?.id;
      markConvoRead(convo.id, lastId)
        .then(() => onConvoChange({ ...convo, unreadCount: 0 }))
        .catch(() => {});
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [messages.length, convo.id]);

  useEffect(() => {
    listRef.current?.scrollTo({ top: listRef.current.scrollHeight });
  }, [messages.length]);

  const send = async () => {
    const text = draft.trim();
    if (!text || sending) return;
    setSending(true);
    try {
      const { message } = await sendDm(convo.id, text);
      setMessages((prev) => [message, ...prev]);
      setDraft("");
    } catch (e) {
      showToast(e instanceof Error ? e.message : "Failed to send", "error");
    } finally {
      setSending(false);
    }
  };

  const toggleMute = async () => {
    setMenuOpen(false);
    try {
      if (convo.muted) {
        await unmuteConvo(convo.id);
        onConvoChange({ ...convo, muted: false });
        showToast("Conversation unmuted");
      } else {
        await muteConvo(convo.id);
        onConvoChange({ ...convo, muted: true });
        showToast("Conversation muted");
      }
    } catch (e) {
      showToast(e instanceof Error ? e.message : "Mute failed", "error");
    }
  };

  const leave = async () => {
    setMenuOpen(false);
    try {
      await leaveConvo(convo.id);
      showToast("Left conversation");
      onBack();
    } catch (e) {
      showToast(e instanceof Error ? e.message : "Leave failed", "error");
    }
  };

  let lastDate = "";

  return (
    <div className="chat-view">
      <header className="chat-view-header">
        <button className="chat-back" onClick={onBack} aria-label="Back">←</button>
        <Avatar src={peerAvatar(convo, viewerDid)} name={name} size={32} />
        <span className="chat-view-title">{name}</span>
        <div className="chat-view-menu-wrap">
          <button className="chat-view-menu" onClick={() => setMenuOpen((v) => !v)} aria-label="Conversation menu">⋯</button>
          {menuOpen && (
            <div className="chat-view-popover">
              <button onClick={() => void toggleMute()}>
                {convo.muted ? "Unmute conversation" : "Mute conversation"}
              </button>
              <button onClick={() => void leave()}>Leave conversation</button>
            </div>
          )}
        </div>
      </header>

      <div className="chat-messages" ref={listRef} role="log" aria-live="polite">
        {loading && <p className="chat-empty">Loading messages…</p>}
        {!loading && messages.length === 0 && <p className="chat-empty">No messages yet. Say hello!</p>}
        {messages.map((m, i) => {
          const label = dateLabel(m.sentAt);
          const showDate = label !== lastDate;
          lastDate = label;
          const prev = messages[i + 1];
          const showAvatar = !prev || prev.sender?.did !== m.sender?.did;
          return (
            <div key={m.id}>
              {showDate && <div className="chat-date-sep">{label}</div>}
              <MessageBubble
                message={m}
                isOwn={m.sender?.did === viewerDid}
                showAvatar={showAvatar}
                avatarSrc={peerAvatar(convo, viewerDid)}
                peerName={name}
              />
            </div>
          );
        })}
      </div>

      <div className="chat-composer">
        <textarea
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              void send();
            }
          }}
          placeholder="> Type a message..."
          aria-label="Message input"
          rows={1}
        />
        <button className="chat-send" onClick={() => void send()} disabled={!draft.trim() || sending} aria-label="Send message">
          {sending ? "…" : "Send"}
        </button>
      </div>
    </div>
  );
}

// ── Groups: spaces list ────────────────────────────────────────────

function SpaceItem({
  space,
  active,
  onClick,
}: {
  space: SpaceEntry;
  active: boolean;
  onClick: () => void;
}) {
  return (
    <button className={`chat-space-item${active ? " active" : ""}`} onClick={onClick}>
      <Avatar src={null} name={space.name} />
      <span className="chat-space-main">
        <span className="chat-space-name">{space.name}</span>
        <span className="chat-space-meta">
          {space.member_count} member{space.member_count === 1 ? "" : "s"}
          {space.my_role ? ` · ${space.my_role}` : ""}
        </span>
      </span>
    </button>
  );
}

// ── Groups: room message with thread reply + actions ───────────────

function RoomMessageRow({
  message,
  isOwn,
  onReply,
  onDelete,
  onEdit,
}: {
  message: MessageEntry;
  isOwn: boolean;
  onReply: (m: MessageEntry) => void;
  onDelete: (m: MessageEntry) => void;
  onEdit: (m: MessageEntry) => void;
}) {
  const [menu, setMenu] = useState(false);
  const author = message.author_display_name ?? displayHandle(message.author_handle ?? message.author_did);
  return (
    <div className={`room-msg${isOwn ? " own" : ""}`}>
      {message.reply_to && (
        <button className="room-msg-reply-ref" onClick={() => onReply(message)} title="In reply to">
          ↳ {message.reply_preview ?? "…"}
        </button>
      )}
      <div className="room-msg-main">
        <Avatar src={message.author_avatar_url} name={author} size={28} />
        <div className="room-msg-body">
          <p className="room-msg-meta">
            <span className="room-msg-author">{author}</span>
            <span className="room-msg-time">{formatTime(message.created_at)}</span>
          </p>
          <p className="room-msg-text">{message.content}</p>
        </div>
        <div className="room-msg-menu-wrap">
          <button className="room-msg-menu" onClick={() => setMenu((v) => !v)} aria-label="Message actions">⋯</button>
          {menu && (
            <div className="room-msg-popover">
              <button onClick={() => { setMenu(false); onReply(message); }}>Reply</button>
              {isOwn && (
                <>
                  <button onClick={() => { setMenu(false); onEdit(message); }}>Edit</button>
                  <button className="danger" onClick={() => { setMenu(false); onDelete(message); }}>Delete</button>
                </>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

// ── Groups: room view (messages + composer) ────────────────────────

function RoomView({
  room,
  viewerDid,
  onBack,
}: {
  room: RoomEntry;
  viewerDid: string;
  onBack: () => void;
}) {
  const [messages, setMessages] = useState<MessageEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [sending, setSending] = useState(false);
  const [draft, setDraft] = useState("");
  const [replyTo, setReplyTo] = useState<MessageEntry | null>(null);
  const [editing, setEditing] = useState<MessageEntry | null>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const load = useCallback(async () => {
    try {
      const data = await listMessages(room.uri, { limit: 50 });
      setMessages(data.messages);
    } catch (e) {
      showToast(e instanceof Error ? e.message : "Could not load messages", "error");
    } finally {
      setLoading(false);
    }
  }, [room.uri]);

  useEffect(() => {
    setLoading(true);
    void load();
    const timer = setInterval(() => void load(), 15_000);
    return () => clearInterval(timer);
  }, [load]);

  useEffect(() => {
    listRef.current?.scrollTo({ top: listRef.current.scrollHeight });
  }, [messages.length]);

  const send = async () => {
    const text = draft.trim();
    if (!text || sending) return;
    setSending(true);
    try {
      if (editing) {
        await updateMessage(editing.uri, text);
        setMessages((prev) => prev.map((m) => (m.uri === editing.uri ? { ...m, content: text } : m)));
        setEditing(null);
      } else {
        const msg = await sendMessage(room.uri, { text, reply_to: replyTo?.uri });
        setMessages((prev) => [msg, ...prev]);
        setReplyTo(null);
      }
      setDraft("");
    } catch (e) {
      showToast(e instanceof Error ? e.message : "Failed to send", "error");
    } finally {
      setSending(false);
    }
  };

  const remove = async (m: MessageEntry) => {
    try {
      await deleteMessage(m.uri);
      setMessages((prev) => prev.filter((x) => x.uri !== m.uri));
      showToast("Message deleted");
    } catch (e) {
      showToast(e instanceof Error ? e.message : "Delete failed", "error");
    }
  };

  const startEdit = (m: MessageEntry) => {
    setEditing(m);
    setDraft(m.content);
  };

  return (
    <div className="chat-view">
      <header className="chat-view-header">
        <button className="chat-back" onClick={onBack} aria-label="Back">←</button>
        <span className="chat-view-title"># {room.name}</span>
        <span className="chat-view-sub">space room</span>
      </header>

      <div className="chat-messages room-messages" ref={listRef} role="log" aria-live="polite">
        {loading && <p className="chat-empty">Loading messages…</p>}
        {!loading && messages.length === 0 && <p className="chat-empty">No messages yet. Start the conversation!</p>}
        {messages.map((m) => (
          <RoomMessageRow
            key={m.uri}
            message={m}
            isOwn={m.author_did === viewerDid}
            onReply={setReplyTo}
            onDelete={(mm) => void remove(mm)}
            onEdit={startEdit}
          />
        ))}
      </div>

      {(replyTo || editing) && (
        <div className="chat-reply-bar">
          <span>
            {editing
              ? `✎ Editing your message`
              : `↳ Replying to ${replyTo!.author_display_name ?? displayHandle(replyTo!.author_handle ?? replyTo!.author_did)}`}
          </span>
          <button
            onClick={() => {
              setReplyTo(null);
              setEditing(null);
              setDraft("");
            }}
            aria-label="Cancel reply"
          >
            ✕
          </button>
        </div>
      )}

      <div className="chat-composer">
        <textarea
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              void send();
            }
          }}
          placeholder="> Type a message..."
          aria-label="Message input"
          rows={1}
        />
        <button className="chat-send" onClick={() => void send()} disabled={!draft.trim() || sending} aria-label="Send message">
          {sending ? "…" : editing ? "Save" : "Send"}
        </button>
      </div>
    </div>
  );
}

// ── Groups: space detail (rooms + members) ─────────────────────────

function SpaceDetail({
  space,
  onBack,
  onOpenRoom,
}: {
  space: SpaceEntry;
  onBack: () => void;
  onOpenRoom: (room: RoomEntry) => void;
}) {
  const [detail, setDetail] = useState<{ rooms: RoomEntry[]; is_member: boolean } | null>(null);
  const [members, setMembers] = useState<MemberEntry[]>([]);
  const [showMembers, setShowMembers] = useState(false);
  const [newRoom, setNewRoom] = useState(false);
  const [roomName, setRoomName] = useState("");
  const [editName, setEditName] = useState(false);
  const [name, setName] = useState(space.name);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    try {
      const d = await getSpace(space.uri);
      setDetail({ rooms: d.rooms, is_member: d.is_member });
    } catch (e) {
      showToast(e instanceof Error ? e.message : "Could not load space", "error");
    }
  }, [space.uri]);

  useEffect(() => {
    void load();
  }, [load]);

  const loadRoster = async () => {
    setShowMembers((v) => !v);
    if (!showMembers) {
      try {
        const m = await listMembers(space.uri);
        setMembers(m.members);
      } catch (e) {
        showToast(e instanceof Error ? e.message : "Could not load members", "error");
      }
    }
  };

  const create = async () => {
    const rname = roomName.trim();
    if (!rname || busy) return;
    setBusy(true);
    try {
      const room = await createRoom(space.uri, { name: rname });
      setDetail((d) => (d ? { ...d, rooms: [...d.rooms, room] } : d));
      setRoomName("");
      setNewRoom(false);
    } catch (e) {
      showToast(e instanceof Error ? e.message : "Create room failed", "error");
    } finally {
      setBusy(false);
    }
  };

  const saveName = async () => {
    const trimmed = name.trim();
    if (!trimmed || busy) return;
    setBusy(true);
    try {
      const updated = await updateSpace(space.uri, { name: trimmed });
      showToast("Space updated");
      setName(updated.name);
      setEditName(false);
    } catch (e) {
      showToast(e instanceof Error ? e.message : "Update failed", "error");
    } finally {
      setBusy(false);
    }
  };

  const destroy = async () => {
    if (!window.confirm(`Delete space "${space.name}"? This removes all rooms and messages.`)) return;
    try {
      await deleteSpace(space.uri);
      showToast("Space deleted");
      onBack();
    } catch (e) {
      showToast(e instanceof Error ? e.message : "Delete failed", "error");
    }
  };

  const doJoin = async () => {
    try {
      await joinSpace(space.uri);
      showToast(`Joined ${space.name}`);
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : "Join failed", "error");
    }
  };

  const doLeave = async () => {
    try {
      await leaveSpace(space.uri);
      showToast("Left space");
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : "Leave failed", "error");
    }
  };

  const setRole = async (m: MemberEntry, role: string) => {
    try {
      await updateMemberRole(space.uri, m.member_did, role);
      setMembers((prev) => prev.map((x) => (x.member_did === m.member_did ? { ...x, role } : x)));
    } catch (e) {
      showToast(e instanceof Error ? e.message : "Role update failed", "error");
    }
  };

  const isMember = detail?.is_member ?? false;
  const canManage = space.my_role === "owner" || space.my_role === "admin";

  return (
    <div className="chat-view">
      <header className="chat-view-header">
        <button className="chat-back" onClick={onBack} aria-label="Back">←</button>
        <Avatar src={null} name={space.name} size={32} />
        <span className="chat-view-title">{space.name}</span>
        {canManage && (
          <div className="chat-view-menu-wrap">
            <button className="chat-view-menu" onClick={() => setEditName((v) => !v)} aria-label="Edit space">✎</button>
          </div>
        )}
      </header>

      <div className="space-detail">
        {editName && (
          <div className="space-edit-row">
            <input value={name} onChange={(e) => setName(e.target.value)} aria-label="Space name" />
            <button onClick={() => void saveName()} disabled={busy}>Save</button>
            <button onClick={() => { setEditName(false); setName(space.name); }}>Cancel</button>
          </div>
        )}
        <p className="space-detail-desc">{space.description || "No description."}</p>
        <p className="space-detail-meta">
          {space.member_count} members · created {formatTime(space.created_at)}
          {space.my_role ? ` · your role: ${space.my_role}` : ""}
        </p>

        <div className="space-detail-actions">
          {isMember ? (
            <>
              <button className="chat-space-btn" onClick={() => setNewRoom((v) => !v)}>+ NEW ROOM</button>
              <button className="chat-space-btn ghost" onClick={() => void loadRoster()}>
                {showMembers ? "HIDE MEMBERS" : "MEMBERS"}
              </button>
              {space.my_role !== "owner" && (
                <button className="chat-space-btn danger" onClick={() => void doLeave()}>LEAVE</button>
              )}
              {space.my_role === "owner" && (
                <button className="chat-space-btn danger" onClick={() => void destroy()}>DELETE SPACE</button>
              )}
            </>
          ) : (
            <button className="chat-space-btn" onClick={() => void doJoin()}>+ JOIN SPACE</button>
          )}
        </div>

        {newRoom && (
          <div className="space-edit-row">
            <input
              value={roomName}
              onChange={(e) => setRoomName(e.target.value)}
              placeholder="> room name"
              aria-label="Room name"
              onKeyDown={(e) => e.key === "Enter" && void create()}
            />
            <button onClick={() => void create()} disabled={busy}>Create</button>
            <button onClick={() => setNewRoom(false)}>Cancel</button>
          </div>
        )}

        {showMembers && (
          <div className="space-members">
            <h4 className="chat-section-title">MEMBERS</h4>
            {members.map((m) => (
              <div key={m.member_did} className="space-member-row">
                <Avatar src={m.avatar_url} name={m.display_name ?? m.handle} size={28} />
                <span className="space-member-name">{m.display_name ?? displayHandle(m.handle)}</span>
                {canManage && m.member_did !== space.author_did ? (
                  <select
                    className="space-member-role"
                    value={m.role}
                    onChange={(e) => void setRole(m, e.target.value)}
                    aria-label={`Role for ${m.handle}`}
                  >
                    <option value="member">member</option>
                    <option value="admin">admin</option>
                  </select>
                ) : (
                  <span className="space-member-role static">{m.role}</span>
                )}
              </div>
            ))}
          </div>
        )}

        {isMember && (
          <div className="space-rooms">
            <h4 className="chat-section-title">ROOMS</h4>
            {detail && detail.rooms.length === 0 && <p className="chat-empty">No rooms yet.</p>}
            {detail?.rooms.map((r) => (
              <RoomRowControl
                key={r.uri}
                room={r}
                canManage={canManage}
                onOpen={() => onOpenRoom(r)}
                onRenamed={(updated) =>
                  setDetail((d) =>
                    d ? { ...d, rooms: d.rooms.map((x) => (x.uri === updated.uri ? updated : x)) } : d
                  )
                }
                onDeleted={(uri) =>
                  setDetail((d) => (d ? { ...d, rooms: d.rooms.filter((x) => x.uri !== uri) } : d))
                }
              />
            ))}
          </div>
        )}
      </div>
    </div>
  );
}

/** One room row: open on click; ⋯ menu (rename/delete) for managers. */
function RoomRowControl({
  room,
  canManage,
  onOpen,
  onRenamed,
  onDeleted,
}: {
  room: RoomEntry;
  canManage: boolean;
  onOpen: () => void;
  onRenamed: (r: RoomEntry) => void;
  onDeleted: (uri: string) => void;
}) {
  const [menu, setMenu] = useState(false);
  const [editing, setEditing] = useState(false);
  const [name, setName] = useState(room.name);
  const [busy, setBusy] = useState(false);

  const save = async () => {
    const trimmed = name.trim();
    if (!trimmed || busy) return;
    setBusy(true);
    try {
      const updated = await updateRoom(room.uri, { name: trimmed });
      onRenamed(updated);
      setEditing(false);
      showToast("Room updated");
    } catch (e) {
      showToast(e instanceof Error ? e.message : "Update failed", "error");
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    if (!window.confirm(`Delete room "#${room.name}"? All messages are removed.`)) return;
    setMenu(false);
    try {
      await deleteRoom(room.uri);
      onDeleted(room.uri);
      showToast("Room deleted");
    } catch (e) {
      showToast(e instanceof Error ? e.message : "Delete failed", "error");
    }
  };

  if (editing) {
    return (
      <div className="space-edit-row">
        <input
          value={name}
          onChange={(e) => setName(e.target.value)}
          aria-label="Room name"
          onKeyDown={(e) => e.key === "Enter" && void save()}
        />
        <button onClick={() => void save()} disabled={busy}>Save</button>
        <button onClick={() => { setEditing(false); setName(room.name); }}>Cancel</button>
      </div>
    );
  }

  return (
    <div className="space-room-row-wrap">
      <button className="space-room-row" onClick={onOpen}>
        <span className="space-room-hash">#</span>
        <span className="space-room-name">{room.name}</span>
        {room.description && <span className="space-room-desc">{room.description}</span>}
      </button>
      {canManage && (
        <div className="room-msg-menu-wrap">
          <button className="room-msg-menu visible" onClick={() => setMenu((v) => !v)} aria-label={`Actions for ${room.name}`}>⋯</button>
          {menu && (
            <div className="room-msg-popover">
              <button onClick={() => { setMenu(false); setEditing(true); }}>Rename</button>
              <button className="danger" onClick={() => void remove()}>Delete</button>
            </div>
          )}
        </div>
      )}
    </div>
  );
}

// ── Groups: space list + create modal ──────────────────────────────

function CreateSpaceModal({
  onClose,
  onCreated,
}: {
  onClose: () => void;
  onCreated: (s: SpaceEntry) => void;
}) {
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [handle, setHandle] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const create = async () => {
    if (!name.trim() || busy) return;
    setBusy(true);
    setError(null);
    try {
      const space = await createSpace({
        name: name.trim(),
        description: description.trim() || undefined,
        handle: handle.trim() || undefined,
      });
      onCreated(space);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Create failed");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="chat-modal-backdrop" onClick={onClose} role="presentation">
      <div className="chat-modal" role="dialog" aria-label="Create a space" onClick={(e) => e.stopPropagation()}>
        <div className="chat-modal-head">
          <h2>NEW SPACE</h2>
          <button className="chat-modal-close" onClick={onClose} aria-label="Close">✕</button>
        </div>
        <input className="chat-modal-input" value={name} onChange={(e) => setName(e.target.value)} placeholder="> space name" aria-label="Space name" autoFocus />
        <input className="chat-modal-input" value={description} onChange={(e) => setDescription(e.target.value)} placeholder="> description" aria-label="Space description" />
        <input className="chat-modal-input" value={handle} onChange={(e) => setHandle(e.target.value)} placeholder="> handle (optional)" aria-label="Space handle" />
        {error && <p className="chat-modal-error">{error}</p>}
        <button className="chat-modal-primary" disabled={!name.trim() || busy} onClick={() => void create()}>
          {busy ? "CREATING…" : "> CREATE SPACE"}
        </button>
      </div>
    </div>
  );
}

// ── Screen shell ───────────────────────────────────────────────────

export function ChatScreen({ userHandle, viewerDid }: { userHandle: string; viewerDid?: string | null }) {
  const navigate = useNavigate();
  const [mode, setMode] = useState<"dms" | "groups">("dms");

  // DMs state
  const [convos, setConvos] = useState<ChatConvo[]>([]);
  const [selectedConvo, setSelectedConvo] = useState<ChatConvo | null>(null);
  const [convosLoading, setConvosLoading] = useState(true);
  const [convosError, setConvosError] = useState<string | null>(null);
  const [dmUpsell, setDmUpsell] = useState(false);
  const [newChatOpen, setNewChatOpen] = useState(false);

  // Groups state
  const [spaces, setSpaces] = useState<SpaceEntry[]>([]);
  const [spacesLoading, setSpacesLoading] = useState(true);
  const [browse, setBrowse] = useState(false);
  const [selectedSpace, setSelectedSpace] = useState<SpaceEntry | null>(null);
  const [selectedRoom, setSelectedRoom] = useState<RoomEntry | null>(null);
  const [createSpaceOpen, setCreateSpaceOpen] = useState(false);

  const loadConvos = useCallback(async () => {
    try {
      const data = await listConvos({ limit: 50 });
      setConvos(data.convos);
      setConvosError(null);
      setDmUpsell(false);
    } catch (e) {
      const msg = e instanceof Error ? e.message : "Could not load conversations";
      if (/Connect a Bluesky account/i.test(msg)) {
        setDmUpsell(true);
      } else {
        setConvosError(msg);
      }
    } finally {
      setConvosLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadConvos();
    const timer = setInterval(() => void loadConvos(), 30_000);
    return () => clearInterval(timer);
  }, [loadConvos]);

  const loadSpaces = useCallback(async () => {
    try {
      const data = await listSpaces({ mine: !browse, limit: 50 });
      setSpaces(data.spaces);
    } catch (e) {
      showToast(e instanceof Error ? e.message : "Could not load spaces", "error");
    } finally {
      setSpacesLoading(false);
    }
  }, [browse]);

  useEffect(() => {
    setSpacesLoading(true);
    void loadSpaces();
  }, [loadSpaces]);

  const openConvo = (convo: ChatConvo) => {
    setSelectedConvo(convo);
    // Refresh the list entry once opened (read state).
    setConvos((prev) => prev.map((c) => (c.id === convo.id ? { ...c, unreadCount: 0 } : c)));
  };

  const openSpace = async (space: SpaceEntry) => {
    setSelectedRoom(null);
    setSelectedSpace(space);
  };

  const backToSpaces = () => setSelectedSpace(null);
  const backToRooms = () => setSelectedRoom(null);
  const backToConvos = () => setSelectedConvo(null);

  const mobileViewOpen = mode === "dms" ? !!selectedConvo : !!selectedRoom || !!selectedSpace;

  return (
    <div className="chat-screen">
      <TabBar activeTab="chat" onTabChange={() => {}} userHandle={userHandle} />

      <div className="chat-shell">
        <header className="chat-header">
          <h1>💬 Chat</h1>
          <div className="chat-mode-tabs" role="tablist" aria-label="Chat mode">
            <button
              role="tab"
              aria-selected={mode === "dms"}
              className={`chat-mode-tab${mode === "dms" ? " active" : ""}`}
              onClick={() => { setMode("dms"); setSelectedConvo(null); }}
            >
              DMs
            </button>
            <button
              role="tab"
              aria-selected={mode === "groups"}
              className={`chat-mode-tab${mode === "groups" ? " active" : ""}`}
              onClick={() => { setMode("groups"); setSelectedSpace(null); setSelectedRoom(null); }}
            >
              Groups
            </button>
          </div>
        </header>

        {mode === "dms" && (
          <div className={`chat-layout${mobileViewOpen ? " mobile-open" : ""}`}>
            <aside className="chat-list-panel">
              <div className="chat-list-head">
                <span className="chat-list-title">CHATS</span>
                <button className="chat-new-btn" onClick={() => setNewChatOpen(true)} aria-label="New chat">+</button>
              </div>
              {dmUpsell ? (
                <div className="chat-upsell">
                  <p>🔒 DMs go through Bluesky's chat service.</p>
                  <p className="chat-upsell-sub">Connect a Bluesky account to start messaging.</p>
                  <button className="chat-upsell-btn" onClick={() => navigate("/settings")}>{">> CONNECT BLUESKY"}</button>
                </div>
              ) : convosLoading ? (
                <div className="chat-skeleton-list">
                  {Array.from({ length: 4 }, (_, i) => <div key={i} className="skeleton chat-convo-skeleton" />)}
                </div>
              ) : convosError ? (
                <div className="chat-empty-state">
                  <p>⚠ Could not load conversations</p>
                  <button className="chat-upsell-btn" onClick={() => void loadConvos()}>{">> RETRY"}</button>
                </div>
              ) : convos.length === 0 ? (
                <div className="chat-empty-state">
                  <p>No conversations yet. Start a chat with someone you follow.</p>
                  <button className="chat-upsell-btn" onClick={() => setNewChatOpen(true)}>{">> START A CHAT"}</button>
                </div>
              ) : (
                <div className="chat-convo-list" role="listbox" aria-label="Conversations">
                  {convos.map((c) => (
                    <ConversationItem
                      key={c.id}
                      convo={c}
                      active={selectedConvo?.id === c.id}
                      viewerDid={viewerDid}
                      onClick={() => openConvo(c)}
                    />
                  ))}
                </div>
              )}
            </aside>

            <section className="chat-detail-panel">
              {selectedConvo ? (
                <DmChatView
                  convo={selectedConvo}
                  viewerDid={viewerDid}
                  onBack={backToConvos}
                  onConvoChange={setSelectedConvo}
                />
              ) : (
                <div className="chat-empty-state center">
                  <p>Select a conversation to start chatting</p>
                </div>
              )}
            </section>
          </div>
        )}

        {mode === "groups" && (
          <div className={`chat-layout${mobileViewOpen ? " mobile-open" : ""}`}>
            <aside className="chat-list-panel">
              <div className="chat-list-head">
                <span className="chat-list-title">SPACES</span>
                <button className="chat-new-btn" onClick={() => setCreateSpaceOpen(true)} aria-label="New space">+</button>
              </div>
              <div className="chat-browse-toggle" role="group" aria-label="Space scope">
                <button className={!browse ? "active" : ""} onClick={() => setBrowse(false)}>MINE</button>
                <button className={browse ? "active" : ""} onClick={() => setBrowse(true)}>BROWSE</button>
              </div>
              {spacesLoading ? (
                <div className="chat-skeleton-list">
                  {Array.from({ length: 4 }, (_, i) => <div key={i} className="skeleton chat-convo-skeleton" />)}
                </div>
              ) : spaces.length === 0 ? (
                <div className="chat-empty-state">
                  <p>{browse ? "No public spaces yet." : "You're not in any spaces yet."}</p>
                  <button className="chat-upsell-btn" onClick={() => setCreateSpaceOpen(true)}>{">> CREATE A SPACE"}</button>
                </div>
              ) : (
                <div className="chat-convo-list">
                  {spaces.map((s) => (
                    <SpaceItem key={s.uri} space={s} active={selectedSpace?.uri === s.uri} onClick={() => void openSpace(s)} />
                  ))}
                </div>
              )}
            </aside>

            <section className="chat-detail-panel">
              {selectedRoom ? (
                <RoomView room={selectedRoom} viewerDid={viewerDid ?? ""} onBack={backToRooms} />
              ) : selectedSpace ? (
                <SpaceDetail
                  space={selectedSpace}
                  onBack={backToSpaces}
                  onOpenRoom={(r) => setSelectedRoom(r)}
                />
              ) : (
                <div className="chat-empty-state center">
                  <p>Select a space to open its rooms</p>
                </div>
              )}
            </section>
          </div>
        )}
      </div>

      <MobileNav />

      {newChatOpen && (
        <NewChatModal
          onClose={() => setNewChatOpen(false)}
          onCreated={(convo) => {
            setNewChatOpen(false);
            setConvos((prev) => [convo, ...prev.filter((c) => c.id !== convo.id)]);
            setSelectedConvo(convo);
          }}
        />
      )}
      {createSpaceOpen && (
        <CreateSpaceModal
          onClose={() => setCreateSpaceOpen(false)}
          onCreated={(space) => {
            setCreateSpaceOpen(false);
            setBrowse(false);
            setSpaces((prev) => [space, ...prev.filter((s) => s.uri !== space.uri)]);
            setSelectedSpace(space);
          }}
        />
      )}
    </div>
  );
}

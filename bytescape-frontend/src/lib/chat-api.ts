/**
 * Chat API layer (FR-19 + FR-20, BYTES-63).
 *
 * Two layers (AD-01d):
 *   DMs     — 1:1 direct messages proxied to Bluesky's chat service
 *             (`chat.bsky.convo.*`). Bytescape acts as a chat client; the
 *             server forwards the user's Bluesky OAuth token and passes the
 *             service's responses through verbatim (chat.bsky.convo.defs
 *             shapes). Requires a linked Bluesky account (FR-27).
 *   Groups  — Roomy-style group chat via `space.bytescape.*` lexicons
 *             (Space → Room → Message with reply_to threads), served by the
 *             local AppView index.
 */

const API_BASE = ""; // proxied by vite in dev

function authHeaders(): Record<string, string> {
  const token = localStorage.getItem("bytescape_access_token");
  return token ? { Authorization: `Bearer ${token}` } : {};
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const resp = await fetch(`${API_BASE}${path}`, {
    headers: { ...authHeaders(), ...(init?.body ? { "Content-Type": "application/json" } : {}) },
    ...init,
  });
  if (!resp.ok) {
    const body = await resp.json().catch(() => null);
    throw new Error(body?.message ?? `Chat request failed (${resp.status})`);
  }
  return resp.json() as Promise<T>;
}

/** Encode an AT URI / convo id for a path segment (slashes must be escaped). */
function enc(value: string): string {
  return encodeURIComponent(value);
}

// ── Layer 1: DMs (chat.bsky.convo.* passthrough) ───────────────────

export interface ChatConvo {
  id: string;
  rev: string;
  members: ChatConvoMember[];
  lastMessage?: ChatMessageView | null;
  unreadCount: number;
  muted?: boolean;
}

export interface ChatConvoMember {
  did: string;
  handle?: string;
  displayName?: string;
  avatar?: string;
}

export interface ChatMessageView {
  id: string;
  rev: string;
  text: string;
  sentAt: string;
  sender?: { did: string };
}

/** GET /api/chat/convos — the viewer's DM conversations (newest first). */
export async function listConvos(params: { limit?: number; cursor?: string } = {}): Promise<{
  convos: ChatConvo[];
  cursor: string | null;
}> {
  const sp = new URLSearchParams();
  if (params.limit) sp.set("limit", String(params.limit));
  if (params.cursor) sp.set("cursor", params.cursor);
  const qs = sp.toString();
  return request(`/api/chat/convos${qs ? `?${qs}` : ""}`);
}

/** POST /api/chat/convos — find or create a 1:1 convo with the given DIDs. */
export async function createConvo(members: string[]): Promise<{ convo: ChatConvo }> {
  return request("/api/chat/convos", {
    method: "POST",
    body: JSON.stringify({ members }),
  });
}

/** GET /api/chat/convos/{id}/messages — messages in a convo (newest first). */
export async function getConvoMessages(
  convoId: string,
  params: { limit?: number; cursor?: string } = {},
): Promise<{ messages: ChatMessageView[]; cursor: string | null }> {
  const sp = new URLSearchParams();
  if (params.limit) sp.set("limit", String(params.limit));
  if (params.cursor) sp.set("cursor", params.cursor);
  const qs = sp.toString();
  return request(`/api/chat/convos/${enc(convoId)}/messages${qs ? `?${qs}` : ""}`);
}

/** POST /api/chat/convos/{id}/messages — send a DM. */
export async function sendDm(convoId: string, text: string): Promise<{ message: ChatMessageView }> {
  return request(`/api/chat/convos/${enc(convoId)}/messages`, {
    method: "POST",
    body: JSON.stringify({ text }),
  });
}

/** POST /api/chat/convos/{id}/read — mark a convo read (all when no message_id). */
export async function markConvoRead(convoId: string, messageId?: string): Promise<unknown> {
  return request(`/api/chat/convos/${enc(convoId)}/read`, {
    method: "POST",
    body: JSON.stringify(messageId ? { message_id: messageId } : {}),
  });
}

/** POST /api/chat/convos/{id}/mute | /unmute | /leave */
export async function muteConvo(convoId: string): Promise<unknown> {
  return request(`/api/chat/convos/${enc(convoId)}/mute`, { method: "POST" });
}

export async function unmuteConvo(convoId: string): Promise<unknown> {
  return request(`/api/chat/convos/${enc(convoId)}/unmute`, { method: "POST" });
}

export async function leaveConvo(convoId: string): Promise<unknown> {
  return request(`/api/chat/convos/${enc(convoId)}/leave`, { method: "POST" });
}

// ── Layer 2: Groups (space.bytescape.*) ─────────────────────────────

export interface SpaceEntry {
  uri: string;
  cid: string;
  author_did: string;
  author_handle: string;
  author_display_name?: string | null;
  author_avatar_url?: string | null;
  name: string;
  description?: string | null;
  handle?: string | null;
  member_count: number;
  created_at: string;
  my_role?: string | null;
}

export interface RoomEntry {
  uri: string;
  cid: string;
  space_uri: string;
  author_did: string;
  author_handle: string;
  author_display_name?: string | null;
  author_avatar_url?: string | null;
  name: string;
  description?: string | null;
  created_at: string;
}

export interface MessageEntry {
  uri: string;
  cid: string;
  room_uri: string;
  author_did: string;
  author_handle: string;
  author_display_name?: string | null;
  author_avatar_url?: string | null;
  content: string;
  reply_to?: string | null;
  reply_preview?: string | null;
  created_at: string;
}

export interface MemberEntry {
  uri: string;
  member_did: string;
  handle: string;
  display_name?: string | null;
  avatar_url?: string | null;
  role: string;
  joined_at: string;
}

/** GET /api/chat/spaces — `mine=1` (default) the viewer's spaces, `mine=0` browse. */
export async function listSpaces(params: { mine?: boolean; cursor?: string; limit?: number } = {}): Promise<{
  spaces: SpaceEntry[];
  cursor: string | null;
  mine: boolean;
}> {
  const sp = new URLSearchParams();
  sp.set("mine", params.mine === false ? "0" : "1");
  if (params.cursor) sp.set("cursor", params.cursor);
  if (params.limit) sp.set("limit", String(params.limit));
  return request(`/api/chat/spaces?${sp.toString()}`);
}

export interface CreateSpaceInput {
  name: string;
  description?: string;
  handle?: string;
}

/** POST /api/chat/spaces — create a space (+ owner membership). */
export async function createSpace(input: CreateSpaceInput): Promise<SpaceEntry> {
  return request("/api/chat/spaces", { method: "POST", body: JSON.stringify(input) });
}

/** GET /api/chat/spaces/{uri} — space detail (+ rooms for members). */
export async function getSpace(uri: string): Promise<{ space: SpaceEntry; is_member: boolean; rooms: RoomEntry[] }> {
  return request(`/api/chat/spaces/${enc(uri)}`);
}

/** PATCH /api/chat/spaces/{uri} — rename / re-describe (owner/admin). */
export async function updateSpace(uri: string, input: Partial<CreateSpaceInput>): Promise<SpaceEntry> {
  return request(`/api/chat/spaces/${enc(uri)}`, { method: "PATCH", body: JSON.stringify(input) });
}

/** DELETE /api/chat/spaces/{uri} — delete a space (owner only). */
export async function deleteSpace(uri: string): Promise<{ deleted: boolean }> {
  return request(`/api/chat/spaces/${enc(uri)}`, { method: "DELETE" });
}

/** POST /api/chat/spaces/{uri}/join — join a space. */
export async function joinSpace(uri: string): Promise<{ uri: string; space_uri: string; member_did: string; role: string; member_count: number }> {
  return request(`/api/chat/spaces/${enc(uri)}/join`, { method: "POST" });
}

/** DELETE /api/chat/spaces/{uri}/members — leave a space. */
export async function leaveSpace(uri: string): Promise<{ left: boolean; member_count: number }> {
  return request(`/api/chat/spaces/${enc(uri)}/members`, { method: "DELETE" });
}

/** GET /api/chat/spaces/{uri}/members — the space roster. */
export async function listMembers(uri: string): Promise<{ members: MemberEntry[] }> {
  return request(`/api/chat/spaces/${enc(uri)}/members`);
}

/** PATCH /api/chat/spaces/{uri}/members/{did} — set a member's role. */
export async function updateMemberRole(uri: string, did: string, role: string): Promise<unknown> {
  return request(`/api/chat/spaces/${enc(uri)}/members/${enc(did)}`, {
    method: "PATCH",
    body: JSON.stringify({ role }),
  });
}

export interface CreateRoomInput {
  name: string;
  description?: string;
}

/** POST /api/chat/spaces/{uri}/rooms — create a room. */
export async function createRoom(spaceUri: string, input: CreateRoomInput): Promise<RoomEntry> {
  return request(`/api/chat/spaces/${enc(spaceUri)}/rooms`, { method: "POST", body: JSON.stringify(input) });
}

/** GET /api/chat/spaces/{uri}/rooms — list rooms (members only). */
export async function listRooms(spaceUri: string): Promise<{ rooms: RoomEntry[] }> {
  return request(`/api/chat/spaces/${enc(spaceUri)}/rooms`);
}

/** PATCH /api/chat/rooms/{uri} — rename a room. */
export async function updateRoom(uri: string, input: Partial<CreateRoomInput>): Promise<RoomEntry> {
  return request(`/api/chat/rooms/${enc(uri)}`, { method: "PATCH", body: JSON.stringify(input) });
}

/** DELETE /api/chat/rooms/{uri} — delete a room. */
export async function deleteRoom(uri: string): Promise<{ deleted: boolean }> {
  return request(`/api/chat/rooms/${enc(uri)}`, { method: "DELETE" });
}

/** GET /api/chat/rooms/{uri}/messages — room messages, newest first. */
export async function listMessages(
  roomUri: string,
  params: { cursor?: string; limit?: number } = {},
): Promise<{ messages: MessageEntry[]; cursor: string | null }> {
  const sp = new URLSearchParams();
  if (params.cursor) sp.set("cursor", params.cursor);
  if (params.limit) sp.set("limit", String(params.limit));
  const qs = sp.toString();
  return request(`/api/chat/rooms/${enc(roomUri)}/messages${qs ? `?${qs}` : ""}`);
}

export interface SendMessageInput {
  text: string;
  reply_to?: string;
}

/** POST /api/chat/rooms/{uri}/messages — send a room message (thread via reply_to). */
export async function sendMessage(roomUri: string, input: SendMessageInput): Promise<MessageEntry> {
  return request(`/api/chat/rooms/${enc(roomUri)}/messages`, { method: "POST", body: JSON.stringify(input) });
}

/** PATCH /api/chat/messages/{uri} — edit your own message. */
export async function updateMessage(uri: string, text: string): Promise<MessageEntry> {
  return request(`/api/chat/messages/${enc(uri)}`, { method: "PATCH", body: JSON.stringify({ text }) });
}

/** DELETE /api/chat/messages/{uri} — delete your own message. */
export async function deleteMessage(uri: string): Promise<{ deleted: boolean }> {
  return request(`/api/chat/messages/${enc(uri)}`, { method: "DELETE" });
}

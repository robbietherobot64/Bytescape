# Sprint 22b — Frontend: Unified Bluesky Chat UI

**Target:** `bytescape-frontend/` (frontend-executor)

**Sprint number:** 22b

---

## Target Scope

Replace the current Matrix-only chat with a **unified chat view** pulling from Bluesky's new `/api/chat/conversations` API. The UI should show **all conversations sorted by recency**, regardless of platform, and support a **platform filter dropdown**.

For this sprint, only **Bluesky** conversations are shown (Matrix integration will be re-wired in a follow-up sprint). The user can:
- Load and scroll through Bluesky DM conversations.
- Open a conversation and read older messages.
- Send a new text message back to Bluesky.
- Filter the conversation list by platform (Bluesky only for now, Mastodon/Matrix later).

---

## Background Context

**Current State:**
- `SocialPanel.tsx` currently has a two-tab `FRIENDS` / `CHAT` layout.
- The `CHAT` tab is a Matrix-backed room list (`matrix-js-sdk` client). It was never fully functional because no Matrix users exist.
- `ChatScreen.tsx` is a full-screen two-pane chat layout.
- The user explicitly asked to **start with Bluesky**, not Matrix, for the first usable chat prototype.

**New APIs (Backend Sprint 22a):**
- `GET /api/chat/conversations` → Returns unified conversation list with `platform`, `last_message`, `last_sent_at`.
- `GET /api/chat/conversations/:id/messages` → Returns message history for a conversation.
- `POST /api/chat/conversations/:id/messages` → Sends a text message.

---

## Required Changes

### 1. Create `src/utils/apiChat.ts` — Chat API Client (Replaces Matrix SDK)

**New file:** `src/utils/apiChat.ts`

```typescript
import { api } from './api';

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

export const chatApi = {
  async conversations(): Promise<Conversation[]> {
    const res = await api.fetch('/api/chat/conversations');
    if (!res.ok) throw new Error('Failed to fetch conversations');
    return res.json();
  },

  async messages(convoId: string, limit = 50, offset = 0): Promise<ChatMessage[]> {
    const res = await api.fetch(`/api/chat/conversations/${convoId}/messages?limit=${limit}&offset=${offset}`);
    if (!res.ok) throw new Error('Failed to fetch messages');
    return res.json();
  },

  async sendMessage(convoId: string, text: string): Promise<ChatMessage> {
    const res = await api.fetch(`/api/chat/conversations/${convoId}/messages`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ text }),
    });
    if (!res.ok) throw new Error('Failed to send message');
    return res.json();
  },
};
```

**Note:** `api.fetch` is assumed to be the existing wrapper in `api.ts` that attaches the Bearer token. If `api.ts` does not have a generic `fetch` method, use `fetch()` directly with the token from `localStorage.getItem('bytescape_token')`.

### 2. Update `SocialPanel.tsx` — Compact Chat Mode (Bluesky DMs)

**File:** `src/components/SocialPanel.tsx` (**MODIFY**)

Replace the Matrix-backed chat state with Bluesky DM state.

**Key changes:**
- Remove all `matrix-js-sdk` imports and Matrix client state.
- Add imports from `apiChat.ts`.
- Add `conversations`, `activeConvoId`, `messages`, and `chatInput` state.
- On mount: fetch conversations from `chatApi.conversations()`.
- When a conversation is clicked:
  1. Set `activeConvoId`.
  2. Fetch messages via `chatApi.messages(convoId)`.
- When the user hits Enter in the input:
  1. Call `chatApi.sendMessage(convoId, text)`.
  2. Append the returned message to the local `messages` array.
- When a friend is clicked in the `FRIENDS` tab:
  1. Look for an existing Bluesky DM with that friend by matching `name`.
  2. If found, switch to `CHAT` tab and open that conversation.
  3. If NOT found, show a toast/info: "Open this DM in Bluesky to start a conversation here first" (since we cannot create new Bluesky DMs via the current API — we can only proxy existing ones).

**Code sketch (replace current chat block):**

```tsx
import { chatApi, type Conversation, type ChatMessage } from '../utils/apiChat';

// ... inside SocialPanel component ...

const [conversations, setConversations] = useState<Conversation[]>([]);
const [activeConvoId, setActiveConvoId] = useState<string | null>(null);
const [messages, setMessages] = useState<ChatMessage[]>([]);
const [chatLoading, setChatLoading] = useState(true);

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
  const msg = await chatApi.sendMessage(activeConvoId, text.trim());
  setMessages(prev => [...prev, msg]);
};
```

**UI:** Keep the same layout (back button, title, message list, input). Just swap the data source.

### 3. Update `ChatScreen.tsx` — Full-Screen Chat (Two-Pane)

**File:** `src/screens/ChatScreen.tsx` (**MODIFY**)

Remove Matrix SDK usage. Use `apiChat.ts` instead.

**Key changes:**
- Left sidebar: list of conversations fetched from `chatApi.conversations()`.
- Right pane: messages for the selected conversation, fetched via `chatApi.messages(id)`.
- Platform filter dropdown (top of sidebar):
  ```tsx
  <select value={filterPlatform} onChange={e => setFilterPlatform(e.target.value)}>
    <option value="all">All Platforms</option>
    <option value="bluesky">Bluesky</option>
  </select>
  ```
  Filter the `conversations` array before rendering.
- Composer at the bottom of the right pane.

### 4. Update `src/components/TabBar.tsx` — Already has `Chat`

No changes needed. The `Chat` tab already exists from Sprint 21b.

### 5. Clean up Matrix SDK imports (optional)

Remove `matrix-js-sdk` from `package.json` temporarily, or leave it installed for the future re-integration. The build currently bundles it; removing it is optional but will reduce bundle size.

**Do NOT:** Delete `src/utils/matrix.ts` or `src/api/matrix.rs` on the backend. Keep the Matrix code dormant for the next sprint.

---

## Files to Modify

| File | Changes |
|------|---------|
| `src/utils/apiChat.ts` | **New** — Chat API client for `/api/chat/conversations`, messages, send |
| `src/components/SocialPanel.tsx` | Replace Matrix chat state with Bluesky DM state; fetch conversations and messages; handle send |
| `src/screens/ChatScreen.tsx` | Replace Matrix SDK usage with `apiChat`; add platform filter dropdown; two-pane layout |

---

## Verification

```bash
cd bytescape-frontend
npm run build
```

### Manual Tests:

1. **Open app and click CHAT tab in sidebar.**
   - Should show a loading spinner briefly.
   - Should then list Bluesky DM conversations (if the user has linked a Bluesky account with DMs).

2. **Click a conversation.**
   - Should show message history.
   - Most recent messages at the bottom.

3. **Send a message.**
   - Type text, hit Enter.
   - Should appear immediately in the message list.
   - Should arrive on Bluesky (check the Bluesky app).

4. **Reply from Bluesky app.**
   - Send a DM from the official Bluesky app to a conversation.
   - Refresh the Bytescape chat (or click Sync).
   - The new message should appear.

5. **Expand to full-screen Chat tab.**
   - Click ⛶ in sidebar chat.
   - Full-screen two-pane chat opens.
   - Filter dropdown shows "All Platforms" and "Bluesky".
   - Selecting "Bluesky" filters the list.

6. **Friend click to DM.**
   - Click a mutual friend in the FRIENDS tab.
   - If a DM already exists, switch to it.
   - If no DM exists, show a helpful message.

---

## Boundaries

- **Do NOT implement Mastodon chat in this sprint.** Only Bluesky.
- **Do NOT delete Matrix code.** Leave it dormant for the next sprint.
- **Do NOT implement message reactions, typing indicators, or read receipts.** Text only.
- **Do NOT implement creating new Bluesky DMs from Bytescape.** We can only proxy existing conversations. New DM creation via `chat.bsky.convo.getConvoForMembers` is a future enhancement.
- **Do NOT implement real-time push / WebSocket.** Messages are fetched on-demand or via periodic sync.

---

## Post-Sprint Handoff

After this sprint completes, update `ROADMAP.md`:
- Mark "Chat: Bluesky DM Integration" as done.
- Next: Mastodon DM integration (Sprint 23) or Matrix re-integration (Sprint 24).

(End of file)

# Sprint 23b — Real-time Chat Push (Frontend)

**Target scope:** `bytescape-frontend/` — SSE client, unread badges, browser tab notifications.

---

## Background

The backend is adding an SSE stream at `/api/chat/stream` and unread-count endpoints. This sprint wires the frontend to receive push events, update UI in real time, and show unread indicators.

### Current state (relevant files)

- `src/components/SocialPanel.tsx` — Chat UI: conversation list, message list, send input, friend-to-DM flow. Currently polls `chatApi.conversations()` only on mount.
- `src/utils/apiChat.ts` — Typed API client: `conversations()`, `messages(convoId)`, `sendMessage(convoId, text)`, `startConversation(handle)`.
- `src/App.tsx` — Root app component. Browser tab title is currently static (`document.title = "Bytescape"` or similar).

### What already works
- `SocialPanel` renders conversations, messages, and allows sending.
- Clicking a friend creates/opens a DM.

### What is missing
- No real-time message reception.
- No unread badge on the CHAT tab.
- No browser tab title indicator `(N)`.
- No "mark as read" when opening a conversation.

---

## Required Changes

### 1. API Client — Unread + Mark-Read + Stream

**File:** `src/utils/apiChat.ts`

Add to the existing `chatApi` object:

```typescript
async unread(): Promise<{ count: number }> {
    const res = await apiRaw('/api/chat/unread');
    return res.json();
}

async markRead(convoId: string): Promise<{ ok: boolean }> {
    const res = await apiRaw(`/api/chat/conversations/${encodeURIComponent(convoId)}/read`, {
        method: 'POST',
    });
    return res.json();
}
```

Add a standalone hook factory (outside `chatApi`):

```typescript
// Re-use the existing apiRaw base URL inference
function getBaseUrl(): string {
    if ((window as any).__TAURI__) {
        return '';
    }
    return import.meta.env.VITE_API_URL || 'http://localhost:8080';
}

export function createChatEventSource(token: string): EventSource {
    const base = getBaseUrl();
    const url = `${base}/api/chat/stream`;
    // EventSource does not support custom headers; pass token as query param
    const fullUrl = `${url}?token=${encodeURIComponent(token)}`;
    return new EventSource(fullUrl);
}
```

### 2. SSE Hook

**File:** `src/hooks/useChatStream.ts` (new file)

```typescript
import { useEffect, useRef, useCallback } from 'react';
import { createChatEventSource } from '../utils/apiChat';

export interface ChatEvent {
    event: 'new_message' | 'convo_update';
    platform: string;
    conversation_id: string;
    message?: {
        id: string;
        sender_id: string;
        sender_name: string;
        sender_avatar?: string;
        content: string;
        sent_at: string;
        platform: string;
    };
}

export function useChatStream(token: string | null, onEvent: (evt: ChatEvent) => void) {
    const esRef = useRef<EventSource | null>(null);

    useEffect(() => {
        if (!token) return;

        const es = createChatEventSource(token);
        esRef.current = es;

        es.onmessage = (msg) => {
            try {
                const data = JSON.parse(msg.data) as ChatEvent;
                onEvent(data);
            } catch {
                // ignore parse errors
            }
        };

        es.onerror = () => {
            // Auto-reconnect is built into EventSource
        };

        return () => {
            es.close();
            esRef.current = null;
        };
    }, [token, onEvent]);

    const reconnect = useCallback(() => {
        if (esRef.current) {
            esRef.current.close();
            esRef.current = null;
        }
        if (token) {
            const es = createChatEventSource(token);
            esRef.current = es;
            es.onmessage = (msg) => {
                try {
                    const data = JSON.parse(msg.data) as ChatEvent;
                    onEvent(data);
                } catch {}
            };
        }
    }, [token, onEvent]);

    return { reconnect };
}
```

### 3. SocialPanel — Real-time Updates + Unread Badge

**File:** `src/components/SocialPanel.tsx`

Major refactor of state management:

A. **Import the hook and unread API:**

```typescript
import { useChatStream, type ChatEvent } from '../hooks/useChatStream';
```

B. **Add unread state:**

```typescript
const [unreadCount, setUnreadCount] = useState(0);
```

C. **Fetch unread count on mount + when conversations change:**

```typescript
useEffect(() => {
    chatApi.unread().then(r => setUnreadCount(r.count)).catch(() => {});
}, []);
```

D. **Handle SSE events:**

```typescript
const handleChatEvent = useCallback((evt: ChatEvent) => {
    if (evt.event === 'new_message') {
        // If the message is for the currently active conversation, append it
        if (activeConvoId && evt.conversation_id === activeConvoId && evt.message) {
            setMessages(prev => [...prev, evt.message]);
            // Also mark as read since user is looking at it
            chatApi.markRead(activeConvoId).catch(() => {});
        } else {
            // Increment unread for other conversations
            setUnreadCount(prev => prev + 1);
            // Refresh conversation list to update last_message preview
            chatApi.conversations().then(c => setConversations(c)).catch(() => {});
        }
    }
}, [activeConvoId]);
```

E. **Wire the hook at component top level:**

```typescript
// Get JWT token from wherever the app stores it
// api.ts likely stores it in localStorage or a global
const token = localStorage.getItem('jwt_token');
useChatStream(token, handleChatEvent);
```

**Note:** If the app already has a centralized auth token hook, use that instead of `localStorage`. The `api.ts` in this codebase uses `localStorage.getItem('jwt_token')` based on prior patterns.

F. **Mark as read when switching to a conversation:**

Update `setActiveConvoId` usage so that when a conversation is selected, we call `markRead`:

```typescript
const openConversation = (convoId: string) => {
    setActiveConvoId(convoId);
    chatApi.markRead(convoId).then(() => {
        setUnreadCount(prev => Math.max(0, prev - 1));
    }).catch(() => {});
};
```

G. **Render unread badge on CHAT tab:**

```tsx
<button className={`social-tab ${activeTab === 'chat' ? 'active' : ''}`} onClick={() => setActiveTab('chat')}>
    CHAT
    {unreadCount > 0 && <span className="chat-badge">{unreadCount}</span>}
</button>
```

H. **Update conversation preview for incoming messages:**

When a `new_message` event arrives for a non-active conversation, update the `conversations` array in-place so the preview text and timestamp refresh without a full re-fetch:

```typescript
setConversations(prev => prev.map(c => {
    if (c.id === evt.conversation_id && evt.message) {
        return {
            ...c,
            last_message: evt.message.content,
            last_sent_at: evt.message.sent_at,
        };
    }
    return c;
}));
```

### 4. Browser Tab Title — `(N)` Indicator

**File:** `src/App.tsx` (or wherever the root component manages `document.title`)

Add a side effect that updates `document.title` when unread count changes:

```typescript
useEffect(() => {
    const base = 'Bytescape';
    if (unreadCount > 0) {
        document.title = `${base} (${unreadCount})`;
    } else {
        document.title = base;
    }
}, [unreadCount]);
```

If `App.tsx` is not aware of chat state, create a small `useDocumentTitle` hook in `src/hooks/useDocumentTitle.ts` and have `SocialPanel` call it:

```typescript
export function useDocumentTitle(unreadCount: number) {
    useEffect(() => {
        const base = 'Bytescape';
        document.title = unreadCount > 0 ? `${base} (${unreadCount})` : base;
    }, [unreadCount]);
}
```

Then in `SocialPanel.tsx`:

```typescript
useDocumentTitle(unreadCount);
```

### 5. CSS — Unread Badge Style

**File:** `src/styles.css`

Add minimal badge styling inside `.social-tabs` or as a standalone class:

```css
.chat-badge {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 18px;
    height: 18px;
    padding: 0 5px;
    margin-left: 6px;
    border-radius: 9px;
    background: var(--accent, #ff3366);
    color: #fff;
    font-size: 10px;
    font-weight: 700;
    line-height: 1;
}
```

Ensure `var(--accent)` is defined in the theme CSS (it already is in all Bytescape themes).

---

## Files to Modify

| File | Change |
|------|--------|
| `src/utils/apiChat.ts` | Add `unread()`, `markRead()`, `createChatEventSource()` |
| `src/hooks/useChatStream.ts` | New — SSE hook with reconnect |
| `src/hooks/useDocumentTitle.ts` | New — browser tab title hook |
| `src/components/SocialPanel.tsx` | Wire SSE, unread badge, mark-read on open, real-time message append |
| `src/styles.css` | `.chat-badge` styling |
| `src/App.tsx` | Optional — if title management belongs at root level |

---

## Verification

1. `npm run build` passes (TypeScript compiles cleanly).
2. Open app → CHAT tab.
3. In DevTools Network → EventSource, confirm connection to `/api/chat/stream`.
4. From another Bluesky app, send a DM to the linked account.
5. Within ~5 seconds (backend sync interval), a new message should appear in the active conversation or the CHAT tab should show a red badge.
6. Browser tab title should change to `Bytescape (1)`.
7. Clicking the conversation should clear the badge and reset the title to `Bytescape`.
8. Sending a message from Bytescape should still work (REST endpoint unchanged).

---

## Boundaries (What NOT to do)

- Do NOT implement WebSocket client — SSE only.
- Do NOT add sounds or OS notifications (deferred).
- Do NOT implement typing indicators or read receipts (deferred).
- Do NOT touch Matrix chat UI.
- Do NOT change the REST API surface (only consume new endpoints).

# Sprint 21b — Frontend: Matrix Chat UI Integration

**Target:** `bytescape-frontend/` (frontend-executor)

**Sprint number:** 21b

---

## Target Scope

Integrate the official `matrix-js-sdk` into the Bytescape React frontend and rebuild the existing chat placeholder in `SocialPanel.tsx` into a functional, two-mode chat interface: a **compact sidebar chat** (for quick DMs) and an **expanded full-screen chat tab** (for community/group chat). This sprint focuses on UI scaffolding, SDK lifecycle management, basic room listing, and message send/receive. E2EE (encryption) is explicitly deferred to a follow-up sprint.

---

## Background Context

**Current State:**
- `bytescape-frontend` is a React + Vite SPA. It uses `react-icons` but NOT `matrix-js-sdk`.
- `SocialPanel.tsx` renders a two-tab sidebar (`FRIENDS` and `CHAT`). The `CHAT` tab is a hardcoded placeholder with a system message and a non-functional input.
- `TabBar.tsx` defines `TabName = 'Feed' | 'Forums' | 'Exchange' | 'Events' | 'Accounts' | 'Profile'`. There is no `Chat` tab.
- `App.tsx` renders a `tab-content` div that switches views based on `activeTab`. No chat screen exists.
- The frontend currently fetches data via a custom `api.ts` utility (REST + Tauri IPC fallback).

**Frontend ↔ Backend Integration:**
- The backend (Sprint 21a) now exposes a Mini-Matrix API at `/_matrix/client/v3/*`.
- Auth is seamless: the frontend's existing Bytescape JWT token will be passed to `matrix-js-sdk` via the `org.matrix.login.jwt` method.
- The SDK's `baseUrl` will point to the Bytescape server root (`https://bytescape.social`), relying on the `/.well-known/matrix/client` discovery.

---

## Required Changes

### 1. Install Dependencies

**Command:**
```bash
cd bytescape-frontend
npm install matrix-js-sdk
```

Note: `@matrix-org/matrix-sdk-crypto-wasm` is *not* installed yet. E2EE is deferred. `matrix-js-sdk` works fine without crypto WASM in unencrypted rooms.

**File:** `package.json`

Should now contain:
```json
"matrix-js-sdk": "^36.0.0"
```
(Version may vary; use the latest stable at time of sprint.)

### 2. Create `src/utils/matrix.ts` — SDK Manager

**File:** `src/utils/matrix.ts` (**NEW**)

This file manages the singleton `MatrixClient` instance, login, and sync lifecycle.

```typescript
import * as sdk from 'matrix-js-sdk';

let clientInstance: sdk.MatrixClient | null = null;

export async function getMatrixClient(): Promise<sdk.MatrixClient> {
  if (clientInstance) return clientInstance;

  const token = localStorage.getItem('bytescape_token');
  if (!token) throw new Error('Not authenticated');

  const baseUrl = window.location.origin; // e.g., http://localhost:5173 in dev, but we need the SERVER
  // Actually: in dev, frontend is on 5173, server on 8080.
  // The well-known should point to 8080.
  const client = sdk.createClient({ 
    baseUrl: import.meta.env.VITE_API_URL || 'http://localhost:8080',
  });

  await client.login("org.matrix.login.jwt", { token });
  await client.startClient({ initialSyncLimit: 10 });
  
  clientInstance = client;
  return client;
}

export function getSyncedRooms(client: sdk.MatrixClient): sdk.Room[] {
  return client.getRooms().sort((a, b) => {
    const ta = a.getLastActiveTimestamp();
    const tb = b.getLastActiveTimestamp();
    return tb - ta; // newest first
  });
}

export function disposeMatrixClient() {
  if (clientInstance) {
    clientInstance.stopClient();
    clientInstance = null;
  }
}
```

**Note:** `import.meta.env.VITE_API_URL` allows overriding in dev. Ensure a `.env.development` sets `VITE_API_URL=http://localhost:8080`.

### 3. Update `SocialPanel.tsx` — Compact Chat Mode

**File:** `src/components/SocialPanel.tsx` (**MODIFY**)

Replace the hardcoded chat placeholder with a live component.

**Changes:**
1. Import the matrix utils and types.
2. Add state for `matrixClient`, `rooms`, `activeRoomId`, `messages`, and `roomInput`.
3. On mount / login, initialize the Matrix client if `localStorage.getItem('bytescape_token')` exists.
4. Listen for `Room.timeline` events to update message state.
5. Render:
   - If `activeRoomId` is null: show a list of rooms (room names) + a "Start Chat" button (which creates a 1:1 room or opens a friend's DM).
   - If `activeRoomId` is set: show the last N messages in a scrollable div + an input field. Include a "← Back" button to return to room list.
6. Allow clicking a friend in the `FRIENDS` tab to start a DM (auto-create room with that user).

**Code Sketch:**

Replace lines 66-84 (`chat-area` block):
```tsx
<div className="chat-area">
  {matrixClient && activeRoomId ? (
    <>
      <div className="chat-header">
        <button className="chat-back" onClick={() => setActiveRoomId(null)}>←</button>
        <span className="chat-title">{getRoomName(matrixClient, activeRoomId)}</span>
        <button className="chat-expand" onClick={onExpandChat}>⛶</button>
      </div>
      <div className="chat-messages">
        {getMessagesForRoom(matrixClient, activeRoomId).map((evt: any, idx: number) => (
          <div key={evt.getId() || idx} className={`chat-message ${evt.getSender() === myUserId ? 'own' : 'other'}`}>
            <span className="chat-author">{evt.getSender()}</span>
            <span className="chat-text">{evt.getContent().body}</span>
            <span className="chat-ts">{new Date(evt.getTs()).toLocaleTimeString()}</span>
          </div>
        ))}
      </div>
      <div className="chat-input-area">
        <input
          className="input-field chat-input"
          type="text"
          placeholder="> TYPE A MESSAGE..."
          value={roomInput}
          onChange={e => setRoomInput(e.target.value)}
          onKeyDown={e => {
            if (e.key === 'Enter' && roomInput.trim()) {
              matrixClient.sendTextMessage(activeRoomId, roomInput.trim());
              setRoomInput('');
            }
          }}
        />
      </div>
    </>
  ) : (
    <div className="chat-room-list">
      {matrixClient ? getSyncedRooms(matrixClient).map(room => (
        <button key={room.roomId} className="chat-room-item" onClick={() => setActiveRoomId(room.roomId)}>
          <span className="chat-room-name">{room.name || room.roomId}</span>
          <span className="chat-room-preview">{room.getLastActiveTimestamp() ? '...' : ''}</span>
        </button>
      )) : (
        <div className="chat-placeholder">Initializing chat...</div>
      )}
      <button className="chat-new-dm" onClick={() => setShowNewDm(true)}>+ New Chat</button>
    </div>
  )}
</div>
```

**New Props for SocialPanel:**
Add `onExpandChat: () => void` to the component props so it can trigger the full-screen tab switch.

**Friend-to-DM Interaction:**
When a user clicks a friend in the `friends` tab, call a helper `startDM(friendHandle)` which calls `matrixClient.createRoom({ invite: [friendMxid], is_direct: true })` and then switches to the `chat` tab with the new room active.

### 4. Add a Top-Level `Chat` Tab

**File:** `src/components/TabBar.tsx` (**MODIFY**)

Add `Chat` to the `TabName` union and constants.

Line 3 change:
```typescript
export type TabName = 'Feed' | 'Forums' | 'Exchange' | 'Events' | 'Accounts' | 'Profile' | 'Chat';
```

Line 5 change:
```typescript
const TAB_ICONS: Record<TabName, string> = {
  'Feed': '📰', 'Forums': '💬', 'Exchange': '🔁', 'Events': '📅',
  'Accounts': '🔗', 'Profile': '👤', 'Chat': '💬',
};
```

Line 14 change:
```typescript
const HAMBURGER_TABS: TabName[] = ['Events', 'Exchange', 'Forums', 'Profile', 'Accounts', 'Chat'];
```

**File:** `src/App.tsx` (**MODIFY**)

Import the new `ChatScreen` component (see step 5):
```typescript
import ChatScreen from './screens/ChatScreen';
```

Add a handler to open the Chat tab:
```typescript
const expandChat = React.useCallback(() => {
  openTab('Chat');
}, [openTab]);
```

Update the `SocialPanel` usage inside `FeedScreen` (or wherever it is rendered) to pass `onExpandChat={expandChat}`. This may require modifying `FeedScreen.tsx` to accept/pass this prop.

In the `tab-content` switch block (around line 158), add:
```tsx
{activeTab === 'Chat' && <ChatScreen onClose={() => closeTab('Chat')} />}
```

### 5. Create `src/screens/ChatScreen.tsx` — Full-Screen Chat Mode

**File:** `src/screens/ChatScreen.tsx` (**NEW**)

This is the expanded view. It reuses the same `matrix-js-sdk` client instance from `utils/matrix.ts`, but provides a richer UI.

```tsx
import React, { useState, useEffect, useRef } from 'react';
import * as sdk from 'matrix-js-sdk';
import { getMatrixClient, getSyncedRooms } from '../utils/matrix';

interface Props {
  onClose: () => void;
}

export default function ChatScreen({ onClose }: Props) {
  const [client, setClient] = useState<sdk.MatrixClient | null>(null);
  const [rooms, setRooms] = useState<sdk.Room[]>([]);
  const [activeRoomId, setActiveRoomId] = useState<string | null>(null);
  const messagesEndRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    getMatrixClient().then(c => {
      setClient(c);
      setRooms(getSyncedRooms(c));
      
      const onSync = () => setRooms(getSyncedRooms(c));
      c.on('sync', onSync);
      return () => { c.removeListener('sync', onSync); };
    });
  }, []);

  useEffect(() => {
    messagesEndRef.current?.scrollIntoView({ behavior: 'smooth' });
  }, [activeRoomId, client]);

  if (!client) return <div className="placeholder-screen">Loading chat...</div>;

  const activeRoom = rooms.find(r => r.roomId === activeRoomId);
  const timelineEvents = activeRoom
    ? activeRoom.getLiveTimeline().getEvents()
    : [];

  return (
    <div className="chat-screen">
      <div className="chat-sidebar">
        <div className="chat-sidebar-header">
          <h3>Conversations</h3>
          <button className="chat-close" onClick={onClose}>×</button>
        </div>
        <div className="chat-room-list">
          {rooms.map(room => (
            <button 
              key={room.roomId} 
              className={`chat-room-item ${room.roomId === activeRoomId ? 'active' : ''}`}
              onClick={() => setActiveRoomId(room.roomId)}
            >
              <span className="chat-room-name">{room.name || 'Unnamed'}</span>
              <span className="chat-room-last-msg">
                {room.getLastActiveTimestamp() ? new Date(room.getLastActiveTimestamp()).toLocaleDateString() : ''}
              </span>
            </button>
          ))}
        </div>
      </div>

      <div className="chat-main">
        {activeRoom ? (
          <>
            <div className="chat-main-header">
              <h3>{activeRoom.name || activeRoom.roomId}</h3>
            </div>
            <div className="chat-main-messages">
              {timelineEvents.map((evt, idx) => (
                <div key={evt.getId() || idx} className={`chat-msg ${evt.getSender() === client.getUserId() ? 'own' : 'other'}`}>
                  <div className="chat-msg-author">{evt.getSender()}</div>
                  <div className="chat-msg-body">{evt.getContent().body}</div>
                  <div className="chat-msg-ts">{new Date(evt.getTs()).toLocaleTimeString()}</div>
                </div>
              ))}
              <div ref={messagesEndRef} />
            </div>
            <div className="chat-main-composer">
              <input 
                type="text" 
                placeholder="Type a message..."
                onKeyDown={e => {
                  const target = e.target as HTMLInputElement;
                  if (e.key === 'Enter' && target.value.trim()) {
                    client.sendTextMessage(activeRoomId!, target.value.trim());
                    target.value = '';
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
```

### 6. Update `src/utils/api.ts` (if needed)

Ensure `api.ts` exports a function or handles token retrieval so `matrix.ts` can reuse the same `bytescape_token`. It likely already does. Verify that `matrix.ts` uses `localStorage.getItem('bytescape_token')` and that this key is the same one `api.ts` sets after login.

### 7. Add `.env.development` for API URL

**File:** `bytescape-frontend/.env.development` (**NEW or MODIFY**)

```
VITE_API_URL=http://localhost:8080
```

This is required because the frontend dev server (Vite on port 5173) must point to the backend (Axum on port 8080) for Matrix API calls.

### 8. CSS / Theming Considerations

The existing CSS (`src/index.css` or component-specific CSS modules) should be extended with chat-specific styles. Since the frontend is themed (Terminal, GeoCities, Windows XP), ensure chat components use CSS variables (`var(--bg-color)`, `var(--text-color)`, etc.) so they theme correctly.

**File:** `src/index.css` (**MODIFY**)

Add minimal chat layout styles:
```css
.chat-screen {
  display: flex;
  height: 100%;
}
.chat-sidebar {
  width: 280px;
  border-right: 1px solid var(--border-color);
  display: flex;
  flex-direction: column;
}
.chat-main {
  flex: 1;
  display: flex;
  flex-direction: column;
}
.chat-main-messages {
  flex: 1;
  overflow-y: auto;
  padding: 1rem;
}
.chat-msg.own { text-align: right; }
.chat-msg.own .chat-msg-body { background: var(--accent-color); }
.chat-msg.other .chat-msg-body { background: var(--secondary-bg); }
```

**Note:** The executor should ensure these styles blend with the existing theme variable system.

---

## Files to Modify

| File | Changes |
|------|---------|
| `package.json` | Add `matrix-js-sdk` dependency |
| `package-lock.json` | Auto-updated by npm install |
| `src/utils/matrix.ts` | **New** — SDK client initialization, login, singleton management |
| `src/components/SocialPanel.tsx` | Replace placeholder with live room list, active chat view, input, back button, expand button |
| `src/components/TabBar.tsx` | Add `Chat` to `TabName`, `TAB_ICONS`, `HAMBURGER_TABS` |
| `src/App.tsx` | Import `ChatScreen`, add `expandChat` handler, add `Chat` tab route |
| `src/screens/ChatScreen.tsx` | **New** — Full-screen chat layout with sidebar room list, message pane, composer |
| `src/screens/FeedScreen.tsx` | (Potentially) pass `onExpandChat` prop down to `SocialPanel` |
| `src/index.css` | Add chat layout styles using theme variables |
| `.env.development` | Add `VITE_API_URL` pointing to backend |

---

## Verification

```bash
cd bytescape-frontend
npm install
npm run build
npm run dev
```

### Manual Test Sequence:

1. **Login:** Log in to Bytescape. The app should boot as normal.
2. **Sidebar Chat Tab:**
   - Click the `CHAT` tab in the right sidebar.
   - If this is the user's first time, they should see "Initializing chat..." briefly, then a room list (empty or existing DMs).
   - If the user clicks a friend in the `FRIENDS` tab, a DM room should be created and they should be switched to the chat view.
   - Type a message in the input and hit Enter. The message should appear in the chat view.
   - Open a second browser (or incognito) logged in as the *friend*. The friend should see the new room and the incoming message in their sidebar chat.
   - Click the `←` back button to return to the room list.
   - Click the `⛶` expand button. The `Chat` tab should open at the top level, and the sidebar should go back to the room list.
3. **Full-Screen Chat Tab:**
   - Open the `Chat` tab from the hamburger menu or by expanding from the sidebar.
   - A two-pane layout should appear: room list on the left, messages on the right.
   - Select a room from the left. Messages should load.
   - Type and send a message. It should appear on both sides (sender and receiver) without refreshing.
   - Close the Chat tab. The view should return to the previous tab.
4. **Logout:** Clicking Logout should dispose of the Matrix client (`disposeMatrixClient`) and clear local state.

---

## Boundaries

- **Do NOT implement End-to-End Encryption (E2EE)** in this sprint. `initRustCrypto()` and `@matrix-org/matrix-sdk-crypto-wasm` are out of scope. Rooms will be unencrypted for V1. E2EE will be Sprint 22 or later.
- **Do NOT implement group chat creation UI.** For V1, rooms are created implicitly when a user clicks a friend to DM. A manual "Create Room" or "Group" button is future work.
- **Do NOT implement read receipts, typing indicators, or message reactions** in this sprint. Basic text send/receive only.
- **Do NOT implement file uploads, voice messages, or video calls.** Text only.
- **Do NOT implement Matrix Federation UI** (searching public rooms, joining external servers, etc.).
- **Do NOT modify the existing feed API or friends API.** The chat system should only add new files and modify the SocialPanel/TabBar/App shell.
- **Do NOT implement push notifications or sound alerts** for new messages.
- The `matrix-js-sdk` is a large dependency. If it causes build issues (e.g., polyfills for `global`, `buffer`), add the necessary Vite config overrides in `vite.config.ts`.

---

## Post-Sprint Handoff

After this sprint completes, update `ROADMAP.md`:
- Mark "Chat Implementation" as done (v1 — basic text chat).
- Add "Matrix E2EE" and "Chat Reactions/Read Receipts" to the Upcoming section.
- Next: Integrate E2EE using `@matrix-org/matrix-sdk-crypto-wasm`.

(End of file)

import { create } from 'zustand';
import { SidebarItem } from '../types';
import { FeedTab } from '../hooks/useUnifiedFeed';

/** All routable screen identifiers in the app — used by NavStore and TabItem. */
export type Screen = "login" | "feed" | "import" | "audit" | "archive" | "profile" | "profile-builder" | "profile-browser" | "settings" | "chat" | "friends" | "vault" | "peer-profile" | "webview" | "profile-view" | "forum" | "group";

/** Browser-style tab descriptor */
export interface TabItem {
    id: string;
    screen: Screen;
    label: string;
    /** Extra context for restoring screen state (e.g. peer node ID) */
    meta?: Record<string, string>;
}

// HMR-safe unique ID generator
function nextTabId(): string {
    return `tab-${Math.random().toString(36).substring(2, 9)}`;
}

const TAB_LABELS: Partial<Record<Screen, string>> = {
    feed: 'Feed',
    chat: 'Chat',
    friends: 'Social',
    profile: 'Profile',
    settings: 'Settings',
    vault: 'Vault',
    import: 'Import',
    audit: 'Audit',
    'profile-builder': 'Profile Builder',
    'profile-browser': 'Profile Browser',
    'peer-profile': 'Peer Profile',
    webview: 'Browser',
    forum: 'Forums',
    group: 'Group',
};

export interface NavState {
    screen: Screen;
    setScreen: (screen: Screen) => void;

    activeSidebar: SidebarItem;
    setActiveSidebar: (item: SidebarItem) => void;

    feedActiveTab: FeedTab;
    setFeedActiveTab: (tab: FeedTab) => void;

    /** Node ID of the peer whose profile is being viewed */
    peerProfileNodeId: string | null;
    setPeerProfileNodeId: (id: string | null) => void;

    /** Cached display name for the peer profile being viewed */
    peerProfileName: string | null;
    setPeerProfileName: (name: string | null) => void;

    /** Browser-style tabs */
    tabs: TabItem[];
    activeTabId: string | null;
    openTab: (screen: Screen, label?: string, meta?: Record<string, string>) => void;
    /** Navigate the current active tab to a different screen (in-place, no new tab) */
    navigateInTab: (screen: Screen, label?: string) => void;
    closeTab: (tabId: string) => void;
    switchTab: (tabId: string) => void;
    /** Update the label of an existing tab (e.g. when a browser page title changes) */
    updateTabLabel: (tabId: string, label: string) => void;
}

/**
 * Zustand store for screen routing and browser-style tab management.
 *
 * Implements Chrome-like tab semantics: module screens (feed, chat, etc.)
 * are reused when reopened, while content screens (peer profiles) always
 * open a new tab adjacent to the currently active one.
 */
export const useNavStore = create<NavState>((set, get) => ({
    screen: 'login',
    setScreen: (screen) => set({ screen }),

    activeSidebar: 'feed',
    setActiveSidebar: (item) => set({ activeSidebar: item }),

    feedActiveTab: 'all',
    setFeedActiveTab: (tab) => set({ feedActiveTab: tab }),

    peerProfileNodeId: null,
    setPeerProfileNodeId: (id) => set({ peerProfileNodeId: id }),

    peerProfileName: null,
    setPeerProfileName: (name) => set({ peerProfileName: name }),

    tabs: [],
    activeTabId: null,

    openTab: (screen, label, meta) => {
        const state = get();

        // Content tabs with meta (e.g. peer profiles) — always create a NEW tab next to active
        if (meta) {
            const id = nextTabId();
            const newTab: TabItem = {
                id,
                screen,
                label: label || TAB_LABELS[screen] || screen,
                meta,
            };
            // Insert next to the active tab
            const activeIdx = state.tabs.findIndex(t => t.id === state.activeTabId);
            const insertIdx = activeIdx >= 0 ? activeIdx + 1 : state.tabs.length;
            const newTabs = [...state.tabs];
            newTabs.splice(insertIdx, 0, newTab);
            set({ tabs: newTabs, activeTabId: id, screen });
            return;
        }

        // Module tabs — reuse existing tab for same screen, or create NEW tab
        const existing = state.tabs.find(t => t.screen === screen && !t.meta);
        if (existing) {
            set({ activeTabId: existing.id, screen });
            return;
        }

        // No existing tab for this module — create one next to active
        const id = nextTabId();
        const newTab: TabItem = {
            id,
            screen,
            label: label || TAB_LABELS[screen] || screen,
        };
        const activeIdx = state.tabs.findIndex(t => t.id === state.activeTabId);
        const insertIdx = activeIdx >= 0 ? activeIdx + 1 : state.tabs.length;
        const newTabs = [...state.tabs];
        newTabs.splice(insertIdx, 0, newTab);
        set({ tabs: newTabs, activeTabId: id, screen });
    },

    navigateInTab: (screen, label) => {
        const state = get();
        const activeTab = state.tabs.find(t => t.id === state.activeTabId);
        if (!activeTab) {
            // No active tab — fall back to creating one
            get().openTab(screen, label);
            return;
        }
        const newTabs = state.tabs.map(t =>
            t.id === state.activeTabId
                ? { ...t, screen, label: label || TAB_LABELS[screen] || screen, meta: undefined }
                : t
        );
        set({ tabs: newTabs, screen });
    },

    closeTab: (tabId) => {
        const state = get();
        const idx = state.tabs.findIndex(t => t.id === tabId);
        if (idx === -1) return;
        const remaining = state.tabs.filter(t => t.id !== tabId);
        if (remaining.length === 0) {
            // Last tab closed — show empty state
            set({ tabs: [], activeTabId: null });
            return;
        }
        if (state.activeTabId === tabId) {
            // Switch to neighbor tab
            const newIdx = Math.min(idx, remaining.length - 1);
            const neighbor = remaining[newIdx];
            set({ tabs: remaining, activeTabId: neighbor.id, screen: neighbor.screen });
        } else {
            set({ tabs: remaining });
        }
    },

    switchTab: (tabId) => {
        const state = get();
        const tab = state.tabs.find(t => t.id === tabId);
        if (!tab) return;
        set({ activeTabId: tabId, screen: tab.screen });
    },

    updateTabLabel: (tabId, label) => {
        set((state) => ({
            tabs: state.tabs.map(t =>
                t.id === tabId ? { ...t, label } : t
            ),
        }));
    },
}));

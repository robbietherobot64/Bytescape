import { create } from 'zustand';
import { VaultMessage } from '../types';

/** Metadata for a conversation initiated but not yet containing messages. */
export interface PendingConvoMeta {
    did: string;
    handle: string;
    protocol?: string;
}

export interface ChatState {
    messages: VaultMessage[];
    setMessages: (msgs: VaultMessage[] | ((prev: VaultMessage[]) => VaultMessage[])) => void;

    selectedConvoId: string | null;
    setSelectedConvoId: (id: string | null) => void;

    /** Metadata for a newly created convo that has no messages yet */
    pendingConvoMeta: PendingConvoMeta | null;
    setPendingConvoMeta: (meta: PendingConvoMeta | null) => void;

    messageInput: string;
    setMessageInput: (val: string) => void;

    isSending: boolean;
    setIsSending: (sending: boolean) => void;
}

/**
 * Zustand store for direct-messaging UI state — messages, selected
 * conversation, compose input, and send-in-progress flag.
 */
export const useChatStore = create<ChatState>((set) => ({
    messages: [],
    setMessages: (msgs) => set((state) =>
        ({ messages: typeof msgs === 'function' ? msgs(state.messages) : msgs })
    ),

    selectedConvoId: null,
    setSelectedConvoId: (id) => set({ selectedConvoId: id }),

    pendingConvoMeta: null,
    setPendingConvoMeta: (meta) => set({ pendingConvoMeta: meta }),

    messageInput: '',
    setMessageInput: (val) => set({ messageInput: val }),

    isSending: false,
    setIsSending: (sending) => set({ isSending: sending }),
}));

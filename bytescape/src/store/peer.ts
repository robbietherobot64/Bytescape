import { create } from 'zustand';

/** Tracks online/offline presence for all known P2P peers (keyed by Iroh node ID). */
export interface PeerState {
    /** Map of node_id → online status */
    peerStatuses: Record<string, 'online' | 'offline'>;
    setPeerStatus: (nodeId: string, status: 'online' | 'offline') => void;
    setPeerStatuses: (statuses: Record<string, 'online' | 'offline'>) => void;
}

/** Zustand store for P2P peer presence — consumed by ChatScreen and friend lists. */
export const usePeerStore = create<PeerState>((set) => ({
    peerStatuses: {},
    setPeerStatus: (nodeId, status) => set((state) => ({
        peerStatuses: { ...state.peerStatuses, [nodeId]: status },
    })),
    setPeerStatuses: (statuses) => set({ peerStatuses: statuses }),
}));

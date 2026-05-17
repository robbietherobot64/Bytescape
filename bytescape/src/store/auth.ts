import { create } from 'zustand';

/** Identity info for the currently authenticated user. */
export interface AuthInfo {
    handle: string;
    did: string;
    /** "bluesky" | "local" */
    source: string;
    /** Bytescape-local username */
    local_username?: string | null;
    /** Whether the identity setup is complete */
    identity_ready: boolean;
}

export interface AuthState {
    auth: AuthInfo | null;
    setAuth: (auth: AuthInfo | null) => void;
}

/** Zustand store for authentication — holds the current user identity (or null when logged out). */
export const useAuthStore = create<AuthState>((set) => ({
    auth: null,
    setAuth: (auth) => set({ auth }),
}));

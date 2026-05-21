import { create } from 'zustand';
import { AuthStatus } from '../types';

export interface AuthState {
    auth: AuthStatus | null;
    setAuth: (auth: AuthStatus | null) => void;
}

/** Zustand store for authentication — holds the current user identity (or null when logged out). */
export const useAuthStore = create<AuthState>((set) => ({
    auth: null,
    setAuth: (auth) => set({ auth }),
}));

import { create } from 'zustand';
import type { ImportProgress } from '../types';

/** Global application state: import progress, error banner, archive count. */
export interface AppState {
    importProgress: ImportProgress | null;
    setImportProgress: (progress: ImportProgress | null) => void;

    globalError: string | null;
    setGlobalError: (error: string | null) => void;

    archiveCount: number;
    setArchiveCount: (count: number) => void;
}

/** Zustand store for top-level app concerns — import progress, global error banner, archive count. */
export const useAppStore = create<AppState>((set) => ({
    importProgress: null,
    setImportProgress: (progress) => set({ importProgress: progress }),

    globalError: null,
    setGlobalError: (error) => set({ globalError: error }),

    archiveCount: 0,
    setArchiveCount: (count) => set({ archiveCount: count }),
}));

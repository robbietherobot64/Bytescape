import { create } from 'zustand';

interface BrowserState {
    /** The webview label currently active (null when no webview tab is active) */
    activeLabel: string | null;
    /** Current URL being displayed by the active webview */
    currentUrl: string | null;
    /** Whether the active webview is loading a page */
    isLoading: boolean;
    setActiveLabel: (label: string | null) => void;
    setCurrentUrl: (url: string | null) => void;
    setIsLoading: (loading: boolean) => void;
}

/** Zustand store for native webview state — URL, loading indicator, and active label. */
export const useBrowserStore = create<BrowserState>((set) => ({
    activeLabel: null,
    currentUrl: null,
    isLoading: false,
    setActiveLabel: (label) => set({ activeLabel: label }),
    setCurrentUrl: (url) => set({ currentUrl: url }),
    setIsLoading: (loading) => set({ isLoading: loading }),
}));

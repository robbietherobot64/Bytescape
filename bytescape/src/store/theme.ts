import { create } from 'zustand';
import { ThemeId } from '../types';

/** Per-variable color overrides keyed by CSS variable name (e.g. "--bg-sidebar"). */
export type ColorOverrides = Record<string, string>;

/** User-uploaded background image persisted as base64 data URL */
export interface UserBackground {
    id: string;
    name: string;
    dataUrl: string;
}

/** Background display mode — cover (full bleed) or tile (repeat pattern) */
export type BackgroundMode = 'cover' | 'tile';

export interface ThemeState {
    activeTheme: ThemeId;
    /** Per-CSS-variable colour overrides applied on top of the active theme */
    customOverrides: ColorOverrides;
    /** Background image/gif URL or CSS gradient for the app root */
    customBackground: string | null;
    /** How the background image is displayed */
    backgroundMode: BackgroundMode;
    /** User-uploaded background images (persisted independently of active background) */
    userBackgrounds: UserBackground[];
    setTheme: (theme: ThemeId) => void;
    setColorOverride: (variable: string, value: string) => void;
    removeColorOverride: (variable: string) => void;
    resetAllOverrides: () => void;
    setCustomBackground: (bg: string | null) => void;
    setBackgroundMode: (mode: BackgroundMode) => void;
    addUserBackground: (bg: UserBackground) => void;
    removeUserBackground: (id: string) => void;
}

/**
 * Zustand store for visual theming — active theme ID, per-variable CSS
 * overrides, custom background images, and user-uploaded background library.
 */
export const useThemeStore = create<ThemeState>((set) => ({
    activeTheme: 'geocities',
    customOverrides: {},
    customBackground: null,
    backgroundMode: 'cover',
    userBackgrounds: [],
    setTheme: (theme) => set({ activeTheme: theme }),
    setColorOverride: (variable, value) =>
        set((s) => ({ customOverrides: { ...s.customOverrides, [variable]: value } })),
    removeColorOverride: (variable) =>
        set((s) => {
            const next = { ...s.customOverrides };
            delete next[variable];
            return { customOverrides: next };
        }),
    resetAllOverrides: () => set({ customOverrides: {}, customBackground: null, backgroundMode: 'cover' }),
    setCustomBackground: (bg) => set({ customBackground: bg }),
    setBackgroundMode: (mode) => set({ backgroundMode: mode }),
    addUserBackground: (bg) =>
        set((s) => {
            if (s.userBackgrounds.some((b) => b.id === bg.id)) return s;
            return { userBackgrounds: [...s.userBackgrounds, bg] };
        }),
    removeUserBackground: (id) =>
        set((s) => ({
            userBackgrounds: s.userBackgrounds.filter((b) => b.id !== id),
            customBackground: s.userBackgrounds.find((b) => b.id === id)?.dataUrl === s.customBackground
                ? null
                : s.customBackground,
        })),
}));

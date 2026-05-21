/**
 * TabActiveContext.tsx — React context signalling whether a tab pane is active.
 *
 * HOW IT WORKS:
 * 1. App.tsx applies a per-screen lifecycle mode (keepalive/suspend/unmount).
 * 2. Mounted panes (keepalive/suspend, plus active unmount panes) are wrapped in
 *    a `TabActiveContext.Provider` whose value is true only for the selected tab.
 * 3. Inactive unmount-mode panes are not rendered at all.
 * 4. Child components call `useTabActive()` to read that boolean.
 * 5. Resource-heavy components (e.g. VideoPlayer) check the flag and
 *    pause / release native resources when the tab becomes inactive,
 *    preventing GStreamer pipeline leaks without imperative DOM hacks.
 *
 * RELATED FILES:
 * - src/App.tsx                          — provides the context value per tab
 * - src/components/VideoPlayer.tsx       — consumes useTabActive() to pause playback
 * - src/components/VideoPlaybackManager.tsx — legacy imperative approach this replaces
 */
import { createContext, useContext } from 'react';

/**
 * Context that tells child components whether their parent tab is currently
 * the active (visible) tab in the app shell.
 *
 * Mounted inactive panes (keepalive/suspend) receive `false`; unmount-mode
 * inactive panes are removed from the tree entirely.
 *
 * Components can use this signal to deterministically release media pipelines
 * and other heavy resources on tab switches.
 */
export const TabActiveContext = createContext<boolean>(true);

/** Returns true if the current component is inside the active tab. */
export function useTabActive(): boolean {
    return useContext(TabActiveContext);
}

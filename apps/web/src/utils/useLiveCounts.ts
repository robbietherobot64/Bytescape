import { useEffect, useRef } from 'react';
import { api } from './api';

/** Live count polling: one shared interval, one batched POST /api/counts per
 *  tick, entries fanned out to every registered uri listener. Displayed
 *  counts equal the server's source counts at display time (fresh_secs 5). */

export interface LiveCountEntry {
  upvotes?: number;
  downvotes?: number;
  likes_count?: number;
  replies_count?: number;
  reaction_counts?: Record<string, number>;
}

type CountsResponse = { counts?: Record<string, LiveCountEntry> };

export const LIVE_COUNTS_INTERVAL_MS = 4000;
export const LIVE_COUNTS_FRESH_SECS = 5;

const listeners = new Map<string, Set<(entry: LiveCountEntry) => void>>();
let interval: number | null = null;
let inFlight = false;

/** One poll cycle: batch every registered uri into POST /api/counts and fan
 *  each returned entry back to that uri's listeners. Any failure is swallowed
 *  — a failed or 404'd endpoint must never clobber displayed counts. */
export async function pollLiveCountsOnce(): Promise<void> {
  if (document.hidden || inFlight || listeners.size === 0) return;
  inFlight = true;
  try {
    const uris = [...listeners.keys()];
    const res = await api<CountsResponse>('/api/counts', {
      method: 'POST',
      body: JSON.stringify({ uris, fresh_secs: LIVE_COUNTS_FRESH_SECS }),
    });
    const counts = res?.counts;
    if (!counts) return;
    for (const uri of Object.keys(counts)) {
      const entry = counts[uri];
      const subs = listeners.get(uri);
      if (!subs || !entry) continue;
      for (const cb of subs) cb(entry);
    }
  } catch {
    // Endpoint missing/failed: keep current displayed counts.
  } finally {
    inFlight = false;
  }
}

/** Resume handler: a hidden tab skips ticks; on return, poll immediately
 *  instead of waiting up to LIVE_COUNTS_INTERVAL_MS for the next tick. */
function handleVisibilityChange() {
  if (!document.hidden) void pollLiveCountsOnce();
}

function startInterval() {
  if (interval !== null) return;
  interval = window.setInterval(() => { void pollLiveCountsOnce(); }, LIVE_COUNTS_INTERVAL_MS);
  document.addEventListener('visibilitychange', handleVisibilityChange);
}

function stopInterval() {
  if (interval === null) return;
  window.clearInterval(interval);
  interval = null;
  document.removeEventListener('visibilitychange', handleVisibilityChange);
}

/** Register a listener for one uri's count entries. Returns the unregister
 *  fn; the shared interval is torn down at zero subscribers. */
export function registerCounts(
  uri: string,
  cb: (entry: LiveCountEntry) => void,
): () => void {
  let subs = listeners.get(uri);
  if (!subs) {
    subs = new Set();
    listeners.set(uri, subs);
  }
  subs.add(cb);
  startInterval();
  let done = false;
  return () => {
    if (done) return;
    done = true;
    const set = listeners.get(uri);
    if (!set) return;
    set.delete(cb);
    if (set.size === 0) {
      listeners.delete(uri);
      if (listeners.size === 0) stopInterval();
    }
  };
}

/** Subscribe `post.id` (the uri) to live count updates. Every returned entry
 *  is fresher server truth; the callback decides how to merge. */
export function useLiveCounts(uri: string, onEntry: (entry: LiveCountEntry) => void): void {
  const cbRef = useRef(onEntry);
  cbRef.current = onEntry;
  useEffect(() => {
    if (!uri) return;
    const unregister = registerCounts(uri, entry => cbRef.current(entry));
    // Refresh immediately on (re)mount so the first paint converges fast.
    void pollLiveCountsOnce();
    return unregister;
  }, [uri]);
}

// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  LIVE_COUNTS_FRESH_SECS,
  LIVE_COUNTS_INTERVAL_MS,
  pollLiveCountsOnce,
  registerCounts,
  type LiveCountEntry,
} from './useLiveCounts';

// jsdom suite for the shared /api/counts poller: batched tick body
// {uris, fresh_secs:5}, hidden-tab suppression, per-uri unsubscribe with
// interval teardown at zero subscribers, and error/404 swallowing — a failed
// endpoint must never clobber displayed counts.

type Spec = { status?: number; body?: unknown };
let calls: { url: string; init?: RequestInit }[] = [];
const routes = new Map<string, (init?: RequestInit) => Spec | Promise<Spec>>();

const routeKey = (url: string, init?: RequestInit) =>
  `${new URL(url, window.location.origin).pathname}${(init?.method ?? 'GET').toUpperCase()}`;

globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
  const url = String(input);
  calls.push({ url, init });
  const handler = routes.get(routeKey(url, init));
  const spec = handler ? await handler(init) : { status: 404, body: 'no route' };
  const status = spec.status ?? 200;
  return {
    ok: status >= 200 && status < 300,
    status,
    headers: {
      get: (k: string) => (k.toLowerCase() === 'content-type' ? 'application/json' : null),
    },
    json: async () => spec.body,
    text: async () => (typeof spec.body === 'string' ? spec.body : JSON.stringify(spec.body ?? {})),
  } as unknown as Response;
}) as typeof fetch;

let hidden = false;
let unsubscribeAll: Array<() => void> = [];

const countCalls = () => calls.filter(c => routeKey(c.url, c.init) === '/api/countsPOST');
const countBody = (c: { init?: RequestInit }) =>
  JSON.parse(String(c.init?.body)) as { uris: string[]; fresh_secs?: number };

const subscribe = (uri: string, cb: (entry: LiveCountEntry) => void) => {
  const off = registerCounts(uri, cb);
  unsubscribeAll.push(off);
  return off;
};

beforeEach(() => {
  vi.useFakeTimers();
  calls = [];
  hidden = false;
  unsubscribeAll = [];
  Object.defineProperty(document, 'hidden', { configurable: true, get: () => hidden });
});

afterEach(() => {
  for (const off of unsubscribeAll) off();
  unsubscribeAll = [];
  vi.useRealTimers();
  routes.clear();
  calls = [];
});

describe('live counts poller (gh-25)', () => {
  it('batches every registered uri into one POST {uris, fresh_secs:5} and fans entries to listeners', async () => {
    const seenA: LiveCountEntry[] = [];
    const seenB: LiveCountEntry[] = [];
    subscribe('at://did:plc:t/app.bsky.feed.post/a', e => seenA.push(e));
    subscribe('at://did:plc:t/app.bsky.feed.post/b', e => seenB.push(e));
    // Endpoint omits uri b from the map entirely.
    routes.set('/api/countsPOST', () => ({
      body: { counts: { 'at://did:plc:t/app.bsky.feed.post/a': { likes_count: 7, replies_count: 2 } } },
    }));

    await pollLiveCountsOnce();

    expect(countCalls()).toHaveLength(1);
    const body = countBody(countCalls()[0]);
    expect([...body.uris].sort()).toEqual([
      'at://did:plc:t/app.bsky.feed.post/a',
      'at://did:plc:t/app.bsky.feed.post/b',
    ]);
    expect(body.fresh_secs).toBe(5);
    expect(LIVE_COUNTS_FRESH_SECS).toBe(5);
    expect(LIVE_COUNTS_INTERVAL_MS).toBe(4000);
    expect(seenA).toEqual([{ likes_count: 7, replies_count: 2 }]);
    expect(seenB).toEqual([]);
  });

  it('skips the tick while the tab is hidden and resumes when visible', async () => {
    subscribe('u1', () => {});
    routes.set('/api/countsPOST', () => ({ body: { counts: { u1: { likes_count: 1 } } } }));

    hidden = true;
    await vi.advanceTimersByTimeAsync(LIVE_COUNTS_INTERVAL_MS);
    expect(countCalls()).toHaveLength(0);

    hidden = false;
    await vi.advanceTimersByTimeAsync(LIVE_COUNTS_INTERVAL_MS);
    expect(countCalls()).toHaveLength(1);
    expect(countBody(countCalls()[0]).uris).toEqual(['u1']);
  });

  it('polls immediately on visibilitychange — no waiting out the interval', async () => {
    subscribe('u1', () => {});
    routes.set('/api/countsPOST', () => ({ body: { counts: { u1: { likes_count: 7 } } } }));

    hidden = true;
    await vi.advanceTimersByTimeAsync(LIVE_COUNTS_INTERVAL_MS);
    expect(countCalls()).toHaveLength(0);

    // Returning to the tab fires visibilitychange once; the poll must land
    // before any further interval tick (0 ms advance), not up to 4 s later.
    hidden = false;
    document.dispatchEvent(new Event('visibilitychange'));
    await vi.advanceTimersByTimeAsync(0);
    expect(countCalls()).toHaveLength(1);
    expect(countBody(countCalls()[0]).uris).toEqual(['u1']);
  });

  it('unsubscribing retires that uri; the shared interval stops at zero subscribers', async () => {
    const offU1 = subscribe('u1', () => {});
    subscribe('u2', () => {});
    routes.set('/api/countsPOST', init => {
      const { uris } = JSON.parse(String(init?.body)) as { uris: string[] };
      return { body: { counts: Object.fromEntries(uris.map(u => [u, { likes_count: 0 }])) } };
    });

    await vi.advanceTimersByTimeAsync(LIVE_COUNTS_INTERVAL_MS);
    expect([...countBody(countCalls()[0]).uris].sort()).toEqual(['u1', 'u2']);

    offU1();
    await vi.advanceTimersByTimeAsync(LIVE_COUNTS_INTERVAL_MS);
    expect(countCalls()).toHaveLength(2);
    expect(countBody(countCalls()[1]).uris).toEqual(['u2']);

    // Last subscriber leaves → interval torn down, no further ticks.
    for (const off of unsubscribeAll) off();
    unsubscribeAll = [];
    await vi.advanceTimersByTimeAsync(LIVE_COUNTS_INTERVAL_MS);
    expect(countCalls()).toHaveLength(2);
  });

  it('swallows 404s and fetch failures — listeners keep their state and later polls still land', async () => {
    const seen: LiveCountEntry[] = [];
    subscribe('u1', e => seen.push(e));

    routes.set('/api/countsPOST', () => ({ status: 404, body: 'no route' }));
    await expect(pollLiveCountsOnce()).resolves.toBeUndefined();
    expect(seen).toEqual([]);

    routes.set('/api/countsPOST', () => {
      throw new Error('boom');
    });
    await expect(pollLiveCountsOnce()).resolves.toBeUndefined();
    expect(seen).toEqual([]);

    routes.set('/api/countsPOST', () => ({ body: { counts: { u1: { likes_count: 3 } } } }));
    await pollLiveCountsOnce();
    expect(seen).toEqual([{ likes_count: 3 }]);
  });
});

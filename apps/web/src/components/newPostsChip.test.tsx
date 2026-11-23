import { describe, expect, it, vi } from 'vitest';
import type { Mock } from 'vitest';
import { createElement } from 'react';
import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import type { FeedPost } from '../utils/api';
import { parseCreatedAt, planFeedMerge } from '../utils/feedMerge';

// The "new posts" chip (regression suite, 2026-11-20). Three production
// bugs made the pill useless on test.bytescape.social:
//   1. planFeedMerge held EVERY unseen post of the ~197-post live batch under
//      Popular, so the pill always showed a huge count (180 new posts).
//   2. The click handler never scrolled — it targeted window.scrollY, but the
//      window can't scroll (html/body/#root are overflow:hidden; the real
//      scroller is the inner .feed-column-scroll).
//   3. It never committed the reader baseline, so the same held set was
//      re-derived on the next load and the pill reappeared immediately.
// The fix: a watermark baseline (newest loaded-or-acked created_at) gates the
// hold, and activateNewPosts scrolls the real scroller, commits the baseline,
// then clears/re-inserts. These tests drive that REAL production code.
//
// Node env, same convention as every other web suite: renderToStaticMarkup +
// browser-global stubs installed BEFORE the module import (no jsdom).

interface PillProps {
  count: number;
  sortMode: string;
  onActivate: () => void;
}
interface PillModule {
  default: (props: PillProps) => ReactNode;
}
interface ApiSource {
  feedApi: Record<string, unknown>;
}

// Replaced modules only — everything else in the render tree stays real code.
const cap = vi.hoisted(() => ({
  pillProps: null as PillProps | null,
  columnProps: null as { scrollRef?: { current: unknown } } | null,
  combined: null as Mock | null,
}));

// The pill mock captures the props FeedLayout passes (so a click-equivalent
// can invoke the REAL handler even at count 0, where the pill renders null)
// and then delegates to the actual component so the idle markup is real code.
vi.mock('./NewPostsPill', async () => {
  const actual = (await vi.importActual('./NewPostsPill')) as PillModule;
  return {
    default: (props: PillProps) => {
      cap.pillProps = props;
      return createElement(actual.default, props);
    },
  };
});

// The column holds the scroll ref under test; render it as a void stub and
// keep FeedLayout's five interest helpers (its own imports from this module).
vi.mock('./FeedColumn', () => ({
  default: (props: { scrollRef?: { current: unknown } }) => {
    cap.columnProps = props;
    return null;
  },
  loadSavedInterests: async () => [] as string[],
  loadCachedInterests: () => [] as string[],
  saveInterests: () => {},
  isOnboarded: () => true,
}));

// The events-ui BARREL pulls EventsLayout → map-ui → leaflet, which reads
// `document` at module load — and this suite runs in node (same constraint
// documented in sourcesPanel.test.tsx, which imports the browser-free panel
// module directly). The search/panel columns aren't under test.
vi.mock('@bytescape/events-ui', () => ({
  SourceSearch: () => null,
  SourcesPanel: () => null,
}));

// Contain the real loadFeed pipeline: the API shape stays production-typed,
// but the network is a stub so the refresh path in the handler can run.
vi.mock('../utils/api', async (importOriginal) => {
  const actual = (await importOriginal()) as ApiSource;
  cap.combined = vi.fn(async () => ({ items: [] as FeedPost[], cursor: null, has_more: false }));
  return { ...actual, feedApi: { ...actual.feedApi, combined: cap.combined } };
});

// Browser-global stubs must exist BEFORE the FeedLayout module graph
// evaluates: FeedLayout.tsx and utils/api.ts read `window.location` at module
// load. A static import would evaluate those modules first and crash in the
// node env, so the layout is loaded after the stubs via await import()
// (test-only module loading boundary).
const g = globalThis as Record<string, unknown>;
g.window = {
  location: { hostname: 'test.bytescape.social' },
  dispatchEvent: () => true,
  addEventListener: () => {},
  removeEventListener: () => {},
};
// Mutable so each render case picks a sort path: null (default → 'new'), or
// any non-'new' string for the ranked branch ('popular' would MIGRATE to 'new').
let storedFeedSort: string | null = null;
g.localStorage = {
  getItem: (key: string) => (key === 'bytescape_feed_sort' ? storedFeedSort : null),
  setItem: () => {},
  removeItem: () => {},
};

const { default: FeedLayout, activateNewPosts } = await import('./FeedLayout');

function post(id: string, created_at: string): FeedPost {
  return { id, created_at } as FeedPost;
}

describe('activateNewPosts (the handler the pill invokes)', () => {
  it('acks by scrolling the feed column to the top first — the window never scrolls', () => {
    const scrollTo = vi.fn();
    activateNewPosts({
      scrollContainer: { scrollTo },
      held: [],
      pending: [],
      watermarkRef: { current: null },
      sortMode: 'popular',
      clearBuffers: vi.fn(),
      insertAtTop: vi.fn(),
      refresh: vi.fn(),
    });
    expect(scrollTo).toHaveBeenCalledWith({ top: 0, behavior: 'smooth' });
  });

  it('commits the baseline on ack: the identical live batch re-plans to zero held (no re-count)', () => {
    const top = parseCreatedAt('2026-11-17T10:00:00Z')!;
    const batch = [post('fresh', '2026-11-17T11:00:00Z'), post('below', '2026-11-17T09:00:00Z')];
    const watermarkRef = { current: top };

    const before = planFeedMerge(batch, new Set(), top, 'popular', 'live', watermarkRef.current);
    expect(before.held.map((p) => p.id)).toEqual(['fresh']);

    activateNewPosts({
      scrollContainer: { scrollTo: vi.fn() },
      held: before.held,
      pending: [],
      watermarkRef,
      sortMode: 'popular',
      clearBuffers: vi.fn(),
      insertAtTop: vi.fn(),
      refresh: vi.fn(),
    });

    // The ack advanced the baseline to the newest acked post…
    expect(watermarkRef.current).toBe(parseCreatedAt('2026-11-17T11:00:00Z')!);
    // …so the SAME batch no longer produces a chip (bug 3: reappeared at 178).
    const after = planFeedMerge(batch, new Set(), top, 'popular', 'live', watermarkRef.current);
    expect(after.held).toEqual([]);
    // While a genuinely-newer arrival still chips after the ack.
    const later = planFeedMerge([post('later', '2026-11-17T12:00:00Z')], new Set(), top, 'popular', 'live', watermarkRef.current);
    expect(later.held.map((p) => p.id)).toEqual(['later']);
  });

  it('ack under a ranked sort clears the buffers and refreshes the feed', () => {
    const clearBuffers = vi.fn();
    const insertAtTop = vi.fn();
    const refresh = vi.fn();
    activateNewPosts({
      scrollContainer: { scrollTo: vi.fn() },
      held: [post('held', '2026-11-17T11:00:00Z')],
      pending: [post('pending', '2026-11-17T11:30:00Z')],
      watermarkRef: { current: null },
      sortMode: 'popular',
      clearBuffers,
      insertAtTop,
      refresh,
    });
    expect(clearBuffers).toHaveBeenCalledTimes(1);
    expect(refresh).toHaveBeenCalledTimes(1);
    expect(insertAtTop).not.toHaveBeenCalled();
  });

  it('ack under New inserts the pending arrivals at the top without reloading', () => {
    const pending = [post('arrival', '2026-11-17T11:00:00Z')];
    const clearBuffers = vi.fn();
    const insertAtTop = vi.fn();
    const refresh = vi.fn();
    activateNewPosts({
      scrollContainer: { scrollTo: vi.fn() },
      held: [],
      pending,
      watermarkRef: { current: null },
      sortMode: 'new',
      clearBuffers,
      insertAtTop,
      refresh,
    });
    expect(clearBuffers).toHaveBeenCalledTimes(1);
    expect(insertAtTop).toHaveBeenCalledWith(pending);
    expect(refresh).not.toHaveBeenCalled();
  });
});

describe('FeedLayout wiring (real component render)', () => {
  it('renders no chip when nothing is new — the real pill returns null at count 0', () => {
    storedFeedSort = null; // default sort: 'new'
    const html = renderToStaticMarkup(createElement(FeedLayout, {}));
    expect(html).not.toContain('feed-new-posts-pill');
  });

  it('pill activation runs the real handler: scrolls the feed column to the top and refreshes', async () => {
    storedFeedSort = 'hot'; // any non-'new' sort takes the ranked refresh path
    const html = renderToStaticMarkup(createElement(FeedLayout, {}));
    expect(html).not.toContain('feed-new-posts-pill');

    expect(cap.columnProps).not.toBeNull();
    expect(cap.pillProps).not.toBeNull();
    // renderToStaticMarkup never attaches refs — hand the scroll container to
    // the threaded ref exactly where the DOM would.
    const container = { scrollTo: vi.fn() };
    cap.columnProps!.scrollRef!.current = container;

    // The REAL onClick FeedLayout passes into the pill.
    cap.pillProps!.onActivate();

    expect(container.scrollTo).toHaveBeenCalledWith({ top: 0, behavior: 'smooth' });
    // The ranked path reloads: the real loadFeed must have reached the API.
    await vi.waitFor(() => expect(cap.combined).toHaveBeenCalled());
  });
});

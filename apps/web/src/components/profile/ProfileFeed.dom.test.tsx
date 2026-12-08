// @vitest-environment jsdom
import { describe, expect, it, beforeEach, afterEach } from 'vitest';
import { act } from 'react';
import type { ReactElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import ProfileFeed from './ProfileFeed';

// jsdom suite for the profile feed's load-failure surface (owner bug: the
// header showed "2 posts" while the list below silently rendered the empty
// state on API failure). Covers: (1) a 5xx feed response renders the
// `role="alert"` banner and NOT the "No posts yet" empty state; (2) a
// successful empty feed still renders the empty state.

(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;

// Node 26 defines a global `localStorage` getter that resolves to `undefined`
// (it requires --localstorage-file), and jsdom's `window.localStorage` is
// shadowed along with it. Install a minimal in-memory Storage so token/session
// reads behave like the browser. This also affects the pre-existing
// accountSwitcher dom suite, which fails the same way without it.
if (typeof localStorage === 'undefined' || !localStorage) {
  const store = new Map<string, string>();
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true,
    writable: true,
    value: {
      getItem: (k: string) => (store.has(k) ? store.get(k)! : null),
      setItem: (k: string, v: string) => { store.set(k, String(v)); },
      removeItem: (k: string) => { store.delete(k); },
      clear: () => { store.clear(); },
      key: (i: number) => Array.from(store.keys())[i] ?? null,
      get length() { return store.size; },
    },
  });
}

type Spec = { status?: number; body?: unknown };
const routes = new Map<string, (init?: RequestInit) => Spec | Promise<Spec>>();

const routeKey = (url: string, init?: RequestInit) =>
  `${new URL(url, window.location.origin).pathname}${(init?.method ?? 'GET').toUpperCase()}`;

globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
  const url = String(input);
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

const tick = () => new Promise<void>(r => setTimeout(r, 0));

async function flush() {
  await act(async () => { await tick(); await tick(); });
}

let container: HTMLDivElement;
let root: Root;

async function mount(element: ReactElement) {
  container = document.createElement('div');
  document.body.appendChild(container);
  root = createRoot(container);
  await act(async () => { root.render(element); });
  await flush();
}

beforeEach(() => {
  routes.clear();
  localStorage.clear();
});

afterEach(() => {
  act(() => { root.unmount(); });
  container.remove();
});

describe('ProfileFeed load failure', () => {
  it('shows the alert banner instead of the empty state on a 5xx feed', async () => {
    routes.set('/api/profile/alice/feedGET', () => ({
      status: 500,
      body: 'feed exploded',
    }));
    await mount(<ProfileFeed username="alice" isOwnProfile={false} />);
    const alert = container.querySelector('[role="alert"]');
    expect(alert).toBeTruthy();
    expect(alert!.textContent).toContain("Couldn't load posts:");
    expect(alert!.textContent).toContain('feed exploded');
    expect(alert!.querySelector('button')?.textContent).toBe('Retry');
    expect(container.textContent).not.toContain('No posts yet');
  });

  it('renders the empty state when the feed succeeds with no posts', async () => {
    routes.set('/api/profile/alice/feedGET', () => ({
      body: { items: [], has_more: false, cursor: null },
    }));
    await mount(<ProfileFeed username="alice" isOwnProfile={false} />);
    expect(container.querySelector('[role="alert"]')).toBeNull();
    expect(container.textContent).toContain('No posts yet');
  });

  it('renders post content when the feed succeeds', async () => {
    routes.set('/api/profile/alice/feedGET', () => ({
      body: {
        items: [
          {
            id: 'p1',
            content: 'hello fediverse',
            created_at: '2026-11-20T12:00:00Z',
            author: { handle: 'alice', display_name: 'Alice' },
            media: [],
          },
        ],
        has_more: false,
        cursor: null,
      },
    }));
    await mount(<ProfileFeed username="alice" isOwnProfile={false} />);
    expect(container.textContent).toContain('hello fediverse');
    expect(container.querySelector('[role="alert"]')).toBeNull();
  });
});

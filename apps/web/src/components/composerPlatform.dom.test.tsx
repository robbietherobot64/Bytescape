// @vitest-environment jsdom
import { describe, expect, it, beforeEach, afterEach } from 'vitest';
import { act } from 'react';
import type { ReactElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import ComposerModal from './ComposerModal';

// jsdom suite for the composer's platform toggles (owner bug: only Bluesky
// shipped as a posting target). Covers: (1) a native atproto/bytescape
// posting identity adds a default-selected "Bytescape" toggle; (2) with no
// native identity the Bytescape toggle is absent; (3) linked providers drive
// which crosspost toggles render.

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

function toggleNames(): string[] {
  return Array.from(container.querySelectorAll('.platform-toggle-name')).map(
    el => el.textContent ?? '',
  );
}

function toggleSelected(name: string): boolean {
  const toggles = Array.from(container.querySelectorAll('.platform-toggle'));
  const hit = toggles.find(
    t => t.querySelector('.platform-toggle-name')?.textContent === name,
  );
  expect(hit, `toggle "${name}" should exist`).toBeTruthy();
  return hit!.classList.contains('selected');
}

beforeEach(() => {
  routes.clear();
  localStorage.clear();
  routes.set('/api/accountsGET', () => ({
    body: [
      {
        id: 'la-1',
        provider: 'mastodon',
        external_username: 'alice',
        created_at: '2026-11-01T00:00:00Z',
        imported_follows: 0,
      },
    ],
  }));
});

afterEach(() => {
  act(() => { root.unmount(); });
  container.remove();
});

describe('ComposerModal platform toggles', () => {
  it('shows a default-selected Bytescape toggle when a native identity exists', async () => {
    routes.set('/api/settings/posting-identitiesGET', () => ({
      body: [
        {
          protocol: 'atproto',
          identity_type: 'bytescape',
          linked_account_id: null,
          external_username: null,
        },
      ],
    }));
    await mount(
      <ComposerModal onClose={() => {}} onPost={() => {}} />,
    );
    const names = toggleNames();
    expect(names).toContain('Bytescape');
    expect(toggleSelected('Bytescape')).toBe(true);
    // Mastodon is linked -> shown and default-selected alongside native.
    expect(names).toContain('Mastodon');
    expect(toggleSelected('Mastodon')).toBe(true);
    // Bluesky is not linked -> filtered out.
    expect(names).not.toContain('Bluesky');
  });

  it('omits the Bytescape toggle when there is no native identity', async () => {
    routes.set('/api/settings/posting-identitiesGET', () => ({ body: [] }));
    await mount(
      <ComposerModal onClose={() => {}} onPost={() => {}} />,
    );
    expect(toggleNames()).not.toContain('Bytescape');
    expect(toggleNames()).toContain('Mastodon');
  });

  it('omits the Bytescape toggle when the identities endpoint fails', async () => {
    routes.set('/api/settings/posting-identitiesGET', () => ({
      status: 500,
      body: 'boom',
    }));
    await mount(
      <ComposerModal onClose={() => {}} onPost={() => {}} />,
    );
    expect(toggleNames()).not.toContain('Bytescape');
    expect(toggleNames()).toContain('Mastodon');
  });
});

// @vitest-environment jsdom
import { describe, expect, it, beforeEach, afterEach, vi } from 'vitest';
import type { MockInstance } from 'vitest';
import { act } from 'react';
import type { ReactElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import AccountSwitcherPopup from './AccountSwitcherPopup';
import { disposeMatrixClient } from '../utils/matrix';
import { getSavedAccounts } from '../utils/api';

// jsdom DOM suite for the account switcher popup (task 6.3): real events,
// real api() URL construction, a stubbed fetch. Covers the four behaviours
// from the pending spec: (1) switch persists the current pair first, rotates
// the target's refresh token, lands the rotated pair active AND in the saved
// entry, verifies via /api/auth/session, then disposes + reloads; (2) a 401
// on refresh prunes the dead entry with no verify/reload; (3) remove revokes
// remotely and only deletes locally on ok (keeps on 5xx); (4) add account
// clears session-scoped keys, preserves the saved list, never revokes.

(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;

vi.mock('../utils/matrix', () => ({ disposeMatrixClient: vi.fn() }));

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

// Promise.withResolvers is unavailable at this tsconfig lib level (es2024
// needed), so the executor form is required here.
const tick = () => new Promise<void>(r => setTimeout(r, 0));

async function flush() {
  await act(async () => { await tick(); await tick(); });
}

async function click(el: Element) {
  await act(async () => {
    el.dispatchEvent(new window.MouseEvent('click', { bubbles: true, cancelable: true }));
    await tick();
    await tick();
  });
}

let container: HTMLDivElement;
let root: Root;

async function mount(element: ReactElement) {
  container = document.createElement('div');
  document.body.appendChild(container);
  root = createRoot(container);
  await act(async () => {
    root.render(element);
    await tick();
    await tick();
  });
}

// tokenUser decodes the payload segment with atob — a plain base64 JSON
// claim works; no signature check happens client-side.
const jwt = (username: string) =>
  `${btoa(JSON.stringify({ alg: 'none' }))}.${btoa(JSON.stringify({ username, sub: `did:${username}` }))}.sig`;

const refreshBody = (init?: RequestInit) => JSON.parse(String(init?.body ?? '{}')) as { refresh_token: string };

// jsdom's location.reload is unforgeable (spyOn fails), so the whole
// location object is stubbed with a mock reload. Snapshot the real parts the
// fetch stub's routeKey needs, captured before any stubbing.
const LOCATION_PARTS = {
  origin: window.location.origin,
  hostname: window.location.hostname,
  pathname: window.location.pathname,
  href: window.location.href,
};
let reloadMock: MockInstance;
let toasts: string[] = [];
const onToast = (e: Event) => {
  toasts.push((e as CustomEvent<{ message: string }>).detail.message);
};

const rowFor = (username: string) =>
  Array.from(container.querySelectorAll<HTMLElement>('.account-switcher-row'))
    .find(r => (r.textContent ?? '').includes(`@${username}`));

const seed = () => {
  localStorage.setItem('bytescape_token', jwt('alice'));
  localStorage.setItem('bytescape_refresh_token', 'r-alice');
  localStorage.setItem('bytescape_enc_privkey', 'priv');
  localStorage.setItem('bytescape_sso_next', '/next');
  sessionStorage.setItem('bytescape_invite', 'inv');
  localStorage.setItem('bytescape_saved_accounts', JSON.stringify([
    { username: 'alice', access_token: jwt('alice'), refresh_token: 'r-alice' },
    { username: 'bob', access_token: jwt('bob'), refresh_token: 'r-bob' },
  ]));
};

beforeEach(() => {
  localStorage.clear();
  sessionStorage.clear();
  calls = [];
  routes.clear();
  toasts = [];
  seed();
  reloadMock = vi.fn();
  vi.stubGlobal('location', { ...LOCATION_PARTS, reload: reloadMock });
  window.addEventListener('bytescape:toast', onToast);
});

afterEach(async () => {
  window.removeEventListener('bytescape:toast', onToast);
  vi.unstubAllGlobals();
  if (root) {
    const r = root;
    root = undefined as unknown as Root;
    await act(async () => { r.unmount(); });
    container.remove();
  }
  vi.mocked(disposeMatrixClient).mockClear();
});

describe('AccountSwitcherPopup (task 6.3)', () => {
  it('switches: persists current pair, rotates target, verifies, disposes + reloads', async () => {
    routes.set('/api/auth/refreshPOST', (init) => {
      expect(refreshBody(init)).toEqual({ refresh_token: 'r-bob' });
      return { body: { access_token: jwt('bob'), refresh_token: 'r-bob2' } };
    });
    let sessionHits = 0;
    routes.set('/api/auth/sessionGET', () => {
      sessionHits += 1;
      return { body: { user_id: 'did:bob', username: 'bob', dids: [] } };
    });

    await mount(<AccountSwitcherPopup onClose={() => {}} />);
    const sw = rowFor('bob')!.querySelector('button')!;
    expect(sw.textContent).toBe('Switch');
    await click(sw);
    await flush();

    // Rotated pair is active AND saved under bob; alice was persisted
    // (with her original pair) BEFORE the rotation touched the active slot.
    const saved = getSavedAccounts();
    expect(saved.find(e => e.username === 'bob')).toEqual({
      username: 'bob', access_token: jwt('bob'), refresh_token: 'r-bob2',
    });
    expect(saved.find(e => e.username === 'alice')!.refresh_token).toBe('r-alice');
    expect(localStorage.getItem('bytescape_token')).toBe(jwt('bob'));
    expect(localStorage.getItem('bytescape_refresh_token')).toBe('r-bob2');
    expect(sessionHits).toBe(1);
    expect(disposeMatrixClient).toHaveBeenCalledTimes(1);
    expect(reloadMock).toHaveBeenCalledTimes(1);
    expect(toasts).toEqual([]);
  });

  it('401 on refresh prunes the dead entry: no verify, no reload', async () => {
    routes.set('/api/auth/refreshPOST', () => ({ status: 401, body: { message: 'Refresh token revoked' } }));

    await mount(<AccountSwitcherPopup onClose={() => {}} />);
    await click(rowFor('bob')!.querySelector('button')!);
    await flush();

    expect(getSavedAccounts().map(e => e.username)).toEqual(['alice']);
    expect(calls.some(c => c.url.includes('/api/auth/session'))).toBe(false);
    expect(reloadMock).not.toHaveBeenCalled();
    expect(disposeMatrixClient).not.toHaveBeenCalled();
    expect(toasts).toEqual(['No session for bob — sign in again.']);
    expect(rowFor('bob')).toBeUndefined();
  });

  it('remove: revokes remotely with the entry token, deletes locally on ok', async () => {
    routes.set('/api/auth/logoutPOST', (init) => {
      expect(refreshBody(init)).toEqual({ refresh_token: 'r-bob' });
      return { body: { ok: true } };
    });

    await mount(<AccountSwitcherPopup onClose={() => {}} />);
    await click(container.querySelector<HTMLElement>('[aria-label="Remove bob"]')!);
    await flush();

    expect(calls.some(c => c.url.includes('/api/auth/logout'))).toBe(true);
    expect(getSavedAccounts().map(e => e.username)).toEqual(['alice']);
    expect(toasts).toEqual([]);
  });

  it('remove: keeps the entry when revoke fails (5xx)', async () => {
    routes.set('/api/auth/logoutPOST', () => ({ status: 500, body: { message: 'boom' } }));

    await mount(<AccountSwitcherPopup onClose={() => {}} />);
    await click(container.querySelector<HTMLElement>('[aria-label="Remove bob"]')!);
    await flush();

    expect(getSavedAccounts().map(e => e.username)).toEqual(['alice', 'bob']);
    expect(toasts).toEqual(['Could not revoke that session remotely — entry kept.']);
  });

  it('add account: clears session keys, keeps saved list, no revoke, reloads', async () => {
    await mount(<AccountSwitcherPopup onClose={() => {}} />);
    await click(container.querySelector<HTMLElement>('.account-switcher-add')!);
    await flush();

    for (const k of ['bytescape_token', 'bytescape_refresh_token', 'bytescape_enc_privkey', 'bytescape_sso_next']) {
      expect(localStorage.getItem(k)).toBeNull();
    }
    expect(sessionStorage.getItem('bytescape_invite')).toBeNull();
    expect(getSavedAccounts().map(e => e.username)).toEqual(['alice', 'bob']);
    expect(calls.some(c => c.url.includes('/api/auth/logout'))).toBe(false);
    expect(calls).toEqual([]);
    expect(reloadMock).toHaveBeenCalledTimes(1);
  });
});

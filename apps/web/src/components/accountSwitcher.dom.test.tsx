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
// (owner QA 2026-11-22, task 6.2) opens a compact inline view without touching
// the session, native sign-in completes inline with stash-before-overwrite, a
// blocked popup toasts without an authorize request, and child-window
// postMessage results are origin+source restricted (error toasts, complete
// lands the pair atomically with the private key).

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

  it('add account: opens the compact view — session, saved list, invite untouched; no request', async () => {
    await mount(<AccountSwitcherPopup onClose={() => {}} />);
    await click(container.querySelector<HTMLElement>('[aria-label="Add account"]')!);
    await flush();

    expect(container.querySelector('form.account-switcher-form')).not.toBeNull();
    expect(container.querySelector('[aria-label="Email"]')).not.toBeNull();
    expect(container.querySelector('[aria-label="Password"]')).not.toBeNull();
    expect(localStorage.getItem('bytescape_token')).toBe(jwt('alice'));
    expect(localStorage.getItem('bytescape_refresh_token')).toBe('r-alice');
    expect(localStorage.getItem('bytescape_enc_privkey')).toBe('priv');
    expect(sessionStorage.getItem('bytescape_invite')).toBe('inv');
    expect(getSavedAccounts().map(e => e.username)).toEqual(['alice', 'bob']);
    expect(calls).toEqual([]);
    expect(reloadMock).not.toHaveBeenCalled();
    expect(toasts).toEqual([]);
  });

  it('native add: completes inline — stashes the rotated current pair before landing', async () => {
    // The active refresh has rotated since the saved list was last written.
    localStorage.setItem('bytescape_refresh_token', 'r-alice-rotated');
    routes.set('/api/auth/loginPOST', () => ({
      body: { access_token: jwt('carol'), refresh_token: 'r-carol', user_id: 'did:carol', username: 'carol' },
    }));

    await mount(<AccountSwitcherPopup onClose={() => {}} />);
    await click(container.querySelector<HTMLElement>('[aria-label="Add account"]')!);
    await flush();

    const form = container.querySelector<HTMLFormElement>('form.account-switcher-form')!;
    const setValue = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')!.set!;
    const emailInput = form.querySelector<HTMLInputElement>('[aria-label="Email"]')!;
    const pwInput = form.querySelector<HTMLInputElement>('[aria-label="Password"]')!;
    setValue.call(emailInput, 'carol@example.test');
    emailInput.dispatchEvent(new window.Event('input', { bubbles: true }));
    setValue.call(pwInput, 'pw');
    pwInput.dispatchEvent(new window.Event('input', { bubbles: true }));
    await flush();

    await act(async () => {
      form.dispatchEvent(new window.Event('submit', { bubbles: true, cancelable: true }));
      await tick(); await tick();
    });
    await flush();

    // alice was stashed with her ROTATED pair before carol's pair overwrote
    // the active slot (stash-before-overwrite, no await in between).
    const saved = getSavedAccounts();
    expect(saved.find((e) => e.username === 'alice')!.refresh_token).toBe('r-alice-rotated');
    expect(saved.find((e) => e.username === 'carol')).toEqual({
      username: 'carol', access_token: jwt('carol'), refresh_token: 'r-carol',
    });
    expect(localStorage.getItem('bytescape_token')).toBe(jwt('carol'));
    expect(localStorage.getItem('bytescape_refresh_token')).toBe('r-carol');
    expect(reloadMock).toHaveBeenCalledTimes(1);
    expect(toasts).toEqual([]);
  });

  it('oauth: blocked popup toasts and never hits the authorize endpoint', async () => {
    await mount(<AccountSwitcherPopup onClose={() => {}} />);
    await click(container.querySelector<HTMLElement>('[aria-label="Add account"]')!);
    await flush();

    vi.spyOn(window, 'open').mockReturnValue(null);
    await click(container.querySelector<HTMLElement>('.account-switcher-oauth-btn')!);
    await flush();

    expect(toasts).toEqual(['Pop-up blocked — allow pop-ups for this site.']);
    expect(calls.some((c) => c.url.includes('/api/auth/bluesky/authorize'))).toBe(false);
    expect(reloadMock).not.toHaveBeenCalled();
    vi.mocked(window.open).mockRestore();
  });

  it('message: rejects wrong origin and wrong source; error result toasts without activating', async () => {
    const child = { location: { href: '' }, close: vi.fn(), closed: false };
    vi.spyOn(window, 'open').mockReturnValue(child as unknown as Window);
    routes.set('/api/auth/bluesky/authorizeGET', () => ({ body: { url: 'https://bsky.test/oauth' } }));

    await mount(<AccountSwitcherPopup onClose={() => {}} />);
    await click(container.querySelector<HTMLElement>('[aria-label="Add account"]')!);
    await flush();
    await click(container.querySelector<HTMLElement>('.account-switcher-oauth-btn')!);
    await flush();

    const complete = {
      type: 'bytescape:addAccount',
      result: 'complete',
      access_token: jwt('carol'),
      refresh_token: 'r-carol',
    };
    const dispatch = (data: unknown, origin: string, source: Window | null) =>
      act(async () => {
        window.dispatchEvent(new MessageEvent('message', { data, origin, source }));
        await tick(); await tick();
      });

    // Right window, wrong origin → ignored.
    await dispatch(complete, 'https://evil.test', child as unknown as Window);
    expect(localStorage.getItem('bytescape_token')).toBe(jwt('alice'));
    expect(reloadMock).not.toHaveBeenCalled();

    // Right origin, wrong source (not the child we opened) → ignored.
    await dispatch(complete, window.location.origin, window);
    expect(localStorage.getItem('bytescape_token')).toBe(jwt('alice'));
    expect(reloadMock).not.toHaveBeenCalled();

    // Right origin + source, error result → surfaces as a toast, still inactive.
    await dispatch(
      { type: 'bytescape:addAccount', result: 'error', message: 'BLUESKY_OAUTH_ERROR: Missing code or state' },
      window.location.origin,
      child as unknown as Window,
    );
    expect(toasts).toEqual(['BLUESKY_OAUTH_ERROR: Missing code or state']);
    expect(localStorage.getItem('bytescape_token')).toBe(jwt('alice'));
    expect(getSavedAccounts().map((e) => e.username)).toEqual(['alice', 'bob']);
    expect(reloadMock).not.toHaveBeenCalled();
    vi.mocked(window.open).mockRestore();
  });

  it('message complete: lands the new pair atomically with the private key', async () => {
    const child = { location: { href: '' }, close: vi.fn(), closed: false };
    vi.spyOn(window, 'open').mockReturnValue(child as unknown as Window);
    routes.set('/api/auth/bluesky/authorizeGET', () => ({ body: { url: 'https://bsky.test/oauth' } }));

    await mount(<AccountSwitcherPopup onClose={() => {}} />);
    await click(container.querySelector<HTMLElement>('[aria-label="Add account"]')!);
    await flush();
    await click(container.querySelector<HTMLElement>('.account-switcher-oauth-btn')!);
    await flush();

    await act(async () => {
      window.dispatchEvent(new MessageEvent('message', {
        data: {
          type: 'bytescape:addAccount',
          result: 'complete',
          access_token: jwt('carol'),
          refresh_token: 'r-carol',
          enc_privkey: 'priv-new',
        },
        origin: window.location.origin,
        source: child as unknown as Window,
      }));
      await tick(); await tick();
    });
    await flush();

    expect(localStorage.getItem('bytescape_enc_privkey')).toBe('priv-new');
    expect(localStorage.getItem('bytescape_token')).toBe(jwt('carol'));
    expect(localStorage.getItem('bytescape_refresh_token')).toBe('r-carol');
    const saved = getSavedAccounts();
    expect(saved.find((e) => e.username === 'alice')!.refresh_token).toBe('r-alice');
    expect(saved.find((e) => e.username === 'carol')).toBeDefined();
    expect(reloadMock).toHaveBeenCalledTimes(1);
    expect(toasts).toEqual([]);
    vi.mocked(window.open).mockRestore();
  });
});

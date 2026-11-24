// @vitest-environment jsdom
import { describe, expect, it, beforeEach, afterEach } from 'vitest';
import { act, createElement } from 'react';
import type { ReactElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import SidebarNav from './SidebarNav';
import type { TabName } from './tabs';
import type { NotificationItem } from '../utils/api';

// jsdom DOM suite for the round-11 nav notifications cluster: real events,
// real api() URL construction, a stubbed fetch. Covers: nav order
// (Notifications strictly first), the unread badge on the nav item, the compact
// panel (items + Mark all read), "See all notifications ->" wiring to the
// full notifications screen, and the read-all -> bytescape:notificationsChanged
// -> refetch loop that clears the badge.

(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;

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

const tick = () => new Promise(r => setTimeout(r, 0));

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

let navigated: TabName[] = [];
const onNavigate = (t: TabName) => { navigated.push(t); };

// Stateful backend stub: read-all actually flips server state, so the
// mark-all-read -> event -> refetch round trip is exercised end to end.
let unread = 3;
let items: NotificationItem[] = [];

const mkItem = (over: Partial<NotificationItem>): NotificationItem => ({
  id: 'n1',
  notification_type: 'like',
  title: 'liked your post',
  body: null,
  data: { actor_handle: 'alice' },
  read: false,
  created_at: '2026-11-21T10:00:00Z',
  dedupe_key: null,
  actor_id: null,
  network: 'bluesky',
  ...over,
});

beforeEach(() => {
  calls = [];
  navigated = [];
  unread = 3;
  items = [
    mkItem({ id: 'n1', read: false }),
    mkItem({ id: 'n2', notification_type: 'follow', title: 'followed you', read: true, data: { actor_handle: 'bob' } }),
  ];
  routes.clear();
  routes.set('/api/notificationsGET', () => ({ body: { notifications: items } }));
  routes.set('/api/notifications/unread-countGET', () => ({ body: { count: unread } }));
  routes.set('/api/notifications/read-allPOST', () => {
    unread = 0;
    items = items.map(x => ({ ...x, read: true }));
    return { body: { status: 'ok' } };
  });
  routes.set('/api/notifications/n1/readPOST', () => ({ body: { status: 'ok' } }));
});

afterEach(async () => {
  if (root) await act(async () => { root.unmount(); });
  container?.remove();
  // @ts-expect-error releasing for the next test
  root = undefined;
  // @ts-expect-error releasing for the next test
  container = undefined;
});

const navButtons = () => Array.from(container.querySelectorAll<HTMLElement>('.sidebar-nav-item'));
const findNav = (label: string) =>
  navButtons().findIndex(b => (b.textContent ?? '').includes(label));
const notifButton = () => container.querySelector<HTMLElement>('[aria-label^="Notifications"]');
const panel = () => container.querySelector('[role="dialog"][aria-label="Recent notifications"]');

describe('SidebarNav notifications cluster (round 11)', () => {
  it('orders Notifications first and shows the unread badge on the nav item', async () => {
    await mount(<SidebarNav activeTab="Feed" onNavigate={onNavigate} onLogout={() => {}} />);
    await flush();

    const iNotif = findNav('Notifications');
    const iFeed = findNav('Feed');
    expect(iNotif).toBe(0);
    expect(iFeed).toBeGreaterThan(iNotif);

    const btn = notifButton()!;
    expect(btn).not.toBeNull();
    expect(btn.querySelector('.nav-badge')?.textContent).toBe('3');
    expect(btn.getAttribute('aria-label')).toBe('Notifications (3 unread)');
    expect(btn.getAttribute('aria-expanded')).toBe('false');

    // Real api() construction: both endpoints hit.
    expect(calls.some(c => new URL(c.url).pathname === '/api/notifications/unread-count')).toBe(true);
    expect(calls.some(c => new URL(c.url).pathname === '/api/notifications')).toBe(true);
  });

  it('opens the compact panel with recent items, mark-all, and see-all', async () => {
    await mount(<SidebarNav activeTab="Feed" onNavigate={onNavigate} onLogout={() => {}} />);
    await flush();

    await click(notifButton()!);
    const dialog = panel();
    expect(dialog).not.toBeNull();
    expect(notifButton()!.getAttribute('aria-expanded')).toBe('true');

    const rows = dialog!.querySelectorAll('.notification-bell-item');
    expect(rows.length).toBe(2);
    expect(dialog!.textContent).toContain('@alice');
    expect(dialog!.textContent).toContain('liked your post');

    expect(dialog!.querySelector('.notification-bell-markall')?.textContent?.trim()).toBe('Mark all read');
    expect(dialog!.querySelector('.notification-bell-seeall')?.textContent).toContain('See all notifications');
  });

  it('"See all notifications" navigates to the full screen and closes the panel', async () => {
    await mount(<SidebarNav activeTab="Feed" onNavigate={onNavigate} onLogout={() => {}} />);
    await flush();

    await click(notifButton()!);
    await click(panel()!.querySelector('.notification-bell-seeall')!);

    expect(navigated).toEqual(['Notifications']);
    expect(panel()).toBeNull();
    expect(notifButton()!.getAttribute('aria-expanded')).toBe('false');
  });

  it('Mark all read clears the badge through the notificationsChanged refresh loop', async () => {
    await mount(<SidebarNav activeTab="Feed" onNavigate={onNavigate} onLogout={() => {}} />);
    await flush();
    expect(container.querySelector('.nav-badge')).not.toBeNull();

    await click(notifButton()!);
    await click(panel()!.querySelector('.notification-bell-markall')!);
    await flush();

    expect(calls.some(c => new URL(c.url).pathname === '/api/notifications/read-all'
      && (c.init?.method ?? 'GET').toUpperCase() === 'POST')).toBe(true);
    // read-all flipped server state; the dispatched event refetched count=0.
    expect(container.querySelector('.nav-badge')).toBeNull();
    expect(notifButton()!.getAttribute('aria-label')).toBe('Notifications');
  });

  it('clicking a notification marks it read, closes the panel, and opens the screen', async () => {
    await mount(<SidebarNav activeTab="Feed" onNavigate={onNavigate} onLogout={() => {}} />);
    await flush();

    await click(notifButton()!);
    await click(panel()!.querySelectorAll<HTMLElement>('.notification-bell-item')[0]);
    await flush();

    expect(navigated).toEqual(['Notifications']);
    expect(panel()).toBeNull();
    expect(calls.some(c => new URL(c.url).pathname === '/api/notifications/n1/read'
      && (c.init?.method ?? 'GET').toUpperCase() === 'POST')).toBe(true);
    // Optimistic decrement: 3 unread - 1 clicked.
    expect(notifButton()!.querySelector('.nav-badge')?.textContent).toBe('2');
  });
});

// Stale-label cleanup (2026-11-24): nav labels use the current feature names
// (Groups, Classifieds) and carry no legacy Forums/Exchange feature labels.
describe('SidebarNav stale-label cleanup', () => {
  it('labels Groups and Classifieds, with no Forums/Exchange labels', async () => {
    await mount(<SidebarNav activeTab="Feed" onNavigate={onNavigate} onLogout={() => {}} />);
    await flush();

    const text = container.querySelector('.sidebar-nav')?.textContent ?? '';
    expect(text).toContain('Groups');
    expect(text).toContain('Classifieds');
    expect(text).not.toContain('Forums');
    // 'Exchange' must not appear as a rendered label — the tab id stays
    // 'Exchange' internally but every visible label reads Classifieds.
    const visible = Array.from(container.querySelectorAll<HTMLElement>('[aria-label], [title]'))
      .flatMap(el => [el.getAttribute('aria-label') ?? '', el.getAttribute('title') ?? ''])
      .join(' ');
    expect(text).not.toContain('Exchange');
    expect(visible).not.toContain('Exchange');
  });
});

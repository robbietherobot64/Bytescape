// @vitest-environment jsdom
import { describe, expect, it, beforeEach, afterEach } from 'vitest';
import { act, createElement } from 'react';
import type { ReactElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import MobileNav from './MobileNav';
import type { TabName } from './tabs';

// jsdom DOM suite for the mobile bottom nav (mobile polish pass 2026-11-24,
// owner re-order 2026-11-24). Covers: (1) all five items render in the owner's
// order — Notifications, Feed, Profile, Chat, More — with NO compose item
// (the + moved to the corner FAB in App.tsx); (2) Chat toggles the global
// chat panel via `bytescape:toggleChatPanel` instead of selecting a dead
// 'Chat' tab; (3) Feed selects the tab without toggling chat; (4) more routes
// through its prop.
(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;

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

let selected: TabName[] = [];
let moreOpened = 0;
let events: string[] = [];
const onSelectTab = (t: TabName) => { selected.push(t); };
const onOpenMore = () => { moreOpened += 1; };

const record = (e: Event) => { events.push(e.type); };
const byLabel = (label: string) =>
  Array.from(container.querySelectorAll<HTMLElement>('.mobile-nav-item'))
    .find(b => (b.textContent ?? '').includes(label) || b.getAttribute('aria-label') === label);

beforeEach(() => {
  selected = [];
  moreOpened = 0;
  events = [];
  window.addEventListener('bytescape:toggleChatPanel', record);
  window.addEventListener('bytescape:closeChatPanel', record);
});

afterEach(async () => {
  window.removeEventListener('bytescape:toggleChatPanel', record);
  window.removeEventListener('bytescape:closeChatPanel', record);
  if (root) await act(async () => { root.unmount(); });
  container?.remove();
  // @ts-expect-error releasing for the next test
  root = undefined;
  // @ts-expect-error releasing for the next test
  container = undefined;
});

describe('MobileNav bottom bar', () => {
  it('renders Notifications, Feed, Profile, Chat, More in order, no compose item', async () => {
    await mount(
      <MobileNav activeTab="Feed" onSelectTab={onSelectTab} onOpenMore={onOpenMore} />,
    );
    await flush();

    const items = Array.from(container.querySelectorAll<HTMLElement>('.mobile-nav-item'));
    // Visible label is the shortened 'Notifs' (clips at 10px mono in a 5-item
    // row); the accessible name is the full 'Notifications'.
    expect(items.map(b => (b.textContent ?? '').trim())).toEqual([
      'Notifs', 'Feed', 'Profile', 'Chat', '☰More',
    ]);
    expect(byLabel('Notifications')).toBeTruthy();
    // Compose lives in the corner FAB now (App.tsx), never in the bar.
    expect(container.querySelector('.mobile-nav-composer')).toBeNull();
    expect(selected).toEqual([]);
  });

  it('Chat dispatches bytescape:toggleChatPanel and never selects a tab', async () => {
    await mount(
      <MobileNav activeTab="Feed" onSelectTab={onSelectTab} onOpenMore={onOpenMore} />,
    );
    await flush();

    await click(byLabel('Chat')!);
    expect(events).toContain('bytescape:toggleChatPanel');
    expect(selected).toEqual([]);
  });

  it('Feed selects the Feed tab without toggling chat', async () => {
    // Chat-panel closing on tab switch is App.selectTab's single chokepoint
    // (App.tsx dispatches bytescape:closeChatPanel there for every tab change),
    // so MobileNav's Feed button must only route the tab.
    await mount(
      <MobileNav activeTab="Groups" onSelectTab={onSelectTab} onOpenMore={onOpenMore} />,
    );
    await flush();

    await click(byLabel('Feed')!);
    expect(selected).toEqual(['Feed']);
    expect(events).not.toContain('bytescape:toggleChatPanel');
    expect(events).not.toContain('bytescape:closeChatPanel');
  });

  it('more routes through its prop', async () => {
    await mount(
      <MobileNav activeTab="Feed" onSelectTab={onSelectTab} onOpenMore={onOpenMore} />,
    );
    await flush();

    await click(byLabel('More')!);
    expect(moreOpened).toBe(1);
    expect(selected).toEqual([]);
  });

  it('Profile selects the Profile tab', async () => {
    await mount(
      <MobileNav activeTab="Feed" onSelectTab={onSelectTab} onOpenMore={onOpenMore} />,
    );
    await flush();

    await click(byLabel('Profile')!);
    expect(selected).toEqual(['Profile']);
  });

  it('Notifications selects the Notifications tab', async () => {
    await mount(
      <MobileNav activeTab="Feed" onSelectTab={onSelectTab} onOpenMore={onOpenMore} />,
    );
    await flush();

    await click(byLabel('Notifications')!);
    expect(selected).toEqual(['Notifications']);
  });
});

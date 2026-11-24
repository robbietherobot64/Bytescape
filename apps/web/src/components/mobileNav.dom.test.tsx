// @vitest-environment jsdom
import { describe, expect, it, beforeEach, afterEach } from 'vitest';
import { act, createElement } from 'react';
import type { ReactElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import MobileNav from './MobileNav';
import type { TabName } from './tabs';

// jsdom DOM suite for the mobile bottom nav (mobile polish pass 2026-11-24).
// Covers: (1) all five items render; (2) Chat toggles the global chat panel
// via `bytescape:toggleChatPanel` instead of selecting a dead 'Chat' tab;
// (3) Feed selects the tab and closes any open chat panel; (4) compose and
// more route through their props.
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
let composed = 0;
let moreOpened = 0;
let events: string[] = [];
const onSelectTab = (t: TabName) => { selected.push(t); };
const onCompose = () => { composed += 1; };
const onOpenMore = () => { moreOpened += 1; };

const record = (e: Event) => { events.push(e.type); };
const byLabel = (label: string) =>
  Array.from(container.querySelectorAll<HTMLElement>('.mobile-nav-item'))
    .find(b => (b.textContent ?? '').includes(label));

beforeEach(() => {
  selected = [];
  composed = 0;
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
  it('renders Profile, Feed, compose, Chat, and More', async () => {
    await mount(
      <MobileNav activeTab="Feed" onSelectTab={onSelectTab} onOpenMore={onOpenMore} onCompose={onCompose} />,
    );
    await flush();

    expect(byLabel('Profile')).not.toBeUndefined();
    expect(byLabel('Feed')).not.toBeUndefined();
    expect(byLabel('Chat')).not.toBeUndefined();
    expect(byLabel('More')).not.toBeUndefined();
    expect(container.querySelector('.mobile-nav-composer')).not.toBeNull();
    expect(selected).toEqual([]);
  });

  it('Chat dispatches bytescape:toggleChatPanel and never selects a tab', async () => {
    await mount(
      <MobileNav activeTab="Feed" onSelectTab={onSelectTab} onOpenMore={onOpenMore} onCompose={onCompose} />,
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
      <MobileNav activeTab="Groups" onSelectTab={onSelectTab} onOpenMore={onOpenMore} onCompose={onCompose} />,
    );
    await flush();

    await click(byLabel('Feed')!);
    expect(selected).toEqual(['Feed']);
    expect(events).not.toContain('bytescape:toggleChatPanel');
    expect(events).not.toContain('bytescape:closeChatPanel');
  });

  it('compose and more route through their props', async () => {
    await mount(
      <MobileNav activeTab="Feed" onSelectTab={onSelectTab} onOpenMore={onOpenMore} onCompose={onCompose} />,
    );
    await flush();

    await click(container.querySelector('.mobile-nav-composer')!);
    expect(composed).toBe(1);
    expect(selected).toEqual([]);

    await click(byLabel('More')!);
    expect(moreOpened).toBe(1);
    expect(selected).toEqual([]);
  });

  it('Profile selects the Profile tab', async () => {
    await mount(
      <MobileNav activeTab="Feed" onSelectTab={onSelectTab} onOpenMore={onOpenMore} onCompose={onCompose} />,
    );
    await flush();

    await click(byLabel('Profile')!);
    expect(selected).toEqual(['Profile']);
  });
});

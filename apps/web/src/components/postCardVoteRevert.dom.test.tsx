// @vitest-environment jsdom
import { describe, expect, it, beforeEach, afterEach } from 'vitest';
import { act, createElement } from 'react';
import type { ReactElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import PostCard from './PostCard';
import type { FeedPost, GroupRef } from '../utils/api';

// jsdom DOM suite for the group-post 👍/👎 vote chip in the PostCard row.
// Regression: the confirmed-failure revert (`applyServerTruth`) must rebase
// the OPTIMISTIC vote mirror (`shownVoteRef`) from server truth
// (`post.my_vote`). Without that rebase a failed vote leaves the mirror
// flipped, so the retry computes its toggle from stale state: no visible
// change on the second click (its optimistic decrement eats the baseline
// count instead of adding to it) — the chip "does nothing" even though the
// real request goes out.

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

// Gate for a pending POST. Constructor form required: lib is ES2020, no Promise.withResolvers.
function deferred() {
  let resolve!: (s: Spec) => void;
  const promise = new Promise<Spec>(r => { resolve = r; });
  return { promise, resolve };
}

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

let toasts: string[] = [];
const onToast = (e: Event) => {
  toasts.push((e as CustomEvent<{ message: string }>).detail.message);
};

beforeEach(() => {
  calls = [];
  toasts = [];
  window.addEventListener('bytescape:toast', onToast);
});

afterEach(async () => {
  window.removeEventListener('bytescape:toast', onToast);
  if (root) await act(async () => { root.unmount(); });
  container?.remove();
  // @ts-expect-error releasing for the next test
  root = undefined;
  // @ts-expect-error releasing for the next test
  container = undefined;
  routes.clear();
  calls = [];
});

const group: GroupRef = {
  actor_id: 'https://lemmy.world/c/tech',
  name: 'tech',
  instance: 'lemmy.world',
  kind: 'group',
  nsfw: false,
};

const groupPost: FeedPost = {
  id: 'https://lemmy.world/post/1',
  source: 'lemmy',
  author: { handle: '@alice.test', display_name: 'Alice' },
  content: 'post',
  content_type: 'short',
  media: [],
  embeds: [],
  likes_count: 0,
  shares_count: 0,
  replies_count: 0,
  created_at: '2026-11-20T12:00:00Z',
  group,
  my_vote: null,
};

const voteBodies = () => calls
  .filter(c => routeKey(c.url, c.init) === '/api/groups/votePOST')
  .map(c => JSON.parse(String(c.init!.body)).vote);
const upChip = () => container.querySelector('.vote-chip') as HTMLButtonElement;
const chipCount = () => upChip().querySelector('.action-count')!.textContent;

describe('PostCard group vote chip: failure reverts the optimistic mirror (jsdom)', () => {
  it('a failed vote reverts the chip, and the retry flips it again as a fresh up-vote', async () => {
    await mount(createElement(PostCard, { post: groupPost }));

    const gate1 = deferred();
    const gate2 = deferred();
    let call = 0;
    routes.set('/api/groups/votePOST', () => {
      call += 1;
      if (call === 1) return gate1.promise;
      return gate2.promise;
    });

    expect(chipCount()).toBe('0');

    // Click 1: optimistic +1 lands before the request settles.
    await click(upChip());
    expect(chipCount()).toBe('1');
    expect(voteBodies()).toEqual(['up']);

    // Confirmed failure: counts revert to server truth (no 👍 row stands) ...
    gate1.resolve({ status: 500, body: 'boom' });
    await flush();
    expect(chipCount()).toBe('0');
    expect(toasts).toEqual(['Interaction failed \u2014 the action was not saved']);

    // ... AND the optimistic vote mirror rebases from `post.my_vote` (null):
    // the retry is a fresh 'up' flip — a visible +1 while its request is in
    // flight. With a stale mirror the second click computes a decrement from
    // the flipped state instead: count stays 0, the chip reads dead.
    await click(upChip());
    expect(chipCount()).toBe('1');
    expect(voteBodies()).toEqual(['up', 'up']);

    // The retry confirms: display settles on server truth.
    gate2.resolve({ status: 200, body: { upvotes: 1, downvotes: 0, my_vote: 'up', ratio: null, federated: true } });
    await flush();
    expect(chipCount()).toBe('1');
    expect(toasts).toEqual(['Interaction failed \u2014 the action was not saved']);
  });
});

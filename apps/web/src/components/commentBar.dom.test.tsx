// @vitest-environment jsdom
import { describe, expect, it, beforeEach, afterEach } from 'vitest';
import { act, createElement } from 'react';
import type { ReactElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import type { CommentItem } from './PostCard';
import { PostCommentThread } from './PostCard';
import StoryViewer from './stories/StoryViewer';
import type { FeedPost, StoryGroup, StoryItem } from '../utils/api';

// jsdom DOM suite for the comment interaction bar (Phase B): real events,
// real api() URL/body construction, a stubbed fetch. Covers the post-thread
// surface and the StoryViewer surface: hydrated counts + depth classes,
// optimistic heart flip -> server rebase, double-click guard, failure
// rollback + toast, threaded reply `parent_reply_id`.

(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;

const HEART = '\u2764\uFE0F';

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

function setTextarea(el: HTMLTextAreaElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(window.HTMLTextAreaElement.prototype, 'value')!.set!;
  setter.call(el, value);
  el.dispatchEvent(new window.Event('input', { bubbles: true }));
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

function commentRow(id: string, parent_id: string | null = null, over: Partial<CommentItem> = {}): CommentItem {
  return {
    id,
    author_handle: '@bob.test',
    author_avatar: null,
    content: `comment ${id}`,
    created_at: '2026-11-20T12:00:00Z',
    parent_id,
    likes_count: 0,
    author_resolved: true,
    ...over,
  };
}

const feedPost: FeedPost = {
  id: 'at://did:plc:t/app.bsky.feed.post/3abc',
  source: 'bytescape',
  author: { handle: '@alice.test', display_name: 'Alice' },
  content: 'post',
  content_type: 'short',
  media: [],
  embeds: [],
  likes_count: 0,
  shares_count: 0,
  replies_count: 2,
  created_at: '2026-11-20T12:00:00Z',
};

const reactionPosts = () => calls.filter(c => routeKey(c.url, c.init) === '/api/feed/reactionPOST');
const commentPosts = () => calls.filter(c => routeKey(c.url, c.init) === '/api/feed/commentsPOST');

describe('comment interaction bar (jsdom)', () => {
  it('renders a bar on every comment row with hydrated counts and depth classes', async () => {
    routes.set('/api/feed/commentsGET', () => ({
      body: [
        commentRow('A', null, { reaction_counts: { [HEART]: 7 }, user_reaction: undefined }),
        commentRow('B', 'A'),
        commentRow('C', 'B'),
      ],
    }));
    await mount(createElement(PostCommentThread, { post: feedPost }));

    const rows = [...container.querySelectorAll('.comment-item')];
    expect(rows).toHaveLength(3);
    expect(rows.map(r => r.className)).toEqual([
      'comment-item comment-depth-0',
      'comment-item comment-depth-1',
      'comment-item comment-depth-2',
    ]);
    for (const row of rows) {
      expect(row.querySelector('.comment-actions')).not.toBeNull();
    }
    expect(container.innerHTML).not.toContain('comment-likes');
    // Hydrated server count (7), not the stale likes_count fallback (0).
    expect(rows[0].querySelector('.reaction-main .action-count')!.textContent).toBe('7');
    expect(rows[0].querySelector<HTMLButtonElement>('button[title="Like"]')).not.toBeNull();
  });

  it('flips the heart optimistically, debounces repeat clicks, then rebases from the server', async () => {
    routes.set('/api/feed/commentsGET', () => ({
      body: [commentRow('A', null, { reaction_counts: { [HEART]: 3 }, user_reaction: undefined, likes_count: 99 })],
    }));
    const gate = deferred();
    routes.set('/api/feed/reactionPOST', () => gate.promise);
    await mount(createElement(PostCommentThread, { post: feedPost }));

    const heart = container.querySelector('.comment-actions .reaction-main') as HTMLButtonElement;
    expect(heart.querySelector('.action-count')!.textContent).toBe('3');
    await click(heart);

    // Optimistic state while the POST is still pending.
    expect(heart.querySelector('.action-count')!.textContent).toBe('4');
    expect(heart.getAttribute('title')).toBe('Unlike');
    expect(heart.disabled).toBe(true);

    // Repeat click while in flight must not double-fire the POST.
    await click(container.querySelector('.comment-actions .reaction-main') as HTMLButtonElement);
    expect(reactionPosts()).toHaveLength(1);

    const post = reactionPosts()[0];
    expect(JSON.parse(String(post.init!.body))).toMatchObject({
      post_id: 'A',
      source: 'bytescape',
      reaction: HEART,
      seen_user_reaction: '',
    });

    gate.resolve({ status: 200, body: { reaction_counts: { [HEART]: 5 }, user_reaction: HEART } });
    await flush();
    const heartNow = container.querySelector('.comment-actions .reaction-main') as HTMLButtonElement;
    expect(heartNow.querySelector('.action-count')!.textContent).toBe('5');
    expect(heartNow.getAttribute('title')).toBe('Unlike');
    expect(toasts).toEqual([]);
  });

  it('rolls back the optimistic flip and toasts the failure literal when the server rejects', async () => {
    routes.set('/api/feed/commentsGET', () => ({
      body: [commentRow('A', null, { reaction_counts: { [HEART]: 3 }, user_reaction: undefined })],
    }));
    const gate = deferred();
    routes.set('/api/feed/reactionPOST', () => gate.promise);
    await mount(createElement(PostCommentThread, { post: feedPost }));

    const heart = container.querySelector('.comment-actions .reaction-main') as HTMLButtonElement;
    await click(heart);
    expect(heart.querySelector('.action-count')!.textContent).toBe('4');

    gate.resolve({ status: 500, body: 'boom' });
    await flush();

    const heartNow = container.querySelector('.comment-actions .reaction-main') as HTMLButtonElement;
    expect(heartNow.querySelector('.action-count')!.textContent).toBe('3');
    expect(heartNow.getAttribute('title')).toBe('Like');
    expect(heartNow.disabled).toBe(false);
    expect(toasts).toEqual(['Interaction failed \u2014 the action was not saved']);
  });

  it('sends the reply with parent_reply_id and trimmed content', async () => {
    routes.set('/api/feed/commentsGET', () => ({
      body: [commentRow('A'), commentRow('B', 'A')],
    }));
    routes.set('/api/feed/commentsPOST', () => ({ status: 200, body: { ok: true, uri: 'x' } }));
    await mount(createElement(PostCommentThread, { post: feedPost }));

    const replyButtons = [...container.querySelectorAll<HTMLButtonElement>('button[title="Reply to this comment"]')];
    expect(replyButtons).toHaveLength(2);
    await click(replyButtons[1]);

    const textarea = container.querySelector('.comment-composer textarea') as HTMLTextAreaElement;
    expect(textarea.value.trim()).toBe('@bob.test');
    await act(async () => {
      setTextarea(textarea, '  hello  ');
      await tick();
    });

    const send = container.querySelector('.comment-composer button') as HTMLButtonElement;
    expect(send.disabled).toBe(false);
    await click(send);

    const posts = commentPosts();
    expect(posts).toHaveLength(1);
    expect(JSON.parse(String(posts[0].init!.body))).toEqual({
      post_id: feedPost.id,
      source: 'bytescape',
      content: 'hello',
      parent_reply_id: 'B',
    });
  });

  it('renders comment rows with the bar on the story viewer surface', async () => {
    routes.set('/api/stories/seenPOST', () => ({ status: 200, body: { ok: true } }));
    routes.set('/api/feed/commentsGET', () => ({
      body: [{
        id: 'SC1',
        author_handle: '@carol.test',
        author_avatar: null,
        content: 'nice story',
        created_at: '2026-11-20T12:00:00Z',
        parent_id: null,
        likes_count: 4,
      }],
    }));
    const item: StoryItem = {
      kind: 'story',
      uri: 'story://1',
      author_did: 'did:plc:x',
      created_at: '2026-11-20T12:00:00Z',
      expires_at: null,
      active_from: null,
      pinned: false,
      text: 'Story caption',
      media: null,
      music_url: null,
      is_live: false,
      style: null,
      can_react: true,
      can_reply: true,
      like_count: 0,
      repost_count: 0,
      reply_count: 0,
    };
    const group: StoryGroup = {
      author: { did: 'did:plc:x', handle: 'story.test', display_name: 'S', avatar: null },
      seen: false,
      items: [item],
    };
    await mount(createElement(StoryViewer, { groups: [group], startGroup: 0, onClose: () => {} }));

    await click(container.querySelector('button[title="Comments"]') as HTMLButtonElement);

    const rows = [...container.querySelectorAll('.story-comments-list .comment-item')] as HTMLElement[];
    expect(rows).toHaveLength(1);
    expect(rows[0].classList.contains('comment-depth-0')).toBe(true);
    const bar = rows[0].querySelector('.comment-actions');
    expect(bar).not.toBeNull();
    const heart = bar!.querySelector('.reaction-main') as HTMLButtonElement;
    expect(heart.getAttribute('title')).toBe('Like');
    // StoryComment has no reaction_counts — falls back to likes_count (4).
    expect(heart.querySelector('.action-count')!.textContent).toBe('4');
    expect(container.innerHTML).not.toContain('comment-likes');
  });
});
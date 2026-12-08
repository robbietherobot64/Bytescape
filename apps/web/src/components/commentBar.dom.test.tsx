// @vitest-environment jsdom
import { describe, expect, it, beforeEach, afterEach, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import { act, createElement } from 'react';
import type { ReactElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import type { CommentItem } from './PostCard';
import PostCard, { CommentReactionBar, PostCommentThread } from './PostCard';
import StoryViewer from './stories/StoryViewer';
import type { FeedPost, GroupRef, StoryGroup, StoryItem } from '../utils/api';
import { pollLiveCountsOnce } from '../utils/useLiveCounts';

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

// One explicit poll, flushed in act: the poll callback lands outside any
// user event, so its setState must be flushed inside act or the DOM is stale
// (and React warns "update not wrapped in act") at the next assertion.
async function pollNow() {
  await act(async () => { await pollLiveCountsOnce(); await tick(); await tick(); });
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

  it('applies the click instantly, coalesces repeat clicks in flight, then rebases from the server', async () => {
    routes.set('/api/feed/commentsGET', () => ({
      body: [commentRow('A', null, { reaction_counts: { [HEART]: 3 }, user_reaction: undefined, likes_count: 99 })],
    }));
    const gate = deferred();
    let call = 0;
    routes.set('/api/feed/reactionPOST', () => {
      call += 1;
      if (call === 1) return gate.promise;
      return { status: 200, body: { reaction_counts: { [HEART]: 3 }, user_reaction: null } };
    });
    await mount(createElement(PostCommentThread, { post: feedPost }));

    const heart = container.querySelector('.comment-actions .reaction-main') as HTMLButtonElement;
    expect(heart.querySelector('.action-count')!.textContent).toBe('3');
    await click(heart);

    // Optimistic state while the POST is still pending — no disabled gate:
    // the click registers a visible change the moment it lands.
    expect(heart.querySelector('.action-count')!.textContent).toBe('4');
    expect(heart.getAttribute('title')).toBe('Unlike');
    expect(heart.disabled).toBe(false);

    // Repeat click while in flight registers visibly (toggle back to 3) but
    // must not double-fire the POST: the intent queues behind the
    // in-flight request instead of being swallowed.
    await click(container.querySelector('.comment-actions .reaction-main') as HTMLButtonElement);
    expect(heart.querySelector('.action-count')!.textContent).toBe('3');
    expect(reactionPosts()).toHaveLength(1);

    const post = reactionPosts()[0];
    expect(JSON.parse(String(post.init!.body))).toMatchObject({
      post_id: 'A',
      source: 'bytescape',
      reaction: HEART,
      seen_user_reaction: '',
    });

    // First request lands; the queued intent drains its own request with
    // the fresh server echo as `seen`, and the settled display equals server truth.
    gate.resolve({ status: 200, body: { reaction_counts: { [HEART]: 5 }, user_reaction: HEART } });
    await flush();
    expect(reactionPosts()).toHaveLength(2);
    expect(JSON.parse(String(reactionPosts()[1].init!.body))).toMatchObject({
      post_id: 'A',
      reaction: HEART,
      seen_user_reaction: HEART,
    });
    const heartNow = container.querySelector('.comment-actions .reaction-main') as HTMLButtonElement;
    expect(heartNow.querySelector('.action-count')!.textContent).toBe('3');
    expect(heartNow.getAttribute('title')).toBe('Like');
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

  it('two rapid heart clicks send two coherent toggles and settle on server truth', async () => {
    routes.set('/api/feed/commentsGET', () => ({
      body: [commentRow('A', null, { reaction_counts: { [HEART]: 3 }, user_reaction: undefined })],
    }));
    let call = 0;
    routes.set('/api/feed/reactionPOST', () => {
      call += 1;
      // Click 1 likes (3 → 4), click 2 unlikes back to the standing count.
      if (call === 1) return { status: 200, body: { reaction_counts: { [HEART]: 4 }, user_reaction: HEART } };
      return { status: 200, body: { reaction_counts: { [HEART]: 3 }, user_reaction: null } };
    });
    await mount(createElement(PostCommentThread, { post: feedPost }));

    const heart = container.querySelector('.comment-actions .reaction-main') as HTMLButtonElement;
    expect(heart.querySelector('.action-count')!.textContent).toBe('3');
    await click(heart);
    // Each click registers a visible change — never swallowed.
    expect(heart.querySelector('.action-count')!.textContent).toBe('4');
    await click(container.querySelector('.comment-actions .reaction-main') as HTMLButtonElement);
    expect(heart.querySelector('.action-count')!.textContent).toBe('3');
    await flush();

    // Exactly two requests, FIFO; the second runs against the confirmed
    // truth of the first (seen = HEART, not a stale '').
    const posts = reactionPosts();
    expect(posts).toHaveLength(2);
    expect(JSON.parse(String(posts[0].init!.body))).toMatchObject({
      post_id: 'A',
      reaction: HEART,
      seen_user_reaction: '',
    });
    expect(JSON.parse(String(posts[1].init!.body))).toMatchObject({
      post_id: 'A',
      reaction: HEART,
      seen_user_reaction: HEART,
    });
    // Settled display equals server truth — no count corruption.
    const heartNow = container.querySelector('.comment-actions .reaction-main') as HTMLButtonElement;
    expect(heartNow.querySelector('.action-count')!.textContent).toBe('3');
    expect(heartNow.getAttribute('title')).toBe('Like');
    expect(toasts).toEqual([]);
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

// Round-16 (owner 2026-11-24): comment 👍/👎 votes are one state machine —
// the chip row rebases on LIVE counts (not the load-time prop), the server's
// `my_vote` echo drives the next toggle ('up' → single 'clear', never an
// up/down detour), and down/clear are symmetric with up/clear.
describe('CommentReactionBar vote branch (round-16)', () => {
  const group: GroupRef = {
    actor_id: 'https://lemmy.world/c/tech',
    name: 'tech',
    instance: 'lemmy.world',
    kind: 'group',
    nsfw: false,
  };
  const groupComment = (over: Partial<CommentItem> = {}): CommentItem =>
    commentRow('https://lemmy.world/comment/1', null, over);

  const votePosts = () => calls.filter(c => routeKey(c.url, c.init) === '/api/groups/votePOST');
  const voteBodies = () => votePosts().map(c => JSON.parse(String(c.init!.body)).vote);
  const reactionPosts = () => calls.filter(c => routeKey(c.url, c.init) === '/api/feed/reactionPOST');

  // Sequence of server vote echoes, one per POST /api/groups/vote.
  function stubVotes(resps: Array<{ upvotes: number; downvotes: number; my_vote: string | null }>) {
    let i = 0;
    routes.set('/api/groups/votePOST', () => {
      const r = resps[Math.min(i, resps.length - 1)];
      i += 1;
      return { body: { ...r, ratio: null, federated: true } };
    });
  }

  // jsdom's selector engine can't match astral-plane characters in attribute
  // selectors (`[title="👍"]` never matches), so emoji titles are found by
  // comparing getAttribute('title') instead of building a selector.
  const btnWithTitle = (title: string) =>
    [...container.querySelectorAll('button')].find(
      b => b.getAttribute('title') === title,
    );
  const chip = (title: string) => btnWithTitle(`${title} reactions`)!;
  const popoverBtn = (emoji: string) => btnWithTitle(emoji) as HTMLButtonElement;

  async function openPicker() {
    await click(container.querySelector('button[title="Add reaction"]') as HTMLButtonElement);
  }
  const heartCount = () =>
    container.querySelector('.reaction-main .action-count')!.textContent;
  const chipCount = (title: string) =>
    chip(title).querySelector('.action-count')!.textContent;
  const hasChip = (title: string) => btnWithTitle(`${title} reactions`) !== undefined;

  async function mountBar(over: Partial<CommentItem> = {}) {
    await mount(
      createElement(CommentReactionBar, {
        comment: groupComment(over),
        source: 'lemmy',
        group,
        onReply: () => {},
      }),
    );
  }

  it('W1: a heart applied this session survives voting (live counts base)', async () => {
    await mountBar({ reaction_counts: { '👍': 1 }, my_vote: null });
    routes.set('/api/feed/reactionPOST', () => ({
      body: { reaction_counts: { '❤️': 7, '👍': 1 }, user_reaction: '❤️' },
    }));
    stubVotes([{ upvotes: 2, downvotes: 0, my_vote: 'up' }]);
    // Heart applies an emoji reaction — only live counts state sees the echo.
    await click(container.querySelector('.reaction-main') as HTMLButtonElement);
    expect(heartCount()).toBe('7');
    await openPicker();
    await click(popoverBtn('👍'));
    // Server rebases 👍 onto the LIVE row: ❤️ 7 kept (stale prop base would
    // have dropped it to 0), 👍 2 from the echo. Votes never move the heart
    // (owner rule 1: heart = explicit picks only).
    expect(heartCount()).toBe('7');
    expect(chipCount('👍')).toBe('2');
    expect(voteBodies()).toEqual(['up']); // first click is a fresh 'up'
  });

  it('vote: the chip flip lands instantly, then reverts with a toast when the server rejects', async () => {
    await mountBar({ reaction_counts: { '👍': 1 }, my_vote: null });
    const gate = deferred();
    let call = 0;
    routes.set('/api/groups/votePOST', () => {
      call += 1;
      if (call === 1) return gate.promise;
      return { status: 200, body: { upvotes: 0, downvotes: 0, my_vote: null, ratio: null, federated: true } };
    });

    // Click is never gated: the 👍 chip and count move the moment it lands,
    // while the POST is still pending.
    await openPicker();
    await click(popoverBtn('👍'));
    expect(chipCount('👍')).toBe('2');
    expect(voteBodies()).toEqual(['up']);

    // Confirmed failure reverts the optimistic state and surfaces it.
    gate.resolve({ status: 500, body: 'boom' });
    await flush();
    expect(chipCount('👍')).toBe('1');
    expect(toasts).toEqual(['Interaction failed \u2014 the action was not saved']);
  });

  it('W2: like then unlike is exactly two calls — up, then a single clear', async () => {
    await mountBar({ reaction_counts: { '❤️': 3 }, my_vote: null });
    stubVotes([
      { upvotes: 1, downvotes: 0, my_vote: 'up' },
      { upvotes: 0, downvotes: 0, my_vote: null },
    ]);
    await openPicker();
    await click(popoverBtn('👍'));
    expect(voteBodies()).toEqual(['up']);
    expect(chipCount('👍')).toBe('1');
    expect(heartCount()).toBe('3'); // heart untouched by vote switches
    // Re-click the standing vote → server echo stamps my_vote='up'.
    await openPicker();
    await click(popoverBtn('👍'));
    expect(voteBodies()).toEqual(['up', 'clear']);
    expect(hasChip('👍')).toBe(false);
    expect(heartCount()).toBe('3'); // heart never moved either way
    // The emoji-heart path never fired: 👍/👎 chips are votes, not reactions.
    expect(reactionPosts()).toHaveLength(0);
  });

  it('W3: dislike is symmetric — down, clear, down again', async () => {
    await mountBar({ reaction_counts: { '❤️': 3 }, my_vote: null });
    stubVotes([
      { upvotes: 0, downvotes: 1, my_vote: 'down' },
      { upvotes: 0, downvotes: 0, my_vote: null },
      { upvotes: 0, downvotes: 1, my_vote: 'down' },
    ]);
    await openPicker();
    await click(popoverBtn('👎'));
    expect(voteBodies()).toEqual(['down']);
    expect(chipCount('👎')).toBe('1');
    await openPicker();
    await click(popoverBtn('👎')); // my_vote='down' echo → clear
    expect(voteBodies()).toEqual(['down', 'clear']);
    expect(hasChip('👎')).toBe(false);
    await openPicker();
    await click(popoverBtn('👎')); // cleared → fresh down again
    expect(voteBodies()).toEqual(['down', 'clear', 'down']);
    expect(chipCount('👎')).toBe('1');
    expect(heartCount()).toBe('3'); // heart untouched by down/clear
  });

  it('W4: switching like → dislike replaces the standing vote in one call', async () => {
    await mountBar({ reaction_counts: { '❤️': 3 }, my_vote: null });
    stubVotes([
      { upvotes: 1, downvotes: 0, my_vote: 'up' },
      { upvotes: 0, downvotes: 1, my_vote: 'down' },
    ]);
    await openPicker();
    await click(popoverBtn('👍'));
    expect(voteBodies()).toEqual(['up']);
    expect(heartCount()).toBe('3'); // heart untouched by vote switches
    await openPicker();
    await click(popoverBtn('👎')); // my_vote='up' ≠ 'down' → 'down', not clear+down
    expect(voteBodies()).toEqual(['up', 'down']);
    expect(hasChip('👍')).toBe(false);
    expect(chipCount('👎')).toBe('1');
    expect(heartCount()).toBe('3'); // heart never moved by either vote
  });
});

// Round-17 (owner 2026-11-24): group-post reaction semantics — the heart
// element is GONE from the group card's interaction row (hearts live only
// in the emoji picker), the upvote count always shows (even 0) while a 0
// downvote hides, a 👍/👎 vote moves the chips but never touches hearts,
// a picker heart pick writes an upvote FIRST (vote → reaction ordering)
// with un-heart sending a single 'clear' (no downvote detour), the
// retraction window is respected (no redundant repeat 'up'), non-vote
// emojis render alongside the 👍/👎 ratio (the raw echo must never wipe
// the vote chips), and the header carries exactly one follow button on
// the username line and one on the community line.
describe('PostCard group reaction semantics (round-17)', () => {
  const group: GroupRef = {
    actor_id: 'https://lemmy.world/c/tech',
    name: 'tech',
    instance: 'lemmy.world',
    kind: 'group',
    nsfw: false,
  };
  const groupPost: FeedPost = {
    ...feedPost,
    source: 'lemmy',
    group,
    likes_count: 9, // vote-inflated — must never surface anywhere on the card
    reaction_counts: { '👍': 5, '👎': 2, '🔥': 2, '[HOT]': 3 },
    my_vote: null,
  };

  const votePosts = () => calls.filter(c => routeKey(c.url, c.init) === '/api/groups/votePOST');
  const voteBodies = () => votePosts().map(c => JSON.parse(String(c.init!.body)).vote);
  function stubVotes(resps: Array<{ upvotes: number; downvotes: number; my_vote: string | null }>) {
    let i = 0;
    routes.set('/api/groups/votePOST', () => {
      const r = resps[Math.min(i, resps.length - 1)];
      i += 1;
      return { body: { ...r, ratio: null, federated: true } };
    });
  }

  // jsdom's selector engine can't match astral-plane characters in attribute
  // selectors, so emoji titles are compared via getAttribute instead.
  const btnWithTitle = (title: string) =>
    [...container.querySelectorAll('button')].find(b => b.getAttribute('title') === title);
  const chip = (title: string) => btnWithTitle(`${title} reactions`)!;
  const popoverBtn = (emoji: string) => btnWithTitle(emoji) as HTMLButtonElement;
  const heartBtn = () => container.querySelector('.reaction-main') as HTMLButtonElement;
  const heartCount = () =>
    container.querySelector('.reaction-main .action-count')!.textContent;
  const chipCount = (title: string) =>
    chip(title).querySelector('.action-count')!.textContent;
  const hasChip = (title: string) => btnWithTitle(`${title} reactions`) !== undefined;
  const openPicker = () =>
    click(container.querySelector('button[title="Add reaction"]') as HTMLButtonElement);

  async function mountCard(over: Partial<FeedPost> = {}) {
    await mount(createElement(PostCard, { post: { ...groupPost, ...over }, group }));
  }

  it('R1: group card drops the heart from the row — hearts live only in the picker', async () => {
    await mountCard();
    expect(container.querySelector('.post-actions .reaction-main')).toBeNull();
    // Row order: vote chips lead, then the picker trigger, then generic chips.
    const rowBtns = [...container.querySelectorAll('.post-actions .reaction-picker button')];
    expect(rowBtns.map(b => b.getAttribute('title'))).toEqual([
      '👍 reactions', '👎 reactions', 'Add reaction', '[HOT] reactions', '🔥 reactions',
    ]);
    // Heart reachable ONLY via the picker popover (explicit picks: 0 → no count).
    await openPicker();
    expect(popoverBtn(HEART)).toBeTruthy();
    expect(popoverBtn(HEART).querySelector('.popover-count')).toBeNull();
  });

  it('R1b: control — a regular (non-group) card keeps the row heart unchanged', async () => {
    await mount(createElement(PostCard, { post: feedPost }));
    expect(heartBtn()).toBeTruthy();
    expect(heartBtn().getAttribute('title')).toBe('Like');
    expect(heartCount()).toBe('0');
  });

  it('R2a: upvote count always visible (even 0) while a 0 downvote hides', async () => {
    await mountCard({ reaction_counts: { '👍': 0, '👎': 0, '🔥': 3 } });
    expect(hasChip('👍')).toBe(true);
    expect(chipCount('👍')).toBe('0');
    expect(hasChip('👎')).toBe(false);
    expect(container.querySelector('.post-actions .reaction-main')).toBeNull();
  });

  it('R2b: reaction_counts undefined still renders the upvote count as 0', async () => {
    await mountCard({ reaction_counts: undefined });
    expect(chipCount('👍')).toBe('0');
    expect(hasChip('👎')).toBe(false);
    expect(container.querySelector('.post-actions .reaction-main')).toBeNull();
  });

  it('R2c: a 👍 vote moves the chips and never a heart — no reaction POST', async () => {
    await mountCard();
    stubVotes([{ upvotes: 6, downvotes: 0, my_vote: 'up' }]);
    await click(chip('👍') as HTMLButtonElement);
    expect(voteBodies()).toEqual(['up']);
    expect(chipCount('👍')).toBe('6');
    expect(container.querySelector('.post-actions .reaction-main')).toBeNull();
    expect(reactionPosts()).toHaveLength(0);
  });

  it('R3: a picker heart votes FIRST, then reactions — upvote lands the chips live', async () => {
    await mountCard({ user_reaction: '' });
    stubVotes([{ upvotes: 6, downvotes: 0, my_vote: 'up' }]);
    routes.set('/api/feed/reactionPOST', () => ({
      body: { reaction_counts: { '❤️': 1, '🔥': 3 }, user_reaction: '❤️' },
    }));
    await openPicker();
    await click(popoverBtn(HEART));
    // Ordering: the vote POST must precede the reaction POST.
    const vIdx = calls.findIndex(c => routeKey(c.url, c.init) === '/api/groups/votePOST');
    const rIdx = calls.findIndex(c => routeKey(c.url, c.init) === '/api/feed/reactionPOST');
    expect(vIdx).toBeGreaterThanOrEqual(0);
    expect(rIdx).toBeGreaterThan(vIdx);
    expect(voteBodies()).toEqual(['up']);
    expect(reactionPosts()).toHaveLength(1);
    expect(JSON.parse(String(reactionPosts()[0].init!.body))).toMatchObject({
      post_id: groupPost.id,
      reaction: HEART,
      seen_user_reaction: '',
    });
    // Echo merge carried the live 👍 chip across the raw map: 👍 6; no row heart.
    expect(chipCount('👍')).toBe('6');
    expect(container.querySelector('.post-actions .reaction-main')).toBeNull();
    await openPicker(); // the popover click closed the picker
    expect(popoverBtn(HEART).querySelector('.popover-count')!.textContent).toBe('1');
  });

  it('R4: un-heart via the picker sends a single clear (never a downvote) and toasts nothing', async () => {
    await mountCard({
      my_vote: 'up',
      user_reaction: '❤️',
      reaction_counts: { '❤️': 1, '👍': 6, '[HOT]': 3 },
    });
    stubVotes([{ upvotes: 5, downvotes: 0, my_vote: null }]);
    routes.set('/api/feed/reactionPOST', () => ({
      body: { reaction_counts: { '[HOT]': 3 }, user_reaction: null, undo_queued: false },
    }));
    await openPicker();
    await click(popoverBtn(HEART));
    expect(voteBodies()).toEqual(['clear']); // proper clear end-to-end, no 'down'
    expect(reactionPosts()).toHaveLength(1);
    expect(JSON.parse(String(reactionPosts()[0].init!.body))).toMatchObject({
      reaction: HEART,
      seen_user_reaction: HEART,
    });
    expect(chipCount('👍')).toBe('5'); // live vote chip carried across the echo
    expect(container.querySelector('.post-actions .reaction-main')).toBeNull();
    expect(toasts).toEqual([]); // group toast gate: undo_queued:false suppressed
    expect(document.body.querySelector('[style*="z-index:9999"]')).toBeNull();
    await openPicker();
    expect(popoverBtn(HEART).querySelector('.popover-count')).toBeNull(); // un-heart → 0
  });

  it('R5: heart-ON with a standing upvote skips the redundant vote (retraction window)', async () => {
    await mountCard({
      my_vote: 'up',
      user_reaction: '',
      reaction_counts: { '❤️': 1, '👍': 6, '[HOT]': 3 },
    });
    routes.set('/api/feed/reactionPOST', () => ({
      body: { reaction_counts: { '❤️': 1, '👍': 6, '[HOT]': 3 }, user_reaction: '❤️' },
    }));
    await openPicker();
    await click(popoverBtn(HEART));
    expect(votePosts()).toHaveLength(0); // a repeat 'up' would clear the vote
    expect(reactionPosts()).toHaveLength(1);
    expect(chipCount('👍')).toBe('6');
    expect(container.querySelector('.post-actions .reaction-main')).toBeNull();
    await openPicker();
    expect(popoverBtn(HEART).querySelector('.popover-count')!.textContent).toBe('1');
  });

  it('R6: a non-vote emoji keeps the 👍/👎 ratio — chips render alongside it', async () => {
    await mountCard();
    routes.set('/api/feed/reactionPOST', () => ({
      body: { reaction_counts: { '🔥': 3, '[HOT]': 4 }, user_reaction: '🔥' },
    }));
    await openPicker();
    await click(popoverBtn('🔥'));
    expect(reactionPosts()).toHaveLength(1);
    expect(votePosts()).toHaveLength(0); // non-vote emojis never vote
    // Raw echo merged over the LIVE vote chips: ratio survives; no heart ever renders.
    expect(chipCount('🔥')).toBe('3');
    expect(chipCount('[HOT]')).toBe('4');
    expect(chipCount('👍')).toBe('5');
    expect(chipCount('👎')).toBe('2');
    expect(container.querySelector('.post-actions .reaction-main')).toBeNull();
  });

  it('R11: a /api/counts poll rebases group vote chips without clobbering live emoji picks', async () => {
    await mountCard();
    await flush(); // mount's immediate poll 404s (no route yet) — swallowed
    // Explicit heart pick via the picker: votes first, then the reaction.
    stubVotes([{ upvotes: 6, downvotes: 0, my_vote: 'up' }]);
    routes.set('/api/feed/reactionPOST', () => ({
      body: { reaction_counts: { [HEART]: 1 }, user_reaction: HEART },
    }));
    await openPicker();
    await click(popoverBtn(HEART));
    expect(chipCount('👍')).toBe('6');
    expect(chipCount('🔥')).toBe('2');
    // Poll: vote fold lands through upvotes/downvotes, the reaction map
    // replaces wholesale (🔥 moves 2→5, the picked ❤️ survives 1).
    routes.set('/api/countsPOST', () => ({
      body: {
        counts: {
          [groupPost.id]: { upvotes: 7, downvotes: 0, reaction_counts: { '🔥': 5, [HEART]: 1 } },
        },
      },
    }));
    await pollNow();
    expect(chipCount('👍')).toBe('7');
    expect(hasChip('👎')).toBe(false);
    expect(chipCount('🔥')).toBe('5');
    // Owner rule 1: the picker heart counts explicit picks only.
    await openPicker();
    expect(popoverBtn(HEART).querySelector('.popover-count')!.textContent).toBe('1');
  });

  it('R12: non-group heart converges on the polled likes_count; in-session toggles never double-count', async () => {
    await mount(createElement(PostCard, { post: feedPost }));
    await flush(); // pre-poll fallback = load snapshot (0)
    expect(heartCount()).toBe('0');

    let serverLikes = 4;
    const gate = deferred();
    routes.set('/api/feed/reactionPOST', () => gate.promise);
    routes.set('/api/countsPOST', init => {
      const { uris } = JSON.parse(String(init!.body)) as { uris: string[] };
      return { body: { counts: { [uris[0]]: { likes_count: serverLikes } } } };
    });

    await pollNow();
    expect(heartCount()).toBe('4');

    // Heart ON with the request gated: optimistic +1 on top of the poll base.
    await click(heartBtn());
    expect(heartCount()).toBe('5');
    expect(heartBtn().getAttribute('title')).toBe('Unlike');

    // A poll landing mid-request rebases to source truth (not yet liked → 4).
    await pollNow();
    expect(heartCount()).toBe('4');

    // The confirm applies only the remaining delta — never a second full flip.
    gate.resolve({ body: { reaction_counts: { [HEART]: 1 }, user_reaction: HEART } });
    await flush();
    expect(heartCount()).toBe('4');
    expect(heartBtn().getAttribute('title')).toBe('Unlike');

    // Next poll carries the confirmed like: 4 → 5, no double count (a
    // double-count bug would land on 6).
    serverLikes = 5;
    await pollNow();
    expect(heartCount()).toBe('5');
    expect(heartBtn().getAttribute('title')).toBe('Unlike');
  });

  it('R7: exactly one follow button on the username line and one on the community line', async () => {
    await mountCard();
    const postBtns = [...container.querySelectorAll('.post-follow-btn')];
    const groupBtns = [...container.querySelectorAll('.group-follow-btn')];
    expect(postBtns).toHaveLength(1);
    expect(groupBtns).toHaveLength(1);
    expect(container.querySelectorAll('.post-follow-btn, .group-follow-btn')).toHaveLength(2);
    // One per line, both inside the header: the user follow sits in the
    // right-side cluster (outside the community row), the community follow
    // sits inside .group-post-community-row.
    expect(postBtns[0].closest('.group-post-community-row')).toBeNull();
    expect(postBtns[0].closest('.post-header')).toBeTruthy();
    expect(groupBtns[0].closest('.group-post-community-row')).toBeTruthy();
    expect(groupBtns[0].closest('.post-header')).toBeTruthy();
  });

  it('R10: control — a regular card has no community line and keeps its heart', async () => {
    await mount(createElement(PostCard, { post: feedPost }));
    expect(container.querySelector('.group-post-community-row')).toBeNull();
    expect(container.querySelectorAll('.post-follow-btn')).toHaveLength(1);
    expect(container.querySelectorAll('.group-follow-btn')).toHaveLength(0);
    expect(container.querySelector('.post-actions .reaction-main')).toBeTruthy();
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

describe('story source-view exit (gh-23 round 2)', () => {
  routes.set('/api/stories/seenPOST', () => ({ status: 200, body: { ok: true } }));

  const storyAuthor = { did: 'did:plc:x', handle: 'story.test', display_name: 'S', avatar: null };
  const baseStoryItem: StoryItem = {
    kind: 'story',
    uri: 'story://1',
    author_did: 'did:plc:x',
    created_at: '2026-11-20T12:00:00Z',
    expires_at: null,
    active_from: null,
    pinned: false,
    text: '',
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

  it('caption hashtag click exits the story and dispatches the hashtag feed request', async () => {
    const item: StoryItem = { ...baseStoryItem, text: 'check #travel now' };
    const group: StoryGroup = { author: storyAuthor, seen: false, items: [item] };
    let closed = 0;
    const details: unknown[] = [];
    const capture = (e: Event) => details.push((e as CustomEvent).detail);
    window.addEventListener('bytescape:openSourceView', capture);
    try {
      await mount(createElement(StoryViewer, {
        groups: [group],
        startGroup: 0,
        onClose: () => { closed += 1; },
      }));

      const anchor = container.querySelector('.story-caption a[href="#"]');
      expect(anchor).not.toBeNull();

      await click(anchor!);
    } finally {
      window.removeEventListener('bytescape:openSourceView', capture);
    }
    // FeedLayout's window listener receives the same dispatch and opens the
    // ephemeral hashtag feed; the story must close so that feed is visible.
    expect(details).toHaveLength(1);
    expect(details[0]).toMatchObject({ kind: 'hashtag', label: 'travel' });
    expect(closed).toBe(1);
  });

  it('provenance chip click exits the story and dispatches the chip target request', async () => {
    const item: StoryItem = {
      ...baseStoryItem,
      text: 'chip story',
      post: { ...feedPost, matched_sources: [{ kind: 'hashtag', label: 'travel', rank: 0 }] },
    };
    const group: StoryGroup = { author: storyAuthor, seen: false, items: [item] };
    let closed = 0;
    const details: unknown[] = [];
    const capture = (e: Event) => details.push((e as CustomEvent).detail);
    window.addEventListener('bytescape:openSourceView', capture);
    try {
      await mount(createElement(StoryViewer, {
        groups: [group],
        startGroup: 0,
        onClose: () => { closed += 1; },
      }));

      const chip = container.querySelector('.post-chip');
      expect(chip).not.toBeNull();

      await click(chip!);
    } finally {
      window.removeEventListener('bytescape:openSourceView', capture);
    }
    expect(details).toHaveLength(1);
    expect(details[0]).toMatchObject({ kind: 'hashtag', label: 'travel' });
    expect(closed).toBe(1);
  });
});

describe('story caption tap backstop (owner issue #23, round 3)', () => {
  routes.set('/api/stories/seenPOST', () => ({ status: 200, body: { ok: true } }));

  const storyAuthor = { did: 'did:plc:x', handle: 'story.test', display_name: 'S', avatar: null };
  const baseStoryItem: StoryItem = {
    kind: 'story',
    uri: 'story://23',
    author_did: 'did:plc:x',
    created_at: '2026-12-04T09:00:00Z',
    expires_at: null,
    active_from: null,
    pinned: false,
    text: 'check #travel now',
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

  let styleEl: HTMLStyleElement | null = null;
  afterEach(() => {
    styleEl?.remove();
    styleEl = null;
    vi.restoreAllMocks();
  });

  it('caption anchors are tap-reachable under the real stylesheet (pointer-events: auto)', async () => {
    // Real stylesheet under test: jsdom computes from <style> content, so the
    // pointer-events rule that makes caption anchors tappable is exercised.
    const css = readFileSync('src/styles.css', 'utf8');
    styleEl = document.createElement('style');
    styleEl.textContent = css;
    document.head.appendChild(styleEl);

    const group: StoryGroup = { author: storyAuthor, seen: false, items: [baseStoryItem] };
    await mount(createElement(StoryViewer, { groups: [group], startGroup: 0, onClose: () => {} }));

    const anchor = container.querySelector('.story-caption a[href="#"]') as HTMLAnchorElement | null;
    expect(anchor).not.toBeNull();
    // RED today: `.story-caption` sets pointer-events: none and no anchor rule
    // re-enables it, so in a real browser the tap sails past the hashtag
    // handler onto the story body's tap-to-pause zone (owner: "tapping pauses
    // video").
    expect(getComputedStyle(anchor!).pointerEvents).toBe('auto');
  });

  // Mounts a story with video media and stubs the body's rect so the
  // click-zone math (left/middle/right thirds) is exercisable in jsdom
  // (real rects are all zeros there, making the middle zone unreachable).
  async function mountVideoStory(): Promise<HTMLElement> {
    const videoItem: StoryItem = {
      ...baseStoryItem,
      media: [{ type: 'video', cid: 'bafyvid', mime_type: 'video/mp4', alt: '', duration: 12, url: 'https://cdn.test/v.mp4' }],
    };
    const group: StoryGroup = { author: storyAuthor, seen: false, items: [videoItem] };
    await mount(createElement(StoryViewer, { groups: [group], startGroup: 0, onClose: () => {} }));

    const video = container.querySelector('video') as HTMLVideoElement;
    expect(video).not.toBeNull();
    // jsdom never loads media, so force the "playing" state that makes the
    // body handler take the pause branch deterministically.
    Object.defineProperty(video, 'paused', { value: false, configurable: true });

    const body = container.querySelector('.story-viewer-body') as HTMLElement;
    vi.spyOn(body, 'getBoundingClientRect').mockReturnValue({
      left: 0, top: 0, width: 300, height: 600, right: 300, bottom: 600, x: 0, y: 0,
      toJSON: () => ({}),
    } as DOMRect);
    return body;
  }

  // Tap at clientX 150 = the middle third of the stubbed 300px body →
  // togglePlayPause() in the zone handler.
  async function tapMiddle(el: Element) {
    await act(async () => {
      el.dispatchEvent(new window.MouseEvent('click', { bubbles: true, cancelable: true, clientX: 150, clientY: 300 }));
      await tick();
      await tick();
    });
  }

  it('hashtag tap navigates without invoking tap-to-pause; body tap still pauses', async () => {
    vi.spyOn(HTMLMediaElement.prototype, 'play').mockImplementation(() => Promise.resolve());
    const pauseSpy = vi.spyOn(HTMLMediaElement.prototype, 'pause').mockImplementation(() => {});

    const body = await mountVideoStory();
    const details: unknown[] = [];
    const capture = (e: Event) => details.push((e as CustomEvent).detail);
    window.addEventListener('bytescape:openSourceView', capture);
    try {
      const anchor = container.querySelector('.story-caption a[href="#"]') as HTMLAnchorElement;
      expect(anchor).not.toBeNull();

      await click(anchor);
      // The hashtag handler owns the tap: feed request dispatched, never pause.
      expect(details).toHaveLength(1);
      expect(details[0]).toMatchObject({ kind: 'hashtag', label: 'travel' });
      expect(pauseSpy).not.toHaveBeenCalled();

      // Control: a plain middle tap on the body still toggles pause.
      await tapMiddle(body);
      expect(pauseSpy).toHaveBeenCalledTimes(1);
    } finally {
      window.removeEventListener('bytescape:openSourceView', capture);
    }
  });

  it('body tap-to-pause never fires for a tap landing on an anchor (backstop)', async () => {
    // Owner round-3 rejection: "hashtag text clickable but tapping pauses
    // video; needs backstop between tap handlers". An anchor inside the body
    // whose tap reaches the zone handler (no stopPropagation of its own)
    // must never toggle play/pause — the handler bails on closest('a').
    vi.spyOn(HTMLMediaElement.prototype, 'play').mockImplementation(() => Promise.resolve());
    const pauseSpy = vi.spyOn(HTMLMediaElement.prototype, 'pause').mockImplementation(() => {});

    const body = await mountVideoStory();
    const stray = document.createElement('a');
    stray.setAttribute('href', '#');
    stray.textContent = 'anchor in body';
    body.appendChild(stray);

    await tapMiddle(stray);
    // RED today: the zone handler runs for anchor taps and pauses the video.
    expect(pauseSpy).not.toHaveBeenCalled();

    // Control: the same middle tap on the body itself still pauses.
    await tapMiddle(body);
    expect(pauseSpy).toHaveBeenCalledTimes(1);
  });
});

// ── #18 round 2: story video teardown ──────────────────────────────────
// jsdom has no MediaSource, so the HLS branch is unreachable without faking
// the module. The fake is file-wide (vitest hoists vi.mock); it defaults to
// real-world jsdom behavior (isSupported() false), so every other test in
// this file keeps taking the native-src path unchanged.
const hlsMock = vi.hoisted(() => {
  const state = { supported: false, instances: [] as Array<{ src: string | null; destroyed: boolean }> };
  class FakeHls {
    src: string | null = null;
    destroyed = false;
    constructor(_cfg?: unknown) {
      state.instances.push(this);
    }
    static isSupported() {
      return state.supported;
    }
    loadSource(u: string) {
      this.src = u;
    }
    attachMedia(_el: unknown) {}
    destroy() {
      this.destroyed = true;
    }
  }
  return { state, FakeHls };
});
vi.mock('hls.js', () => ({ default: hlsMock.FakeHls }));

describe('story video teardown and source swap (owner issue #18, round 2)', () => {
  routes.set('/api/stories/seenPOST', () => ({ status: 200, body: { ok: true } }));

  const storyAuthor = { did: 'did:plc:x', handle: 'story.test', display_name: 'S', avatar: null };
  const baseStoryItem: StoryItem = {
    kind: 'story',
    uri: 'story://1',
    author_did: 'did:plc:x',
    created_at: '2026-11-20T12:00:00Z',
    expires_at: null,
    active_from: null,
    pinned: false,
    text: '',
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

  afterEach(() => {
    hlsMock.state.supported = false;
    hlsMock.state.instances.length = 0;
    vi.restoreAllMocks();
  });

  const videoStoryItem = (n: number, url: string): StoryItem => ({
    ...baseStoryItem,
    uri: `story://18-${n}`,
    media: [{ type: 'video', cid: `bafy18${n}`, mime_type: 'video/mp4', alt: '', duration: 12, url }],
  });

  // Right-third click on the body -> next(). jsdom rects are all zero, so
  // stub the body rect (900px) and click at clientX 800 (past 2/3 width).
  async function clickNext() {
    const body = container.querySelector('.story-viewer-body') as HTMLElement;
    vi.spyOn(body, 'getBoundingClientRect').mockReturnValue({
      left: 0, top: 0, width: 900, height: 600, right: 900, bottom: 600, x: 0, y: 0,
      toJSON: () => ({}),
    } as DOMRect);
    await act(async () => {
      body.dispatchEvent(new window.MouseEvent('click', { bubbles: true, cancelable: true, clientX: 800, clientY: 300 }));
      await tick();
      await tick();
    });
  }

  it('navigating between mp4 stories swaps the source on the reused video element', async () => {
    vi.spyOn(HTMLMediaElement.prototype, 'play').mockImplementation(() => Promise.resolve());
    const items = [
      videoStoryItem(1, 'https://cdn.test/one.mp4'),
      videoStoryItem(2, 'https://cdn.test/two.mp4'),
    ];
    const group: StoryGroup = { author: storyAuthor, seen: false, items };
    await mount(createElement(StoryViewer, { groups: [group], startGroup: 0, onClose: () => {} }));

    const video = container.querySelector('video') as HTMLVideoElement;
    expect(video.getAttribute('src')).toBe('https://cdn.test/one.mp4');
    // The current item renders unkeyed (StoryMedia at a fixed position), so
    // navigation re-runs the media effect on the SAME element — the exact
    // setup that let stacked players black out every story after the first.
    await clickNext();
    expect(video.getAttribute('src')).toBe('https://cdn.test/two.mp4');
  });

  it('tears down the previous Hls instance before the next story attaches (#18 black screen)', async () => {
    hlsMock.state.supported = true;
    vi.spyOn(HTMLMediaElement.prototype, 'play').mockImplementation(() => Promise.resolve());
    const items = [
      videoStoryItem(3, 'https://cdn.test/one.m3u8'),
      videoStoryItem(4, 'https://cdn.test/two.m3u8'),
    ];
    const group: StoryGroup = { author: storyAuthor, seen: false, items };
    await mount(createElement(StoryViewer, { groups: [group], startGroup: 0, onClose: () => {} }));

    expect(hlsMock.state.instances).toHaveLength(1);
    expect(hlsMock.state.instances[0].src).toBe('https://cdn.test/one.m3u8');

    await clickNext();

    expect(hlsMock.state.instances).toHaveLength(2);
    // RED before the fix: the old code returned its cleanup from inside
    // `import('hls.js').then(...)`, React never registered it, and the first
    // instance stayed live on the reused element beside the new one.
    expect(hlsMock.state.instances[0].destroyed).toBe(true);
    expect(hlsMock.state.instances[1].src).toBe('https://cdn.test/two.m3u8');
  });
});

describe('story video playback policy (owner issue #18, round 3)', () => {
  routes.set('/api/stories/seenPOST', () => ({ status: 200, body: { ok: true } }));

  const storyAuthor = { did: 'did:plc:x', handle: 'story.test', display_name: 'S', avatar: null };
  const videoItem: StoryItem = {
    kind: 'story',
    uri: 'story://18-r3',
    author_did: 'did:plc:x',
    created_at: '2026-11-20T12:00:00Z',
    expires_at: null,
    active_from: null,
    pinned: false,
    text: '',
    media: [{ type: 'video', cid: 'bafy18r3', mime_type: 'video/mp4', alt: '', duration: 12, url: 'https://cdn.test/r3.mp4' }],
    music_url: null,
    is_live: false,
    style: null,
    can_react: true,
    can_reply: true,
    like_count: 0,
    repost_count: 0,
    reply_count: 0,
  };

  const mountVideo = async () => {
    vi.spyOn(HTMLMediaElement.prototype, 'play').mockImplementation(() => Promise.resolve());
    const group: StoryGroup = { author: storyAuthor, seen: false, items: [videoItem] };
    await mount(createElement(StoryViewer, { groups: [group], startGroup: 0, onClose: () => {} }));
    return container.querySelector('video') as HTMLVideoElement;
  };

  it('mounts with preload="metadata" so non-playing story videos never eager-fetch (#18)', async () => {
    const video = await mountVideo();
    // RED before round 3: preload="auto" shipped despite round-1's commit
    // message claiming metadata — every story video eagerly fetched up front.
    expect(video.getAttribute('preload')).toBe('metadata');
  });

  it('stays muted through programmatic playback; only the sound button unmutes (#18)', async () => {
    const video = await mountVideo();
    const soundButton = container.querySelector('.story-sound-toggle') as HTMLButtonElement;

    await act(async () => {
      video.dispatchEvent(new window.Event('play'));
      await tick();
      await tick();
    });

    // RED before round 3: onPlay force-unmuted without a gesture. That
    // re-inits the Android audio sink mid-playback (glitch) and leaves the
    // element unmuted, so a later autoplay stall-resume can be blocked by
    // policy until a gesture — stories frozen on one frame.
    expect(video.muted).toBe(true);
    expect(soundButton.getAttribute('title')).toBe('Unmute');

    // Manual control still works: the button is the gesture-gated path.
    await click(soundButton);
    expect(video.muted).toBe(false);
    expect(soundButton.getAttribute('title')).toBe('Mute');
    expect(soundButton.textContent).toBe('\u{1F50A}');
  });
});
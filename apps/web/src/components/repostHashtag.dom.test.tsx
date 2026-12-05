// @vitest-environment jsdom
import { describe, expect, it, beforeEach, afterEach } from 'vitest';
import { act, createElement } from 'react';
import type { ReactElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import PostCard, { QuotePostCard } from './PostCard';
import type { FeedPost } from '../utils/api';

// Regression (owner issue #23, 2026-12-05): "hashtags in the repost are not
// clickable — the text of the hashtags appears to be clickable, but nothing
// happens". Both embed surfaces rendered the ORIGINAL post's text as raw
// text (no SafeMarkdown), so hashtags never tokenized into anchors: the
// repost embed (`.repost-embed-content`) and the fetched quote embed
// (`.quote-content`). The outer post body already went through SafeMarkdown,
// which is why only the embedded original was dead. These tests assert the
// embed renders an anchor and that clicking it dispatches the hashtag feed
// request (`bytescape:openSourceView`, consumed by FeedLayout).

(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;

globalThis.fetch = (async () => ({
  ok: false,
  status: 404,
  headers: { get: () => 'application/json' },
  json: async () => ({}),
  text: async () => '{}',
})) as unknown as typeof fetch;

// Promise.withResolvers is unavailable at this tsconfig lib level (es2024
// and later); the repo-standard executor form is the established pattern
// (App.dom.test.tsx:12, ExchangeScreen.dom.test.tsx:39).
const tick = () => new Promise<void>(r => setTimeout(r, 0));

async function mount(element: ReactElement) {
  const container = document.createElement('div');
  document.body.appendChild(container);
  const root: Root = createRoot(container);
  await act(async () => {
    root.render(element);
    await tick();
    await tick();
  });
  return {
    root,
    container,
    unmount: async () => {
      await act(async () => { root.unmount(); });
      container.remove();
    },
  };
}

async function click(el: Element) {
  await act(async () => {
    el.dispatchEvent(new window.MouseEvent('click', { bubbles: true, cancelable: true }));
    await tick();
    await tick();
  });
}

let cleanup: (() => Promise<void>) | null = null;

beforeEach(() => {
  cleanup = null;
});

afterEach(async () => {
  if (cleanup) await cleanup();
  cleanup = null;
});

/** A reshare feed row: the outer post's own text (no hashtag) plus the
 *  original carried in `original_post` with a hashtag in its text. */
function reshareRow(): FeedPost {
  return {
    id: 'at://did:plc:resharer000/app.bsky.feed.post/3n2qjres01',
    source: 'bytescape',
    author: { handle: '@resharer', display_name: 'Resharer' },
    content: 'Worth boosting',
    content_type: 'short',
    media: [],
    embeds: [],
    likes_count: 0,
    shares_count: 0,
    replies_count: 0,
    created_at: '2026-12-05T12:00:00Z',
    is_reshare: true,
    original_post: {
      id: 'at://did:plc:original000/app.bsky.feed.post/3n2qjorig01',
      source: 'bytescape',
      author: { handle: '@original', display_name: 'Original' },
      content: 'Greetings folks, happy #SelfPromoSaturday',
      content_type: 'short',
      media: [],
      embeds: [],
      likes_count: 0,
      shares_count: 0,
      replies_count: 0,
      created_at: '2026-12-05T11:00:00Z',
    },
  };
}

describe('repost-embed hashtags (owner issue #23)', () => {
  it('renders the embedded original\u2019s hashtag as a clickable anchor', async () => {
    const view = await mount(createElement(PostCard, { post: reshareRow() }));
    cleanup = view.unmount;

    const embed = view.container.querySelector('.repost-embed-content');
    expect(embed).not.toBeNull();
    const anchor = embed!.querySelector('a[href="#"]');
    expect(anchor).not.toBeNull();
    expect(anchor!.textContent).toBe('#SelfPromoSaturday');
  });

  it('clicking the repost-embed hashtag dispatches the hashtag feed request', async () => {
    const view = await mount(createElement(PostCard, { post: reshareRow() }));
    cleanup = view.unmount;

    const details: unknown[] = [];
    const capture = (e: Event) => details.push((e as CustomEvent).detail);
    window.addEventListener('bytescape:openSourceView', capture);
    try {
      const anchor = view.container.querySelector('.repost-embed-content a[href="#"]');
      expect(anchor).not.toBeNull();
      await click(anchor!);
    } finally {
      window.removeEventListener('bytescape:openSourceView', capture);
    }
    expect(details).toHaveLength(1);
    expect(details[0]).toMatchObject({ kind: 'hashtag', label: 'SelfPromoSaturday' });
  });
});

describe('quote-embed hashtags (owner issue #23)', () => {
  it('renders the quoted original\u2019s hashtag as a clickable anchor', async () => {
    const quotedPost = {
      author: { did: 'did:plc:quoted000', handle: 'quoted.test', displayName: 'Quoted' },
      record: { text: 'Share your #ttrpg content' },
      embed: {},
    };
    const view = await mount(createElement(QuotePostCard, { quotedPost }));
    cleanup = view.unmount;

    const embed = view.container.querySelector('.quote-content');
    expect(embed).not.toBeNull();
    const anchor = embed!.querySelector('a[href="#"]');
    expect(anchor).not.toBeNull();
    expect(anchor!.textContent).toBe('#ttrpg');
  });

  it('clicking the quote-embed hashtag dispatches the hashtag feed request', async () => {
    const quotedPost = {
      author: { did: 'did:plc:quoted000', handle: 'quoted.test', displayName: 'Quoted' },
      record: { text: 'Share your #ttrpg content' },
      embed: {},
    };
    const view = await mount(createElement(QuotePostCard, { quotedPost }));
    cleanup = view.unmount;

    const details: unknown[] = [];
    const capture = (e: Event) => details.push((e as CustomEvent).detail);
    window.addEventListener('bytescape:openSourceView', capture);
    try {
      const anchor = view.container.querySelector('.quote-content a[href="#"]');
      expect(anchor).not.toBeNull();
      await click(anchor!);
    } finally {
      window.removeEventListener('bytescape:openSourceView', capture);
    }
    expect(details).toHaveLength(1);
    expect(details[0]).toMatchObject({ kind: 'hashtag', label: 'ttrpg' });
  });
});

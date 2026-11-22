import { describe, expect, it } from 'vitest';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import type { FeedPost } from '../utils/api';

// Regression (owner 2026-11-20): a Bandcamp permalink is NOT a valid
// EmbeddedPlayer src — Bandcamp's player only accepts a numeric track/album
// id, so the old iframe showed Bandcamp's "Sorry, this track or album not
// available" page. BandcampEmbed now resolves the id via /api/og (og.rs
// extracts bandcamp_id/bandcamp_kind) and renders a plain anchor until it
// has one. A Bandcamp URL must also never produce a link-preview card (the
// embed IS the preview — no duplicate card), and the interaction row must
// trail the card on both layouts: media -> text -> reactions on visual
// posts, text -> reactions on text posts (owner flip 2026-11-21).
//
// Node env (same convention as quoteEmbed.test.tsx — renderToStaticMarkup,
// no DOM). useEffect never runs in a static render, so assertions cover the
// pre-resolve state: working anchor present, no broken iframe, no duplicate
// link card, row order correct.

// Browser-global stubs must exist BEFORE the PostCard module graph evaluates:
// PostCard.tsx and utils/api.ts read `window.location` at module load. A static
// import would evaluate those modules first and crash in the node env, so the
// card module is loaded after the stubs via await import().
const g = globalThis as Record<string, unknown>;
g.window = {
  location: { hostname: 'test.bytescape.social' },
  dispatchEvent: () => true,
  addEventListener: () => {},
  removeEventListener: () => {},
};
g.localStorage = { getItem: () => null, setItem: () => {}, removeItem: () => {} };

const { default: PostCard } = await import('./PostCard');

const BC_URL = 'https://fakeartist.bandcamp.com/track/neon-dust';

/** A post carrying a Bandcamp URL the way the server emits it: kind 'link'
 *  (the server never emits kind 'bandcamp'), so dedup must match by URL. */
function bandcampPost(over: Partial<FeedPost> = {}): FeedPost {
  return {
    id: 'at://did:plc:bandcamppost00000/app.bsky.feed.post/3n2qjxbcpst11',
    source: 'bytescape',
    author: { handle: '@feedqa-polish', display_name: 'feedqa-polish' },
    content: 'QA bandcamp post',
    content_type: 'short',
    media: [],
    embeds: [{ kind: 'link', url: BC_URL }],
    likes_count: 0,
    shares_count: 0,
    replies_count: 0,
    created_at: '2026-11-20T12:00:00Z',
    ...over,
  };
}

describe('bandcamp embed card (owner 2026-11-20)', () => {
  it('renders a working anchor instead of a broken iframe before the id resolves', () => {
    const html = renderToStaticMarkup(createElement(PostCard, { post: bandcampPost() }));
    // useEffect never runs in a static render: bc stays null, so the fallback
    // anchor must carry the URL — never an iframe with an unresolvable src.
    expect(html).toContain(BC_URL);
    expect(html).not.toContain('<iframe');
  });

  it('excludes the bandcamp URL from link-preview cards (no duplicate)', () => {
    const html = renderToStaticMarkup(createElement(PostCard, { post: bandcampPost() }));
    expect(html).not.toContain('post-link-card');
  });

  it('renders the embed (media) before the text, with reactions after the text', () => {
    const html = renderToStaticMarkup(createElement(PostCard, { post: bandcampPost() }));
    const urlIdx = html.indexOf(BC_URL);
    const textIdx = html.indexOf('QA bandcamp post');
    const actionsIdx = html.indexOf('post-actions');
    expect(urlIdx).toBeGreaterThan(-1);
    expect(textIdx).toBeGreaterThan(-1);
    expect(actionsIdx).toBeGreaterThan(-1);
    // media -> text -> reactions: owner flip 2026-11-21 (supersedes the
    // round-11 item 2 media -> reactions -> text order).
    expect(urlIdx).toBeLessThan(textIdx);
    expect(actionsIdx).toBeGreaterThan(textIdx);
  });

  it('renders a bandcamp URL found only in post content as an embed, not a link card', () => {
    const post = bandcampPost({
      embeds: [],
      content: `QA bandcamp post ${BC_URL}`,
    });
    const html = renderToStaticMarkup(createElement(PostCard, { post }));
    expect(html).toContain(BC_URL);
    expect(html).not.toContain('post-link-card');
    expect(html).not.toContain('<iframe');
    // Owner flip 2026-11-21: the interaction row trails the text (media ->
    // text -> reactions), never sitting between embed and text.
    expect(html.indexOf('post-actions')).toBeGreaterThan(html.indexOf('QA bandcamp post'));
  });
});

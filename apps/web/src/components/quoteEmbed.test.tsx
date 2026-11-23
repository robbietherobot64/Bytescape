import { describe, expect, it } from 'vitest';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import type { FeedPost } from '../utils/api';

// Regression (owner 2026-11-20): "resharing a post that has links in it results
// in the image formatting (repost first, added text below repost). It also
// does not show the link preview in the repost." A quote/reshare row must
// render the added text FIRST with the quoted original below it (a quote embed
// is a nested original, never media-first content), and the quoted original
// must show its link preview card exactly like a normal post.
//
// Node env (same convention as the other web suites — renderToStaticMarkup,
// no DOM).

// Browser-global stubs must exist BEFORE the PostCard module graph evaluates:
// PostCard.tsx and utils/api.ts read `window.location` at module load. A static
// import would evaluate those modules first and crash in the node env, so the
// card module is loaded after the stubs via await import() (test-only module
// loading boundary).
const g = globalThis as Record<string, unknown>;
g.window = {
  location: { hostname: 'test.bytescape.social' },
  dispatchEvent: () => true,
  addEventListener: () => {},
  removeEventListener: () => {},
};
g.localStorage = { getItem: () => null, setItem: () => {}, removeItem: () => {} };

const { default: PostCard, QuotePostCard } = await import('./PostCard');

const QUOTE_URI = 'at://did:plc:quotedlinkpost000/app.bsky.feed.post/3n2qjxkmriwsu';
const LINK_URL = 'https://www.rust-lang.org';

/** A feed row as the reshare API produces it: added comment + the original's
 *  text in the body, and a single quote embed pointing at the original. */
function quoteRow(over: Partial<FeedPost> = {}): FeedPost {
  return {
    id: 'at://did:plc:quoterfeedpost000/app.bsky.feed.post/3n2qjxt7wubdj',
    source: 'bytescape',
    author: { handle: '@feedqa-polish', display_name: 'feedqa-polish' },
    content: `QA quote comment\n\nQA link post ${LINK_URL}`,
    content_type: 'short',
    media: [],
    embeds: [{ kind: 'quote', url: QUOTE_URI }],
    likes_count: 0,
    shares_count: 0,
    replies_count: 0,
    created_at: '2026-11-20T12:00:00Z',
    ...over,
  };
}

/** The quoted original as `/api/bluesky/post` returns it (AppView view shape). */
function quotedLinkPost(embed?: Record<string, unknown>) {
  return {
    author: {
      did: 'did:plc:quotedlinkpost000',
      handle: 'feedqa-polish.test.bytescape.social',
      displayName: 'feedqa-polish',
    },
    record: { text: `QA link post ${LINK_URL}` },
    ...(embed ? { embed } : {}),
  };
}

describe('quote/reshare card (owner 2026-11-20)', () => {
  it('renders the added text before the quoted original', () => {
    const html = renderToStaticMarkup(createElement(PostCard, { post: quoteRow() }));
    const textIdx = html.indexOf('QA quote comment');
    const quoteIdx = html.indexOf('quote-embed');
    expect(textIdx).toBeGreaterThan(-1);
    expect(quoteIdx).toBeGreaterThan(-1);
    expect(textIdx).toBeLessThan(quoteIdx);
  });

  it('renders the added text before the quoted original (quoted_post_uri rows)', () => {
    const html = renderToStaticMarkup(
      createElement(PostCard, { post: quoteRow({ embeds: [], quoted_post_uri: QUOTE_URI }) }),
    );
    const textIdx = html.indexOf('QA quote comment');
    const quoteIdx = html.indexOf('quote-embed');
    expect(textIdx).toBeGreaterThan(-1);
    expect(quoteIdx).toBeGreaterThan(-1);
    expect(textIdx).toBeLessThan(quoteIdx);
  });

  it("shows the quoted original's external link preview card", () => {
    const html = renderToStaticMarkup(
      createElement(QuotePostCard, {
        quotedPost: quotedLinkPost({
          $type: 'app.bsky.embed.external#view',
          external: {
            uri: LINK_URL,
            title: 'Rust',
            description: 'A language empowering everyone.',
            thumb: 'https://static.rust-lang.org/logos/rust-logo-32x32.png',
          },
        }),
      }),
    );
    expect(html).toContain('post-link-card');
    expect(html).toContain(LINK_URL);
    expect(html).toContain('Rust');
  });

  it('shows a link preview for a text-only link-bearing original', () => {
    const html = renderToStaticMarkup(
      createElement(QuotePostCard, { quotedPost: quotedLinkPost() }),
    );
    expect(html).toContain('post-link-card');
    expect(html).toContain(LINK_URL);
  });

  // Regression: a quote whose URI is an https:// ActivityPub/twin object (a
  // reshare of AP/group content) used to fall back to "Quoted post unavailable".
  // After local resolution the endpoint returns a view-form payload like the one
  // below (author.did is the AP actor URL, not a did:). QuotePostEmbed fetches
  // that payload and delegates to QuotePostCard, so the render is asserted here:
  // the text + link preview must show, never the fallback.
  it('renders text + link preview from an https:// (AP/twin) quoted payload, not the fallback', () => {
    const apQuoted = {
      author: {
        did: 'https://remote.example/actors/alice',
        handle: 'alice.remote.example',
        displayName: 'Alice',
      },
      record: { text: `QA link post ${LINK_URL}` },
      embed: {
        $type: 'app.bsky.embed.external#view',
        external: {
          uri: LINK_URL,
          title: 'Rust',
          description: 'A language empowering everyone to build reliable and efficient software.',
          thumb: 'https://www.rust-lang.org/static/images/rust-logo-blk.svg',
        },
      },
    };
    const html = renderToStaticMarkup(createElement(QuotePostCard, { quotedPost: apQuoted }));
    expect(html).toContain('QA link post');
    expect(html).toContain('post-link-card');
    expect(html).toContain(LINK_URL);
    expect(html).toContain('Rust');
    expect(html).not.toContain('Quoted post unavailable');
  });
});
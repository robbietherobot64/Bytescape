import { describe, expect, it } from 'vitest';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import type { FeedPost } from '../utils/api';

// Regression (owner bugs 1–3, 2026-11-23): a group/link post carrying only a
// title must render the title + its link card with NO empty text box, and a
// link card must be a clickable anchor to the external URL (the lightbox stays
// for genuine image attachments only). A post WITH a body still gets the box.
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

const { default: PostCard } = await import('./PostCard');

const ARTICLE_URL =
  'https://piefed.ca/c/linux@programming.dev/p/1087910/ladybird-browser-alpha-release-available-on-linux';

/** A title-only group (Lemmy/PieFed) link post as the server bridge shapes it:
 *  title line, no body, external URL as a `link` embed — never media. */
function groupPost(over: Partial<FeedPost> = {}): FeedPost {
  return {
    id: 'https://lemmy.world/post/55353427',
    source: 'lemmy',
    author: { handle: '@poster@lemmy.world', display_name: 'poster' },
    content: 'Ladybird browser alpha release available on Linux',
    content_type: 'short',
    media: [],
    embeds: [{ kind: 'link', url: ARTICLE_URL }],
    likes_count: 0,
    shares_count: 0,
    replies_count: 0,
    created_at: '2026-11-23T12:00:00Z',
    ...over,
  };
}

describe('title-only group posts (owner bugs 1–3, 2026-11-23)', () => {
  it('renders the link card as a clickable anchor and no empty body box', () => {
    const html = renderToStaticMarkup(createElement(PostCard, { post: groupPost() }));
    expect(html).toContain('Ladybird browser alpha release available on Linux');
    expect(html).toContain('post-link-card');
    expect(html).toContain(`href="${ARTICLE_URL}"`);
    expect(html).not.toContain('post-body');
    expect(html).not.toContain('post-media-block');
  });

  it('keeps the body box when the post actually has a body', () => {
    const html = renderToStaticMarkup(
      createElement(PostCard, {
        post: groupPost({
          content: 'Ladybird browser alpha release available on Linux\n\nShips with a native ad blocker.',
          embeds: [{ kind: 'link', url: ARTICLE_URL }],
        }),
      }),
    );
    expect(html).toContain('post-body');
    expect(html).toContain('Ships with a native ad blocker.');
    expect(html).toContain('post-link-card');
  });

  it('keeps media-first rendering for genuine image attachments, without an empty box', () => {
    const html = renderToStaticMarkup(
      createElement(PostCard, {
        post: groupPost({
          media: [{ url: 'https://lemmy.world/pictrs/image/abc123.webp', mime_type: 'image/webp' }],
          embeds: [],
        }),
      }),
    );
    expect(html).toContain('post-media-block');
    expect(html).not.toContain('post-body');
  });
});

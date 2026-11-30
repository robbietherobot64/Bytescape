import { describe, expect, it } from 'vitest';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import type { FeedPost } from '../utils/api';

// Safe-autofix batch regressions (owner issues #9 + #24):
//  - #9: a text post whose body carries several external links renders
//    exactly ONE LinkPreview card, not one per extracted URL.
//  - #24: a youtube.com/@channel URL is not an embeddable video — it flows
//    to a LinkPreview card, never the YouTube video-embed path.
//
// Node env, same convention as the other PostCard suites: window/localStorage
// stubs installed BEFORE the module graph evaluates (utils/api.ts reads
// `window.location` at module load), card loaded via await import().

const g = globalThis as Record<string, unknown>;
g.window = {
  location: { hostname: 'test.bytescape.social' },
  dispatchEvent: () => true,
  addEventListener: () => {},
  removeEventListener: () => {},
};
g.localStorage = { getItem: () => null, setItem: () => {}, removeItem: () => {} };

const { default: PostCard } = await import('./PostCard');

const URL_A = 'https://example.com/first-article';
const URL_B = 'https://other.example.org/second-article';
const YT_HANDLE_URL = 'https://www.youtube.com/@somehandle';

/** A media-less, embed-less text post — the shape that triggers content-URL
 *  extraction (`shouldExtractContentUrls`). */
function textPost(content: string): FeedPost {
  return {
    id: 'at://did:plc:a/app.bsky.feed.post/1',
    source: 'bluesky',
    author: { handle: 'alice.test', display_name: 'Alice' },
    content,
    content_type: 'short',
    media: [],
    embeds: [],
    likes_count: 0,
    shares_count: 0,
    replies_count: 0,
    created_at: '2026-11-30T12:00:00Z',
  };
}

const linkCardCount = (html: string) => (html.match(/post-link-card/g) || []).length;

describe('link previews (owner issues #9, #24)', () => {
  it('#9: two content URLs render exactly one LinkPreview card', () => {
    const html = renderToStaticMarkup(
      createElement(PostCard, {
        post: textPost(`Two links today: ${URL_A} and ${URL_B}.`),
      }),
    );
    // Both URLs stay reachable as body anchors …
    expect(html).toContain(URL_A);
    expect(html).toContain(URL_B);
    // … but exactly ONE preview card renders (`.slice(0, 1)` per bucket).
    expect(linkCardCount(html)).toBe(1);
  });

  it('#9: a single content URL still renders exactly one LinkPreview card', () => {
    const html = renderToStaticMarkup(
      createElement(PostCard, { post: textPost(`Single link: ${URL_A}`) }),
    );
    expect(linkCardCount(html)).toBe(1);
    expect(html).toContain(`href="${URL_A}"`);
  });

  it('#24: a youtube channel URL renders a LinkPreview, not the video embed', () => {
    const html = renderToStaticMarkup(
      createElement(PostCard, {
        post: textPost(`New uploads from the channel: ${YT_HANDLE_URL}`),
      }),
    );
    // No extractable 11-char id → not a video: the URL gets the link card …
    expect(linkCardCount(html)).toBe(1);
    expect(html).toContain(`href="${YT_HANDLE_URL}"`);
    // … and the YouTube embed markup stays away entirely.
    expect(html).not.toContain('youtube-embed');
    expect(html).not.toContain('youtube-nocookie');
  });
});

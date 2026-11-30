import { describe, expect, it } from 'vitest';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';

// Mobile toolbar rework (owner issue #13): the platform dropdown is gone from
// the ≤550px toolbar — media-type filtering moves to an always-visible
// content-type <select> mirroring the desktop action bar, alongside the
// Popular/New toggle, time-period select, and compose button.
//
// Node env, same convention as every other web suite: browser globals stubbed
// BEFORE the FeedColumn module graph evaluates (utils/api.ts reads
// `window.location` at module load), component loaded via await import().

const g = globalThis as Record<string, unknown>;
g.window = {
  location: { hostname: 'test.bytescape.social' },
  dispatchEvent: () => true,
  addEventListener: () => {},
  removeEventListener: () => {},
};
g.localStorage = { getItem: () => null, setItem: () => {}, removeItem: () => {} };

const { default: FeedColumn } = await import('./FeedColumn');

/** Empty-feed render — the toolbar (and its type select) must paint even when
 *  there are no posts. `posts: []` keeps PostCard out of the render path. */
function renderFeed(over: {
  typeFilter?: string[];
  platform?: string;
} = {}): string {
  return renderToStaticMarkup(
    createElement(FeedColumn, {
      posts: [],
      loading: false,
      error: '',
      feedMode: 'aggregated',
      onRetry: () => {},
      typeFilter: over.typeFilter,
      onTypeChange: () => {},
      platform: over.platform,
      sortMode: 'popular',
      onSortChange: () => {},
      onWindowChange: () => {},
    }),
  );
}

describe('FeedColumn mobile toolbar (owner issue #13)', () => {
  it('renders the content-type select with the full option list', () => {
    const html = renderFeed({ typeFilter: ['video'] });
    expect(html).toContain('feed-mobile-toolbar');

    const start = html.indexOf('feed-type-select-mobile');
    expect(start).toBeGreaterThan(-1);
    const end = html.indexOf('</select>', start);
    expect(end).toBeGreaterThan(start);
    const seg = html.slice(start, end);

    // All 13 buckets: All content, Text, Blog, Images, Videos, Links, Events,
    // Classifieds, Live, Audio, Polls, Lists, Other.
    expect((seg.match(/<option/g) || []).length).toBe(13);
    expect(seg).toContain('All content');
    expect(seg).toContain('Text');
    expect(seg).toContain('Blog');
    expect(seg).toContain('Images');
    expect(seg).toContain('Videos');
    expect(seg).toContain('Links');
    expect(seg).toContain('Events');
    expect(seg).toContain('Classifieds');
    expect(seg).toContain('Live');
    expect(seg).toContain('Audio');
    expect(seg).toContain('Polls');
    expect(seg).toContain('Lists');
    expect(seg).toContain('Other');
    expect(seg).toContain('aria-label="Filter by content type"');
  });

  it('no longer renders any platform picker in the toolbar', () => {
    const html = renderFeed();
    // The removed dropdown wrapper (platform chips / Platform button).
    expect(html).not.toContain('feed-dropdown-wrapper');
    expect(html).not.toMatch(/Platform/);
    // Empty-feed copy with platform=all points at the type filter instead.
    expect(html).toContain('Content matching your interests');
  });

  it('keeps the sort toggle, time-period select, and compose button', () => {
    const html = renderFeed();
    expect(html).toContain('feed-sort-toggle');
    expect(html).toContain('feed-window-select-mobile');
    expect(html).toContain('feed-compose-btn-mobile');
  });
});

import { describe, expect, it } from 'vitest';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';

// Feed loading polish (owner issue #92): the feed renders exactly ONE loading
// message — the dynamic terminal-style loader — in every loading state.
// The old plain-text placeholders ("Loading more...", "Loading more posts...")
// are gone, and the loading-more state now shows the TerminalLoader too.
//
// Node env, same convention as feedColumnMobileToolbar.test.tsx: browser
// globals stubbed BEFORE the FeedColumn module graph evaluates, component
// loaded via await import().

const g = globalThis as Record<string, unknown>;
g.window = {
  location: { hostname: 'test.bytescape.social' },
  dispatchEvent: () => true,
  addEventListener: () => {},
  removeEventListener: () => {},
};
g.localStorage = { getItem: () => null, setItem: () => {}, removeItem: () => {} };

const { default: FeedColumn } = await import('./FeedColumn');

function renderFeed(over: Record<string, unknown> = {}): string {
  return renderToStaticMarkup(
    createElement(FeedColumn, {
      posts: [],
      loading: false,
      error: '',
      feedMode: 'aggregated',
      onRetry: () => {},
      typeFilter: undefined,
      onTypeChange: () => {},
      platform: undefined,
      sortMode: 'popular',
      onSortChange: () => {},
      onWindowChange: () => {},
      ...over,
    }),
  );
}

describe('FeedColumn single loading message (owner issue #92)', () => {
  it('shows one terminal loader, no text placeholder, when loading more', () => {
    const html = renderFeed({ loadingMore: true, hasMore: true });
    expect(html.match(/class="terminal-loader"/g)?.length).toBe(1);
    expect(html).not.toContain('Loading more');
  });

  it('renders no loader while already showing the initial terminal + skeleton', () => {
    // loading=true already paints one TerminalLoader in the main branch;
    // the loadingMore branch must not add a second one.
    const html = renderFeed({ loading: true, loadingMore: true, hasMore: true });
    expect(html.match(/class="terminal-loader"/g)?.length).toBe(1);
    expect(html).not.toContain('Loading more');
  });

  it('shows one terminal loader and no legacy text on initial load', () => {
    const html = renderFeed({ loading: true });
    expect(html.match(/class="terminal-loader"/g)?.length).toBe(1);
    expect(html).not.toContain('Loading posts');
    expect(html).not.toContain('Loading more');
  });

  it('shows the seed-phase terminal copy while initially loading (owner round 2)', () => {
    // Static markup renders the first revealed line only; the full real-stage
    // line sets are pinned in TerminalLoader.test.tsx.
    const html = renderFeed({ loading: true });
    expect(html).toContain('assembling personalized stream');
    expect(html).not.toContain('fetching next page');
    expect(html).not.toContain('hydrating pds index');
    expect(html).not.toContain('merging firehose deltas');
  });

  it('switches the loader to the page-fetch copy while loading more (owner round 2)', () => {
    const html = renderFeed({ loadingMore: true, hasMore: true });
    expect(html).toContain('fetching next page');
    expect(html).not.toContain('phase=seed');
    expect(html).not.toContain('hydrating pds index');
  });
});

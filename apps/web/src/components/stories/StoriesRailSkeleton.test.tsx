import { describe, expect, it } from 'vitest';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';

// Stories loading polish (owner issue #92): each skeleton circle shows the
// bytescape logo (BrandMark img) instead of a bare "·", while the rail is in
// its loading state (groups === null, fetch never resolves here).
//
// Node env, same convention as the other web suites: browser globals stubbed
// BEFORE the StoriesRail module graph evaluates (utils/api.ts reads
// `window.location` at module load), component loaded via await import().

const g = globalThis as Record<string, unknown>;
g.window = {
  location: { hostname: 'test.bytescape.social' },
  dispatchEvent: () => true,
  addEventListener: () => {},
  removeEventListener: () => {},
  matchMedia: () => ({ matches: false, addEventListener: () => {}, removeEventListener: () => {} }),
};
g.localStorage = { getItem: () => null, setItem: () => {}, removeItem: () => {} };

const { default: StoriesRail } = await import('./StoriesRail');

describe('StoriesRail skeleton (owner issue #92)', () => {
  it('shows the bytescape logo in every loading circle', () => {
    const html = renderToStaticMarkup(
      createElement(StoriesRail, {
        onOpenGroup: () => {},
        onOpenComposer: () => {},
        onExplore: () => {},
      }),
    );
    expect(html).toContain('stories-rail-scroller');
    expect(html.match(/src="\/brand\/logo-mark\.svg"/g)?.length).toBe(5);
    expect(html).toContain('story-ring-avatar-logo');
  });
});

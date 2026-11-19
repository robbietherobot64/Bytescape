import { describe, expect, it } from 'vitest';

// Test-boundary exception to the static-import rule: api.ts reads
// `window.location` at module load and vitest runs this suite in the node
// environment, so the window shell below MUST run before './api' evaluates.
// A static import would be hoisted above it and crash the suite at load.
(globalThis as Record<string, unknown>).window = {
  location: { hostname: 'test.bytescape.social', href: '/app' },
};
const { suggestedGroupHandle, formatSubscriberCount } = await import('./api');

describe('suggestedGroupHandle (panel identity line)', () => {
  it('renders a community as c/name@instance', () => {
    expect(suggestedGroupHandle({ name: 'science', instance: 'lemmy.world' })).toBe(
      'c/science@lemmy.world',
    );
  });

  it('uses the community home instance, not the instance that answered the search', () => {
    expect(suggestedGroupHandle({ name: 'cats', instance: 'piefed.social' })).toBe(
      'c/cats@piefed.social',
    );
  });
});

describe('formatSubscriberCount (panel subscriber line)', () => {
  it('keeps small counts exact', () => {
    expect(formatSubscriberCount(0)).toBe('0');
    expect(formatSubscriberCount(999)).toBe('999');
  });

  it('compacts thousands and millions to one decimal', () => {
    expect(formatSubscriberCount(1000)).toBe('1k');
    expect(formatSubscriberCount(1200)).toBe('1.2k');
    expect(formatSubscriberCount(1_000_000)).toBe('1M');
    expect(formatSubscriberCount(2_500_000)).toBe('2.5M');
  });
});
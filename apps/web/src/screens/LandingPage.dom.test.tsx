// @vitest-environment jsdom
import { describe, expect, it, beforeEach, afterEach } from 'vitest';
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import LandingPage from './LandingPage';

(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;

// Copy regression suite: the landing must never restate the killed metrics
// (one wall / three networks / 23 controls / "verified") and must carry the
// owner-supplied hero copy. Assertions are presence/absence on rendered text
// so copy edits fail loudly without depending on component internals.

describe('LandingPage copy', () => {
  let container: HTMLDivElement;
  let root: Root;

  beforeEach(async () => {
    window.history.replaceState({}, '', '/');
    container = document.createElement('div');
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => {
      root.render(<LandingPage onJoin={() => {}} />);
    });
  });

  afterEach(async () => {
    await act(async () => root.unmount());
    container.remove();
  });

  const text = () => container.textContent ?? '';

  it('never claims the killed metrics', () => {
    const t = text();
    expect(t).not.toContain('One wall');
    expect(t).not.toContain('Three networks');
    expect(t).not.toContain('23 controls');
    expect(t.toLowerCase()).not.toContain('verified');
  });

  it('carries the owner-supplied hero copy verbatim', () => {
    const t = text();
    expect(t).toContain('rebuilding your social graph on the open web');
    expect(t).toContain('black box algorithms');
    expect(t).toContain('reclaim your feeds today!');
  });

  it('renders the interests section with chips from the app catalog', () => {
    expect(container.querySelector('.lp-interests')).not.toBeNull();
    expect(text()).toMatch(/no black-box algorithms/i);
    const chips = container.querySelectorAll('.lp-chip');
    expect(chips.length).toBeGreaterThan(0);
    expect(text()).toContain('Cats');
  });

  it('shows the skin switch without defaulting to a skin', () => {
    expect(container.querySelector('.lp-skinswitch')).not.toBeNull();
    expect(container.querySelector('.lp-skin-xp')).toBeNull();
    expect(container.querySelector('.lp-skin-myspace')).toBeNull();
  });
});

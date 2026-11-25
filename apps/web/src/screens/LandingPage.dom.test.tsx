// @vitest-environment jsdom
import { describe, expect, it, beforeEach, afterEach } from 'vitest';
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import LandingPage from './LandingPage';

(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;

// jsdom ships no matchMedia; the intro driver's reduced-motion guard needs it
// as soon as the landing mounts (same polyfill as App.dom.test.tsx).
window.matchMedia = ((query: string) => ({
  matches: false,
  media: query,
  onchange: null,
  addListener: () => {},
  removeListener: () => {},
  addEventListener: () => {},
  removeEventListener: () => {},
  dispatchEvent: () => false,
})) as unknown as typeof window.matchMedia;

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
    // P1, first paragraph, exact:
    expect(t).toContain(
      'Bytescape is an open-source social network that rescues your posts, photos, and ' +
        'friends from closed platforms, rebuilding your social graph on the open web. Your ' +
        'imported archive lands in a customizable profile feed and media vault, and your ' +
        'primary feed is curated by your own interests, rather than black box algorithms, ' +
        'populated with content from Bluesky, Mastodon, Lemmy, PieFed, and more.',
    );
    // P2 tail, second paragraph, exact:
    expect(t).toContain(
      'Log in with Bluesky or Mastodon and your identity is linked to the wider open web, ' +
        'with the ability for full migration of followers, media, and posts. Self-host your ' +
        'own open source social network and reclaim your feeds today!',
    );
  });

  it('uses the exact owner strings for the export step and interests blurb', () => {
    const t = text();
    // FLOW_STEPS export step, exact (no trailing period):
    expect(t).toContain(
      'Facebook, Instagram, Threads, Mastodon export - we walk you through the process',
    );
    // Interests section blurb, exact:
    expect(t).toContain('we give users control - no spyware/tracking, no black-box algorithms, no ads');
  });

  it('renders the interests section with chips from the app catalog', () => {
    expect(container.querySelector('.lp-interests')).not.toBeNull();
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

// Presence-only suite for the sticky scroll intro: markup must exist and be
// structured correctly; no math or animation-frame assertions (jsdom has no
// layout, so the driver leaves the intro in reduced mode there).
describe('LandingPage intro', () => {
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

  it('renders the intro wall, stage, and scroll hint', () => {
    const intro = container.querySelector('.lp-intro');
    expect(intro).not.toBeNull();
    expect(container.querySelector('.lp-intro-stage')).not.toBeNull();
    const wall = container.querySelector('.lp-wall');
    expect(wall).not.toBeNull();
    expect(wall?.getAttribute('aria-hidden')).toBe('true');
    expect(wall?.querySelectorAll('.lp-wall-q').length).toBe(4);
    expect(intro?.querySelector('.lp-field')).not.toBeNull();
    expect(intro?.querySelector('.lp-frag')).not.toBeNull();
    const graffiti = intro?.querySelector('.lp-h1-graffiti');
    expect(graffiti?.textContent?.trim()).toBe('break out');
    expect(graffiti?.querySelector('br')).toBeNull();
    const hint = container.querySelector('.lp-scroll-hint');
    expect(hint).not.toBeNull();
    expect(hint?.getAttribute('aria-hidden')).toBe('true');
    expect(hint?.textContent).toMatch(/scroll/);
    // Hidden until run mode (default matchMedia polyfill path): the driver
    // lands in reduced mode (jsdom reports clientHeight 0 -> runway < 60),
    // and the hint's display is gated solely by the stylesheet's
    // [data-intro-mode='run'] selector - no inline style may pre-show it.
    // Presence-only: jsdom computes no CSS, so no visibility assertions.
    expect(intro?.getAttribute('data-intro-mode')).toBe('reduced');
    expect((hint as HTMLElement).style.display).toBe('');
  });

  it('nests the hero inside the intro stage and carries the pixel-art thumb', () => {
    const intro = container.querySelector('.lp-intro');
    const stage = intro?.querySelector('.lp-intro-stage');
    expect(stage?.querySelector('.lp-hero')).not.toBeNull();
    const fig = stage?.querySelector('.lp-hero-thumb');
    expect(fig).not.toBeNull();
    expect(fig?.querySelector('img')).toBeNull();
    expect(fig?.querySelector('svg')).not.toBeNull();
    // Focus hygiene: the hero sits behind the opaque wall in run mode, so
    // it must be inert while the wall covers it and fully restored here
    // (jsdom leaves the intro in reduced mode).
    const hero = stage?.querySelector('.lp-hero');
    expect(hero).not.toBeNull();
    expect(hero?.hasAttribute('inert')).toBe(false);
    // Brick-seam fix: run mode stamps per-tile background-position offsets;
    // reduced mode must leave no inline offsets behind.
    for (const q of stage?.querySelectorAll('.lp-wall-q') ?? []) {
      expect((q as HTMLElement).style.backgroundPosition).toBe('');
    }
  });
});

// Reduced-motion gate (should-fix 8): when the prefers-reduced-motion query
// matches, the driver must leave the intro in reduced mode — presence-only.
describe('LandingPage reduced motion', () => {
  let container: HTMLDivElement;
  let root: Root;
  let originalMatchMedia: typeof window.matchMedia;

  beforeEach(async () => {
    window.history.replaceState({}, '', '/');
    originalMatchMedia = window.matchMedia;
    window.matchMedia = ((query: string) => ({
      matches: query.includes('prefers-reduced-motion'),
      media: query,
      onchange: null,
      addListener: () => {},
      removeListener: () => {},
      addEventListener: () => {},
      removeEventListener: () => {},
      dispatchEvent: () => false,
    })) as unknown as typeof window.matchMedia;
    container = document.createElement('div');
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => {
      root.render(<LandingPage onJoin={() => {}} />);
    });
  });

  afterEach(async () => {
    await act(async () => {
      root.unmount();
    });
    container.remove();
    window.matchMedia = originalMatchMedia;
  });

  it('stays in reduced mode when prefers-reduced-motion matches', () => {
    const intro = container.querySelector('.lp-intro');
    expect(intro).not.toBeNull();
    expect(intro?.getAttribute('data-intro-mode')).toBe('reduced');
    // Reduced mode renders the final hero exactly as before: visible and
    // focusable (no inert left behind by the run-mode focus guard).
    const hero = container.querySelector('.lp-hero');
    expect(hero).not.toBeNull();
    expect(hero?.hasAttribute('inert')).toBe(false);
    expect(hero?.querySelector('.lp-btn-primary')).not.toBeNull();
  });
});

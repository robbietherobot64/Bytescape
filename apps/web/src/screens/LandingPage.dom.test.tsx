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

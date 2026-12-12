// @vitest-environment jsdom
import { describe, expect, it, afterEach } from 'vitest';
import { act, createElement } from 'react';
import type { ComponentProps, ReactElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import FeedColumn from './FeedColumn';

// Terminal loader must name the interests of the IN-FLIGHT feed request
// (owner issue #92 round 3: "loading message shows interests I am not
// subscribed to — previous interests, not current subscriptions").
//
// Renders the REAL FeedColumn with a stale localStorage
// `bytescape_interests` cache and `interestSources` = server truth from
// FeedLayout's loadSavedInterests(). The loader lines must follow the prop,
// never the stale cache; without the prop the cache fallback (pre-answer
// frames) still applies. jsdom provides window/localStorage, so no
// pre-import global stubbing is needed (unlike the node-env tests).
// Reveal advances on a 260ms interval, so timers are advanced to flush all
// buildLines() rows into the DOM before asserting.
(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;

const tick = () => new Promise<void>(r => setTimeout(r, 0));

// Shared loading-state defaults for the three render sites below.
function baseProps(over: Partial<ComponentProps<typeof FeedColumn>> = {}): ComponentProps<typeof FeedColumn> {
  return {
    posts: [],
    loading: true,
    error: '',
    feedMode: 'aggregated',
    onRetry: () => {},
    ...over,
  };
}

let container: HTMLDivElement;
let root: Root;

async function mount(element: ReactElement) {
  container = document.createElement('div');
  document.body.appendChild(container);
  root = createRoot(container);
  await act(async () => {
    root.render(element);
    await tick();
  });
}

async function advanceReveal() {
  await act(async () => {
    await new Promise<void>(r => setTimeout(r, 1100));
  });
}

async function unmount() {
  await act(async () => {
    root.unmount();
    await tick();
  });
  container.remove();
}

afterEach(async () => {
  await unmount();
  localStorage.clear();
});

describe('FeedColumn interestSources (owner issue #92 round 3)', () => {
  it('loader shows server-truth interests, not the stale localStorage cache', async () => {
    localStorage.setItem('bytescape_interests', JSON.stringify(['old-interest']));
    await mount(createElement(FeedColumn, baseProps({ interestSources: ['current-a', 'current-b'] })));
    await advanceReveal();
    const text = container.textContent || '';
    expect(text).toContain('interest: current-a');
    expect(text).toContain('interest: current-b');
    expect(text).not.toContain('interest: old-interest');
  });

  it('loader keeps an empty server selection empty (never re-falls-back to cache)', async () => {
    localStorage.setItem('bytescape_interests', JSON.stringify(['old-interest']));
    await mount(createElement(FeedColumn, baseProps({ interestSources: [] })));
    await advanceReveal();
    const text = container.textContent || '';
    expect(text).not.toContain('interest:');
    expect(text).not.toContain('old-interest');
    // The pipeline still narrates the load without interests.
    expect(text).toContain('bytescape feed :: assembling personalized stream');
    expect(text).toContain('GET /api/feed/combined?phase=seed');
  });

  it('pre-answer fallback (no prop yet) still shows the cached interests', async () => {
    localStorage.setItem('bytescape_interests', JSON.stringify(['old-interest']));
    await mount(createElement(FeedColumn, baseProps()));
    await advanceReveal();
    const text = container.textContent || '';
    expect(text).toContain('interest: old-interest');
  });
});

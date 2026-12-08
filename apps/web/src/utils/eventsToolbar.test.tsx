import { describe, expect, it, vi } from 'vitest';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';

// Events toolbar rework (owner 2026-11-20): the Upcoming dropdown and the
// Filters dropdown are gone; toolbar row 2 is an always-visible
// Starting Date / Ending Date / Location row plus <MapListToggle/>.
// dateFrom defaults to today, dates persist under `bytescape_event_dates`
// and location under `bytescape_event_location`, and the right rail's
// "Your location" input is two-way synced with the toolbar location via
// props lifted into EventsLayout.
//
// Node env, same convention as every other web suite: renderToStaticMarkup
// + browser-global stubs installed BEFORE the module import (no jsdom).
// EventsLayout is imported DEEPLY (the @bytescape/events-ui barrel pulls
// map-ui → leaflet, which reads `document` at module load).

// Browser-global stubs must exist BEFORE the EventsLayout module graph
// evaluates (its initializers read localStorage synchronously). A static
// import would evaluate those modules first and crash in node, so the
// layout is loaded after the stubs via await import().
const g = globalThis as Record<string, unknown>;
// Minimal browser globals for leaflet (pulled via EventsLayout → EventsMap →
// map-ui) — it reads `window.navigator` / `document` at module load.
const documentStub = {
  createElement: () => ({ style: {}, setAttribute: () => {}, appendChild: () => {} }),
  createElementNS: () => ({ style: {}, setAttribute: () => {}, appendChild: () => {} }),
  addEventListener: () => {},
  removeEventListener: () => {},
  documentElement: { style: {} },
  body: { appendChild: () => {}, removeChild: () => {} },
  head: { appendChild: () => {} },
};
g.document = documentStub;
g.window = {
  navigator: { userAgent: 'node-test', platform: 'node' },
  document: documentStub,
  addEventListener: () => {},
  removeEventListener: () => {},
  dispatchEvent: () => true,
  location: { hostname: 'test.bytescape.social' },
  devicePixelRatio: 1,
};
g.screen = { width: 1024, height: 768 };
const storage = new Map<string, string>();

g.localStorage = {
  getItem: (key: string) => storage.get(key) ?? null,
  setItem: (key: string, value: string) => {
    storage.set(key, String(value));
  },
  removeItem: (key: string) => {
    storage.delete(key);
  },
};

// leaflet.markercluster expects a global `L` — leaflet sets it only when it
// finds `window`, so pre-load leaflet (with the stubs above in place) and
// expose it before the ClusteredMap module graph evaluates.
const leaflet = (await import('leaflet')).default;
g.L = leaflet;

// Deep source import — static imports evaluate before this file's statements
// (the stubs above), which would crash in node: this await import() is the
// deliberate test-only module loading boundary, same as newPostsChip.test.tsx.
const { default: EventsLayout } = await import(
  '../../../../packages/events-ui/src/EventsLayout'
);

const NOOP = () => {};

function renderLayout() {
  return renderToStaticMarkup(
    createElement(EventsLayout, { viewer: null, onRequireSignIn: NOOP }),
  );
}

const localToday = () => {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
};

describe('Events toolbar — always-visible date/location row', () => {
  it('row 2 renders Starting Date, Ending Date, Location and MapListToggle — no dropdowns', () => {
    storage.clear();
    const html = renderLayout();
    expect(html).toContain('Starting Date');
    expect(html).toContain('Ending Date');
    expect(html).toContain('Location');
    expect(html).toContain('mapui-toggle');
    // Upcoming/status select and the Filters dropdown are gone.
    expect(html).not.toContain('<select');
    expect(html).not.toContain('<option');
    expect(html).not.toContain('feed-sort-select');
    expect(html).not.toContain('Filters (');
    expect(html).not.toContain('value="upcoming"');
    expect(html).not.toContain('value="all"');
  });

  it('start date defaults to today (YYYY-MM-DD) with no persisted range', () => {
    storage.clear();
    const html = renderLayout();
    expect(html).toContain(`type="date" value="${localToday()}"`);
  });

  it('rehydrates the persisted date range from bytescape_event_dates', () => {
    storage.clear();
    storage.set(
      'bytescape_event_dates',
      JSON.stringify({ dateFrom: '2026-01-05', dateTo: '2026-02-06' }),
    );
    const html = renderLayout();
    expect(html).toContain('value="2026-01-05"');
    expect(html).toContain('value="2026-02-06"');
  });

  it('prefills the persisted location into BOTH the toolbar input and the sidebar "Your location" input (single lifted state)', () => {
    storage.clear();
    storage.set('bytescape_event_location', 'Lisbon');
    const html = renderLayout();
    expect(html).toContain('Your location');
    expect(html.split('value="Lisbon"').length - 1).toBe(2);
  });

  it('clears storage → both location inputs render the same empty value from the one state', () => {
    storage.clear();
    const html = renderLayout();
    // Toolbar Location label + sidebar "Your location" label both render.
    expect(html).toContain('Your location');
    expect(html).not.toContain('value="Lisbon"');
  });

  it('removes a stored default range (today + open-ended) so the default keeps rolling with the calendar', () => {
    storage.clear();
    storage.set(
      'bytescape_event_dates',
      JSON.stringify({ dateFrom: localToday(), dateTo: '' }),
    );
    renderLayout();
    expect(storage.get('bytescape_event_dates')).toBeUndefined();
  });
});


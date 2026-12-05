// @vitest-environment jsdom
import { describe, expect, it, beforeEach, afterEach } from 'vitest';
import { act } from 'react';
import type { ReactElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import ExchangeScreen from './ExchangeScreen';
import type { ClassifiedListing } from '../utils/api';

// jsdom suite for the classifieds NSFW contract (server gate + client blur):
// a marked listing card renders the reveal overlay over blurred content,
// revealing clears the blur in both card and detail panes, and a 403 from the
// server's Exclude gate (label-backfill race: the list row predates the gate)
// clears the stale detail and explains itself instead of rendering it.

(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;

type Spec = { status?: number; body?: unknown };
const routes = new Map<string, (init?: RequestInit) => Spec | Promise<Spec>>();

const routeKey = (url: string, init?: RequestInit) =>
  `${new URL(url, window.location.origin).pathname}${(init?.method ?? 'GET').toUpperCase()}`;

globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
  const url = String(input);
  const handler = routes.get(routeKey(url, init));
  const spec = handler ? await handler(init) : { status: 404, body: 'no route' };
  const status = spec.status ?? 200;
  return {
    ok: status >= 200 && status < 300,
    status,
    headers: {
      get: (k: string) => (k.toLowerCase() === 'content-type' ? 'application/json' : null),
    },
    json: async () => spec.body,
    text: async () => (typeof spec.body === 'string' ? spec.body : JSON.stringify(spec.body ?? {})),
  } as unknown as Response;
}) as typeof fetch;

const tick = () => new Promise<void>((r) => setTimeout(r, 0));

async function flush() {
  await act(async () => {
    await tick();
    await tick();
  });
}

// The listings fetch sits behind a 250 ms debounce — let it fire first.
async function settle() {
  await act(async () => {
    await new Promise<void>((r) => setTimeout(r, 300));
  });
  await flush();
}

async function click(el: Element) {
  await act(async () => {
    el.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
    await tick();
    await tick();
  });
}

let container: HTMLDivElement;
let root: Root;

async function mount(element: ReactElement) {
  container = document.createElement('div');
  document.body.appendChild(container);
  root = createRoot(container);
  await act(async () => {
    root.render(element);
  });
  await settle();
}

beforeEach(() => {
  routes.clear();
  localStorage.clear();
  routes.set('/api/classifieds/categoriesGET', () => ({
    body: {
      items: [{ rkey: 'for-sale', label: 'For sale', requires_fee: false }],
      fee_mode: 'none',
    },
  }));
  routes.set('/api/subscriptionsGET', () => ({ body: [] }));
  routes.set('/api/feed/followsGET', () => ({ body: { follows: [] } }));
});

afterEach(() => {
  act(() => {
    root.unmount();
  });
  container.remove();
});

const listing = (over: Partial<ClassifiedListing> = {}): ClassifiedListing => ({
  uri: 'at://did:plc:alice/app.bsky.feed.post/1',
  author: 'alice',
  category: 'for-sale',
  intent: 'offer',
  title: 'Vintage camera',
  description: 'Works great',
  price: '50',
  currency: 'USD',
  status: 'active',
  source: 'bytescape',
  tags: ['camera'],
  labels: ['nudity'],
  nsfw: true,
  has_images: false,
  images: [],
  location_text: null,
  lat: null,
  lng: null,
  view_count: 0,
  created_at: '2026-11-30T12:00:00Z',
  expires_at: null,
  ...over,
});

describe('classifieds NSFW reveal (jsdom)', () => {
  it('blurs a marked card behind a reveal overlay until clicked', async () => {
    routes.set('/api/classifieds/listingsGET', () => ({ body: { items: [listing()] } }));
    await mount(<ExchangeScreen />);

    const overlay = container.querySelector('.nsfw-reveal');
    expect(overlay).toBeTruthy();
    expect(overlay!.textContent).toContain('NSFW');

    const wrapper = overlay!.nextElementSibling as HTMLElement;
    expect(wrapper.style.filter).toBe('blur(22px)');
    expect(wrapper.textContent).toContain('Vintage camera');

    await click(overlay!);
    expect(container.querySelector('.nsfw-reveal')).toBeNull();
    expect(wrapper.style.filter).toBe('none');
  });

  it('renders an unmarked card with no overlay and no blur', async () => {
    routes.set('/api/classifieds/listingsGET', () => ({
      body: { items: [listing({ nsfw: false, labels: [] })] },
    }));
    await mount(<ExchangeScreen />);

    expect(container.querySelector('.nsfw-reveal')).toBeNull();
    expect(container.textContent).toContain('Vintage camera');
    expect(container.querySelectorAll('[style*="blur"]')).toHaveLength(0);
  });

  it('clears the stale list row and explains when the server 403s the detail', async () => {
    routes.set('/api/classifieds/listingsGET', () => ({ body: { items: [listing()] } }));
    routes.set('/api/classifieds/listingGET', () => ({
      status: 403,
      body: { error: 'forbidden', message: 'NSFW listing hidden by your preference' },
    }));
    await mount(<ExchangeScreen />);

    const card = container.querySelector('.nsfw-reveal')!.closest('article')!;
    await click(card);

    expect(container.querySelector('.listing-detail-card')).toBeNull();
    expect(container.querySelector('.listing-notice')!.textContent).toBe(
      'This listing is hidden by your NSFW preference.',
    );
  });

  it('blurs the detail pane body for a marked listing until revealed', async () => {
    routes.set('/api/classifieds/listingsGET', () => ({ body: { items: [listing()] } }));
    routes.set('/api/classifieds/listingGET', () => ({ body: listing() }));
    await mount(<ExchangeScreen />);

    const card = container.querySelector('.nsfw-reveal')!.closest('article')!;
    await click(card);

    const detail = container.querySelector('.listing-detail-card') as HTMLElement;
    expect(detail).toBeTruthy();
    const overlay = detail.querySelector('.nsfw-reveal');
    expect(overlay).toBeTruthy();
    const body = detail.querySelector('.post-body') as HTMLElement;
    expect(body.style.filter).toBe('blur(22px)');

    await click(overlay!);
    expect(detail.querySelector('.nsfw-reveal')).toBeNull();
    expect(body.style.filter).toBe('none');
  });
});

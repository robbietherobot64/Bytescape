import { afterEach, describe, expect, it, vi } from 'vitest';

// Dynamic import of './api' is intentional (test-module-loading boundary,
// same as api.test.ts): each test needs a FRESH module state — static import
// would share the module-level session latches across tests and defeat the
// isolation that `vi.resetModules()` provides.

/** Fetch-mock harness (same shape as api.test.ts): records calls and serves
 *  scripted responses so the classifieds comment client can be asserted
 *  request-by-request. */
function installGlobals(
  tokens: Record<string, string>,
  response: (url: string) => { ok: boolean; status: number; body?: unknown },
) {
  const map = new Map(Object.entries(tokens));
  const calls: Array<{ url: string; init?: RequestInit }> = [];
  const fetchMock = async (input: string | URL | Request, init?: RequestInit) => {
    const url = String(input);
    calls.push({ url, init });
    const r = response(url);
    return {
      ok: r.ok,
      status: r.status,
      headers: { get: () => 'application/json' },
      json: async () => r.body ?? {},
      text: async () => JSON.stringify(r.body ?? {}),
    } as unknown as Response;
  };
  (globalThis as Record<string, unknown>).localStorage = {
    getItem: (k: string) => map.get(k) ?? null,
    setItem: (k: string, v: string) => void map.set(k, v),
    removeItem: (k: string) => void map.delete(k),
  };
  (globalThis as Record<string, unknown>).window = {
    location: { hostname: 'test.bytescape.social', href: '/app' },
  };
  (globalThis as Record<string, unknown>).fetch = fetchMock;
  return { calls };
}

describe('classifieds comment API client (listing threads are app-DB state)', () => {
  afterEach(() => {
    vi.resetModules();
  });

  it('posts the comment body to /api/classifieds/comments with auth', async () => {
    const { calls } = installGlobals({ bytescape_token: 'tok' }, () => ({
      ok: true,
      status: 200,
      body: {
        id: 'c1',
        author: 'alice',
        body: 'Is this still available?',
        created_at: '2026-11-19T12:00:00Z',
        mine: true,
      },
    }));
    const api = await import('./api');
    const created = await api.classifiedsApi.comment(
      'at://did:plc:x/com.bytescape.exchange.listing/1',
      'Is this still available?',
    );
    expect(created.id).toBe('c1');
    expect(created.mine).toBe(true);
    const call = calls.find((c) => c.url.includes('/api/classifieds/comments'));
    expect(call).toBeDefined();
    expect(call!.init?.method).toBe('POST');
    expect(JSON.parse(String(call!.init?.body))).toEqual({
      uri: 'at://did:plc:x/com.bytescape.exchange.listing/1',
      body: 'Is this still available?',
    });
    expect((call!.init?.headers as Record<string, string>).Authorization).toBe('Bearer tok');
  });

  it('deletes a comment via /api/classifieds/comments/delete', async () => {
    const { calls } = installGlobals({ bytescape_token: 'tok' }, () => ({
      ok: true,
      status: 200,
      body: { deleted: true, id: 'c1' },
    }));
    const api = await import('./api');
    const res = await api.classifiedsApi.deleteComment('c1');
    expect(res.deleted).toBe(true);
    const call = calls.find((c) => c.url.includes('/api/classifieds/comments/delete'));
    expect(call).toBeDefined();
    expect(call!.init?.method).toBe('POST');
    expect(JSON.parse(String(call!.init?.body))).toEqual({ id: 'c1' });
  });

  it('detail carries the comment thread and the honest total', async () => {
    const thread = {
      uri: 'at://did:plc:x/com.bytescape.exchange.listing/1',
      author: 'alice',
      title: 'Desk',
      comments: [
        { id: 'c1', author: 'bob', body: 'hi', created_at: '2026-11-19T12:00:00Z', mine: false },
      ],
      comments_count: 1,
    };
    installGlobals({}, (url) =>
      url.includes('/api/classifieds/listing')
        ? { ok: true, status: 200, body: thread }
        : { ok: true, status: 200, body: {} },
    );
    const api = await import('./api');
    const detail = await api.classifiedsApi.detail(
      'at://did:plc:x/com.bytescape.exchange.listing/1',
    );
    expect(detail.comments).toHaveLength(1);
    expect(detail.comments_count).toBe(1);
  });
});
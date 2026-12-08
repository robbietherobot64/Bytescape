// @vitest-environment jsdom
import { describe, expect, it, beforeEach, afterEach } from "vitest";
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import EventDetail from "../../../../packages/events-ui/src/EventDetail";
import type { EventItem } from "../../../../packages/events-ui/src/api";

// Regression suite for the reported bug: clicking an ActivityPub actor
// handle (e.g. @federation@chicago.askapunk.net) must open the actor's REAL
// profile URL — never a bsky.app/profile/<ap-url> guess. Deep-imports the
// events-ui source module directly (the package barrel pulls
// EventsLayout → map-ui → leaflet, which reads `document` at module load).
//
// Promise.withResolvers is unavailable at this tsconfig lib level (es2024
// needed), so the executor form is required here — as in the other DOM suites.

(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;

const AP_URL = "https://chicago.askapunk.net/u/federation";

type Spec = { status?: number; body?: unknown };
const routes = new Map<string, () => Spec | Promise<Spec>>();

globalThis.fetch = (async (input: RequestInfo | URL) => {
  const handler = routes.get(new URL(String(input), window.location.origin).pathname);
  const spec = handler ? await handler() : { status: 404, body: "no route" };
  const status = spec.status ?? 200;
  return {
    ok: status >= 200 && status < 300,
    status,
    headers: {
      get: (k: string) => (k.toLowerCase() === "content-type" ? "application/json" : null),
    },
    json: async () => spec.body,
    text: async () => (typeof spec.body === "string" ? spec.body : JSON.stringify(spec.body ?? {})),
  } as unknown as Response;
}) as typeof fetch;

function makeEvent(overrides: Partial<EventItem> = {}): EventItem {
  return {
    id: "at://did:plc:x/community.lexicon.calendar.event/abc",
    cid: "bafy",
    name: "Chicago Events",
    status: "upcoming",
    uris: [],
    author: {
      did: AP_URL,
      url: AP_URL,
      handle: "federation@chicago.askapunk.net",
    },
    is_upcoming: true,
    rsvp_counts: { going: 0, interested: 0, notgoing: 0 },
    likes_count: 0,
    replies_count: 0,
    ...overrides,
  };
}

let container: HTMLDivElement;
let root: Root;

// Test seam: stub the detail/comments routes, mount EventDetail, and flush
// the two fetch round-trips the component fires on mount.
async function renderDetail(event: EventItem) {
  routes.set("/api/events/detail", () => ({ body: event }));
  routes.set("/api/events/comments", () => ({ body: [] }));
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
  await act(async () => {
    root.render(
      createElement(EventDetail, {
        uri: "at://did:plc:x/community.lexicon.calendar.event/abc",
        viewer: null,
        onRequireSignIn: () => {},
        onBack: () => {},
        onMutated: () => {},
      }),
    );
    await new Promise<void>((r) => setTimeout(r, 0));
    await new Promise<void>((r) => setTimeout(r, 0));
  });
}

describe("EventDetail author link", () => {
  beforeEach(() => {
    routes.clear();
  });

  afterEach(async () => {
    if (root) {
      await act(async () => root.unmount());
      container.remove();
      root = undefined as unknown as Root;
      container = undefined as unknown as HTMLDivElement;
    }
  });

  it("links an AP actor's author.url verbatim, never bsky.app", async () => {
    await renderDetail(makeEvent());
    const anchor = container.querySelector(`a[href="${AP_URL}"]`);
    expect(anchor).not.toBeNull();
    expect(anchor!.textContent).toBe("federation@chicago.askapunk.net");
    expect(container.querySelector('a[href*="bsky.app"]')).toBeNull();
  });

  it("keeps the bsky.app/did fallback only when url is empty", async () => {
    await renderDetail(
      makeEvent({
        author: { did: "did:plc:x", url: "", handle: "x.example" },
      }),
    );
    const anchor = container.querySelector('a[href="https://bsky.app/profile/did:plc:x"]');
    expect(anchor).not.toBeNull();
  });
});

// @vitest-environment jsdom
import { describe, expect, it, beforeEach, afterEach, vi, type Mock } from "vitest";
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import App from "./App";

// Regression suite for the reported bug's app-level handler: a
// `bytescape:viewProfile` dispatch carrying an explicit `url` (AP actors
// carry their real actor profile URL) must open it verbatim; only when no
// url was provided does the https://domain/@user derivation run.
//
// Promise.withResolvers is unavailable at this tsconfig lib level (es2024
// needed), so the executor form is required here — as in the other DOM suites.

(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;

// Fetch stub (commentBar.dom.test.tsx pattern): every unknown route 404s.
// LandingPage fetches nothing; App's mount-time notification poll catches
// its own errors.
globalThis.fetch = (async () => {
  return {
    ok: false,
    status: 404,
    headers: {
      get: (k: string) => (k.toLowerCase() === "content-type" ? "application/json" : null),
    },
    json: async () => ({ error: "no route" }),
    text: async () => "{}",
  } as unknown as Response;
}) as typeof fetch;

describe("App viewProfile handler", () => {
  let container: HTMLDivElement;
  let root: Root;

  beforeEach(async () => {
    window.history.replaceState({}, "", "/");
    localStorage.clear();
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => {
      root.render(createElement(App));
      // Drain mount effects + the notification poll's fetch promise.
      await new Promise<void>((r) => setTimeout(r, 0));
      await new Promise<void>((r) => setTimeout(r, 0));
    });
  });

  afterEach(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.restoreAllMocks();
  });

  it("prefers the payload's explicit url verbatim (AP actor profile)", () => {
    const open = vi.spyOn(window, "open").mockReturnValue(null);
    window.dispatchEvent(
      new CustomEvent("bytescape:viewProfile", {
        detail: {
          handle: "federation@chicago.askapunk.net",
          url: "https://chicago.askapunk.net/u/federation",
        },
      }),
    );
    expect(open).toHaveBeenCalledWith("https://chicago.askapunk.net/u/federation", "_blank");
  });

  it("falls back to https://domain/@user derivation when no url is given", () => {
    const open = vi.spyOn(window, "open").mockReturnValue(null);
    window.dispatchEvent(
      new CustomEvent("bytescape:viewProfile", {
        detail: { handle: "@federation@chicago.askapunk.net" },
      }),
    );
    expect(open).toHaveBeenCalledWith("https://chicago.askapunk.net/@federation", "_blank");
  });
});

// Landing gate vs the skin-comparison param: ?theme alone must NOT trip the
// gate (landing stays up, skinned); every other query still goes to auth.
// Assertions are presence/absence of .lp / .lp-skin-* only — no knowledge of
// LoginFlow markup.
describe("landing gate (?theme param)", () => {
  let container: HTMLDivElement;
  let root: Root;

  const mountAt = async (url: string) => {
    window.history.replaceState({}, "", url);
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => {
      root.render(createElement(App));
      // Drain mount effects + the notification poll's fetch promise.
      await new Promise<void>((r) => setTimeout(r, 0));
      await new Promise<void>((r) => setTimeout(r, 0));
    });
  };

  beforeEach(() => {
    localStorage.clear();
    // jsdom ships no matchMedia; LandingPage's reduced-motion guard needs it
    // as soon as the myspace skin mounts.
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
  });

  afterEach(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.restoreAllMocks();
  });

  it("renders the landing, xp-skinned, for /?theme=xp", async () => {
    await mountAt("/?theme=xp");
    expect(container.querySelector(".lp-skin-xp")).not.toBeNull();
    expect(document.documentElement.classList.contains("lp-skin-xp")).toBe(true);
  });

  it("renders the landing, myspace-skinned, for /?theme=myspace", async () => {
    await mountAt("/?theme=myspace");
    expect(container.querySelector(".lp-skin-myspace")).not.toBeNull();
  });

  it("renders the default landing for a bare /, with no skin class", async () => {
    await mountAt("/");
    expect(container.querySelector(".lp")).not.toBeNull();
    expect(container.querySelector(".lp-skin-xp")).toBeNull();
    expect(container.querySelector(".lp-skin-myspace")).toBeNull();
  });

  it("ignores an unknown theme value for the skin, keeps the landing", async () => {
    await mountAt("/?theme=gibberish");
    expect(container.querySelector(".lp")).not.toBeNull();
    expect(container.querySelector(".lp-skin-xp")).toBeNull();
    expect(container.querySelector(".lp-skin-myspace")).toBeNull();
  });

  it("still trips the gate for a non-theme query (?join)", async () => {
    await mountAt("/?join");
    expect(container.querySelector(".lp")).toBeNull();
  });

  it("switches skins in place without tripping the gate", async () => {
    await mountAt("/");
    const myspaceBtn = [...container.querySelectorAll<HTMLButtonElement>(".lp-skinswitch-btn")]
      .find((b) => b.textContent?.includes("myspace"));
    expect(myspaceBtn).toBeDefined();
    await act(async () => {
      myspaceBtn!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    });
    expect(window.location.search).toBe("?theme=myspace");
    expect(container.querySelector(".lp-skin-myspace")).not.toBeNull();
    expect(container.querySelector(".lp")).not.toBeNull();
  });
});

// Regression: owner-reported "GET /api/notifications -> 401 while logging
// in". The mount-time events-notification poll must not hit the authenticated
// endpoint before a session exists (no bytescape_token ⇒ phase 'login'/'app'
// never mounts ⇒ zero notification fetches — the 401 came from api() calling
// it while unauthenticated). With a token present (phase 'app') the poll still
// runs — SidebarNav's badge depends on it — so behavior is preserved.
describe("notifications poll auth gating", () => {
  /** Test seam: the fetch spy's callable contract (mock call recording comes
   * from vitest's Mock wrapper around it). */
  type FetchLike = (url: string, init?: RequestInit) => Promise<Response>;
  let container: HTMLDivElement;
  let root: Root;
  let fetchMock: Mock<FetchLike>;

  const mountApp = async () => {
    window.history.replaceState({}, "", "/app");
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => {
      root.render(createElement(App));
      // Drain mount effects + the notification poll's fetch promise.
      await new Promise<void>((r) => setTimeout(r, 0));
      await new Promise<void>((r) => setTimeout(r, 0));
    });
  };

  beforeEach(() => {
    localStorage.clear();
    fetchMock = vi.fn<FetchLike>(async () => new Response('{"error":"no route"}', {
      status: 404,
      headers: { "content-type": "application/json" },
    }));
    globalThis.fetch = fetchMock as unknown as typeof fetch;
    // jsdom ships no matchMedia; app-shell components may probe it.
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
    // jsdom ships no IntersectionObserver; FeedLayout's sentinel creates one
    // as soon as the feed mounts (token-present test reaches the shell).
    class IOStub {
      observe() {}
      unobserve() {}
      disconnect() {}
      takeRecords() { return []; }
    }
    (globalThis as Record<string, unknown>).IntersectionObserver = IOStub;
  });

  afterEach(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.restoreAllMocks();
  });

  it("does not call /api/notifications without a session token", async () => {
    await mountApp();
    let notificationCalls = 0;
    for (const call of fetchMock.mock.calls) {
      if (String(call[0]).includes("/api/notifications")) notificationCalls += 1;
    }
    expect(notificationCalls).toBe(0);
  });

  it("still polls /api/notifications when a session token is present", async () => {
    localStorage.setItem("bytescape_token", "test-token");
    await mountApp();
    let notificationCalls = 0;
    for (const call of fetchMock.mock.calls) {
      if (String(call[0]).includes("/api/notifications")) notificationCalls += 1;
    }
    expect(notificationCalls).toBeGreaterThan(0);
  });
});

// More sheet (☰ hamburger) — "Report issue" entry (board item 2026-11-30).
// Mounts the authenticated app shell so MobileNav renders, opens the sheet
// from the bar's More button, and asserts the intake link is the LAST entry:
// external bug-report form, new tab, noreferrer+noopener so app state survives.
describe("mobile More sheet — Report issue", () => {
  let container: HTMLDivElement;
  let root: Root;

  const mountApp = async () => {
    window.history.replaceState({}, "", "/app");
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => {
      root.render(createElement(App));
      // Drain mount effects + the notification poll's fetch promise.
      await new Promise<void>((r) => setTimeout(r, 0));
      await new Promise<void>((r) => setTimeout(r, 0));
    });
  };

  beforeEach(() => {
    localStorage.clear();
    // Authenticated shell: token present ⇒ phase 'app' (never the landing).
    localStorage.setItem("bytescape_token", "test-token");
    // jsdom ships no matchMedia; app-shell components may probe it.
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
    // jsdom ships no IntersectionObserver; FeedLayout's infinite-scroll
    // sentinel creates one as soon as the feed mounts.
    class IOStub {
      observe() {}
      unobserve() {}
      disconnect() {}
      takeRecords() { return []; }
    }
    (globalThis as Record<string, unknown>).IntersectionObserver = IOStub;
  });

  afterEach(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.restoreAllMocks();
  });

  it("opens the sheet from the bar's More button and lists Report issue last", async () => {
    await mountApp();

    const moreBtn = [...container.querySelectorAll<HTMLButtonElement>(".mobile-nav-item")]
      .find((b) => b.textContent?.includes("More"));
    expect(moreBtn).toBeDefined();
    await act(async () => {
      moreBtn!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    });

    const sheet = container.querySelector(".mobile-more-sheet");
    expect(sheet).not.toBeNull();

    const items = [...sheet!.querySelectorAll<HTMLElement>(".mobile-more-item")];
    const last = items[items.length - 1];
    expect(last?.textContent ?? "").toContain("Report issue");
    // Nav entries keep their order ahead of the extras + report entry.
    expect(items.map((el) => (el.textContent ?? "").trim())).toEqual([
      "Groups",
      "Events",
      "Classifieds",
      "Vault",
      "Import",
      "Account",
      "Settings",
      "⭐ Interests",
      "🔁 Switch accounts",
      "🚪 Logout",
      "🐞 Report issue",
    ]);
  });

  it("Report issue links to the internal /report page", async () => {
    await mountApp();

    const moreBtn = [...container.querySelectorAll<HTMLButtonElement>(".mobile-nav-item")]
      .find((b) => b.textContent?.includes("More"));
    await act(async () => {
      moreBtn!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    });

    const link = container.querySelector<HTMLAnchorElement>('.mobile-more-sheet a.mobile-more-item');
    expect(link).not.toBeNull();
    expect(link!.getAttribute("href")).toBe("/report");
    expect(link!.getAttribute("target")).toBeNull();
  });
});

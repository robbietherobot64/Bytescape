// @vitest-environment jsdom
import { describe, expect, it, beforeEach, afterEach, vi } from "vitest";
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

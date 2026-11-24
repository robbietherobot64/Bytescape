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

// Vitest setup: Node ≥22 started leaving jsdom's localStorage unavailable
// unless --localstorage-file is provided ("ExperimentalWarning: localStorage
// is not available"). api() reads the token from localStorage on every call,
// so without a shim every jsdom suite fails before issuing a single fetch.
// Only installs when the environment genuinely lacks storage.

if (typeof globalThis.localStorage === 'undefined') {
  const mem = new Map<string, string>();
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true,
    writable: true,
    value: {
      getItem: (k: string) => (mem.has(k) ? mem.get(k)! : null),
      setItem: (k: string, v: string) => {
        mem.set(k, String(v));
      },
      removeItem: (k: string) => {
        mem.delete(k);
      },
      clear: () => {
        mem.clear();
      },
      key: (i: number) => [...mem.keys()][i] ?? null,
      get length() {
        return mem.size;
      },
    },
  });
}

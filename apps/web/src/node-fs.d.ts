// Minimal ambient typings for node:fs — @types/node is not a dependency of
// this package (Vite-only browser project), but a Vitest test reads fixture
// sources from disk under Node.
declare module 'node:fs' {
  export function readFileSync(path: string | URL, encoding: 'utf8'): string;
}

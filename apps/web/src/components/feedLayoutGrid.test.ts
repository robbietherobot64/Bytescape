// Regression suite for the desktop Feed column swap (owner rider 2026-11-25,
// root-caused in cae4e81 "mobile nav reorder, compose FAB, sources edge
// drawer"). That commit added `.sources-edge-toggle` as an IN-FLOW grid child
// of `.feed-layout` placed BEFORE `.feed-main`, but only styled it inside the
// `@media (max-width: 900px)` block — with no base `display: none` the button
// took grid slot 1 (col 1, 600px) on desktop, pushing `.feed-main` into col 2
// (the 300px right/sources column) and `.sources-column` onto row 2 col 1
// (lower-middle). This suite pins the contract from both sides: styles.css
// must hide the toggle at base and re-show it only at mobile widths, and
// FeedLayout's render must keep the grid-child order [backdrop, edge toggle,
// feed-main, sources-column].
import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';

const css = readFileSync(new URL('../styles.css', import.meta.url), 'utf8').replace(
  /\/\*[\s\S]*?\*\//g,
  '',
);
const feedLayoutSource = readFileSync(
  new URL('./FeedLayout.tsx', import.meta.url),
  'utf8',
);

type Rule = { selector: string; decls: string; media: string[] };

function* parseRules(chunk: string, media: string[]): Generator<Rule> {
  let buf = '';
  for (let i = 0; i < chunk.length; ) {
    const m = /^@media[^{]+\{/.exec(chunk.slice(i));
    if (!m) {
      buf += chunk[i];
      i += 1;
      continue;
    }
    yield* emitRules(buf, media);
    buf = '';
    let depth = 1;
    let j = i + m[0].length;
    while (j < chunk.length && depth > 0) {
      if (chunk[j] === '{') depth += 1;
      else if (chunk[j] === '}') depth -= 1;
      j += 1;
    }
    yield* parseRules(chunk.slice(i + m[0].length, j - 1), [...media, m[0].slice(0, -1).trim()]);
    i = j;
  }
  yield* emitRules(buf, media);
}

function* emitRules(buf: string, media: string[]): Generator<Rule> {
  let i = 0;
  while (i < buf.length) {
    const open = buf.indexOf('{', i);
    if (open === -1) break;
    const selector = buf.slice(i, open).trim();
    let depth = 1;
    let j = open + 1;
    while (j < buf.length && depth > 0) {
      if (buf[j] === '{') depth += 1;
      else if (buf[j] === '}') depth -= 1;
      j += 1;
    }
    if (!selector.startsWith('@')) {
      yield { selector, decls: buf.slice(open + 1, j - 1), media };
    }
    i = j;
  }
}

const rules = [...parseRules(css, [])];
const selectorsOf = (rule: Rule) => rule.selector.split(',').map(s => s.trim());
const isDisplayNone = (decls: string) => /(?:^|[;{])\s*display\s*:\s*none/.test(decls);

const edgeToggleRules = rules.filter(r => selectorsOf(r).includes('.sources-edge-toggle'));
const baseEdgeToggle = edgeToggleRules.filter(r => r.media.length === 0);
const mobileEdgeToggle = edgeToggleRules.filter(r =>
  r.media.some(m => /max-width:\s*900px/.test(m)),
);
const baseBackdrop = rules.filter(
  r => r.media.length === 0 && selectorsOf(r).includes('.sources-open-backdrop'),
);

describe('desktop Feed grid column order (rider regression)', () => {
  it('hides the sources edge toggle at base so it cannot take a desktop grid slot', () => {
    expect(baseEdgeToggle.length).toBeGreaterThan(0);
    expect(baseEdgeToggle.some(r => isDisplayNone(r.decls))).toBe(true);
  });

  it('hides the sources backdrop at base (fixed-position sibling, still no slot shift)', () => {
    expect(baseBackdrop.some(r => isDisplayNone(r.decls))).toBe(true);
  });

  it('re-shows the edge toggle only inside the <=900px mobile block, never hides it there', () => {
    expect(mobileEdgeToggle.length).toBeGreaterThan(0);
    expect(mobileEdgeToggle.some(r => /(?:^|[;{])\s*display\s*:\s*flex/.test(r.decls))).toBe(true);
    expect(mobileEdgeToggle.some(r => isDisplayNone(r.decls))).toBe(false);
  });

  it('keeps the base two-column contract: feed (minmax 600px) left, sources (300px) right', () => {
    const grid = rules.find(
      r =>
        r.media.length === 0 &&
        selectorsOf(r).includes('.feed-layout') &&
        /grid-template-columns/.test(r.decls),
    );
    expect(grid).toBeDefined();
    expect(grid!.decls).toMatch(/grid-template-columns:\s*minmax\(\s*0\s*,\s*600px\s*\)\s*300px/);
  });

  it('keeps FeedLayout grid children ordered backdrop -> edge toggle -> feed-main -> sources-column', () => {
    const backdropIdx = feedLayoutSource.indexOf('className="sources-open-backdrop"');
    const edgeIdx = feedLayoutSource.indexOf('className="sources-edge-toggle"');
    const feedIdx = feedLayoutSource.indexOf('className="feed-main"');
    const sourcesIdx = feedLayoutSource.indexOf('className="sources-column"');
    expect(backdropIdx).toBeGreaterThan(-1);
    expect(edgeIdx).toBeGreaterThan(backdropIdx);
    expect(feedIdx).toBeGreaterThan(edgeIdx);
    expect(sourcesIdx).toBeGreaterThan(feedIdx);
  });
});

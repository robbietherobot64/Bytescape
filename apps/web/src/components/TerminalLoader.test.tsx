import { describe, expect, it } from 'vitest';
import { buildLines } from './TerminalLoader';

// Terminal loader copy (owner issue #92 round 2): the lines must name the
// REAL stages of the in-flight request — saved interests read from
// /api/profile/me, the seed/page fetch against /api/feed/combined, dedup —
// never the old generic jargon. buildLines is pure, so it is tested directly
// (the rendered component reveals lines over time and static markup shows
// only the first one).

const JARGON = [
  'resolving atproto handles',
  'hydrating pds index',
  'merging firehose deltas',
  'reconciling graph follows',
  'querying appview cursor',
  'normalizing provenance tags',
  'deduplicating record cids',
];

describe('TerminalLoader real load copy (owner issue #92 round 2)', () => {
  it('seed phase lines follow the real initial pipeline', () => {
    const texts = buildLines(['tech', 'art'], 'seed').map(l => l.text);
    expect(texts).toContain('GET /api/profile/me :: saved interests');
    expect(texts).toContain('interest: tech');
    expect(texts).toContain('interest: art');
    expect(texts).toContain('GET /api/feed/combined?phase=seed');
    expect(texts).toContain('fetching from followed networks + interest sources');
    expect(texts).toContain('deduplicating into ranked feed');
    for (const j of JARGON) expect(texts).not.toContain(j);
  });

  it('page phase lines describe the cursor page fetch, not the seed fetch', () => {
    const texts = buildLines(['tech'], 'page').map(l => l.text);
    expect(texts).toContain('GET /api/feed/combined?cursor=next-page');
    expect(texts).toContain('deduplicating page into feed');
    expect(texts).toContain('interest: tech');
    expect(texts.some(t => t.includes('phase=seed'))).toBe(false);
    for (const j of JARGON) expect(texts).not.toContain(j);
  });

  it('omits the interests section when no interests are saved', () => {
    for (const phase of ['seed', 'page'] as const) {
      const texts = buildLines([], phase).map(l => l.text);
      expect(texts.some(t => t.includes('profile/me'))).toBe(false);
      expect(texts.some(t => t.startsWith('interest:'))).toBe(false);
      // The pipeline still shows: something is loading either way.
      expect(texts.length).toBeGreaterThan(1);
    }
  });
});

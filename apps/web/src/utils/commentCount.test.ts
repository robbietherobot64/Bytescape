import { describe, expect, it } from 'vitest';
import { commentCountLabel } from './commentCount';

describe('commentCountLabel', () => {
  it('shows the loaded thread size once the thread has loaded', () => {
    // Owner bug: replies_count said 0 while 11 comments rendered below.
    expect(commentCountLabel(11, 0)).toBe(11);
    expect(commentCountLabel(22, 22)).toBe(22);
    expect(commentCountLabel(3, 99)).toBe(3);
  });

  it('keeps replies_count as the pre-load placeholder', () => {
    expect(commentCountLabel(null, 5)).toBe(5);
    expect(commentCountLabel(undefined, 0)).toBe(0);
    expect(commentCountLabel(null, null)).toBe(0);
    expect(commentCountLabel(null, undefined)).toBe(0);
  });

  it('never shows fewer than the loaded count', () => {
    for (const loaded of [0, 1, 11, 40]) {
      for (const replies of [null, undefined, 0, 7, 999]) {
        expect(commentCountLabel(loaded, replies)).toBeGreaterThanOrEqual(loaded);
      }
    }
  });

  it('an empty loaded thread is the real count, not the stale feed value', () => {
    expect(commentCountLabel(0, 3)).toBe(0);
  });
});
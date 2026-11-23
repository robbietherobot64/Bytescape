import { describe, expect, it } from 'vitest';
import { authorNameSlot } from './authorName';

describe('authorNameSlot', () => {
  it('suppresses when display is absent or empty', () => {
    expect(authorNameSlot(null, 'remy@lemmy.world')).toBeNull();
    expect(authorNameSlot(undefined, 'remy@lemmy.world')).toBeNull();
    expect(authorNameSlot('', 'remy@lemmy.world')).toBeNull();
    expect(authorNameSlot('   ', 'remy@lemmy.world')).toBeNull();
  });

  it('suppresses when display equals the handle exactly', () => {
    expect(authorNameSlot('remy@lemmy.world', 'remy@lemmy.world')).toBeNull();
  });

  it('suppresses when equal ignoring a single leading @ on either side', () => {
    expect(authorNameSlot('@remy@lemmy.world', 'remy@lemmy.world')).toBeNull();
    expect(authorNameSlot('remy@lemmy.world', '@remy@lemmy.world')).toBeNull();
    expect(authorNameSlot('@remy@lemmy.world', '@remy@lemmy.world')).toBeNull();
    expect(authorNameSlot('@alice@x', 'alice@x')).toBeNull();
  });

  it('keeps a real display name distinct from the handle', () => {
    expect(authorNameSlot('Alice', '@alice@x')).toBe('Alice');
    expect(authorNameSlot('Alice', 'alice@x')).toBe('Alice');
    expect(authorNameSlot('Alice Doe', 'alice@x')).toBe('Alice Doe');
  });

  it('only strips one leading @ (no fuzzy matching)', () => {
    expect(authorNameSlot('@@remy@lemmy.world', 'remy@lemmy.world')).toBe('@@remy@lemmy.world');
    // Case-sensitive exact match: differing case is a distinct name.
    expect(authorNameSlot('Remy', 'remy@x')).toBe('Remy');
  });
});

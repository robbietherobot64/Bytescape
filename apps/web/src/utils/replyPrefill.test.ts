import { describe, expect, it } from 'vitest';
import { replyPrefillText } from './replyPrefill';

// Reply prefill replaces the "Replying to a comment" chip: a fresh reply open
// seeds the composer with `@handle ` (trailing space) so the mention is
// immediately editable.
describe('replyPrefillText', () => {
  it('prefills @handle with a trailing space on a fresh open', () => {
    expect(replyPrefillText('@theirhandle', '', true)).toBe('@theirhandle ');
  });

  it('adds the @ prefix when the stored handle has none', () => {
    expect(replyPrefillText('theirhandle', '', true)).toBe('@theirhandle ');
  });

  it('never doubles an existing @ prefix', () => {
    expect(replyPrefillText('@theirhandle', '', true)).toBe('@theirhandle ');
    expect(replyPrefillText('  @theirhandle  ', '', true)).toBe('@theirhandle ');
  });

  it('falls back to no prefill when the handle is missing or blank', () => {
    expect(replyPrefillText(null, '', true)).toBeNull();
    expect(replyPrefillText(undefined, '', true)).toBeNull();
    expect(replyPrefillText('', '', true)).toBeNull();
    expect(replyPrefillText('   ', '', true)).toBeNull();
  });

  it('never clobbers composer text the user already typed', () => {
    expect(replyPrefillText('@theirhandle', 'half-written reply', true)).toBeNull();
  });

  it('prefills nothing when a reply target is already active', () => {
    expect(replyPrefillText('@theirhandle', '', false)).toBeNull();
  });
});

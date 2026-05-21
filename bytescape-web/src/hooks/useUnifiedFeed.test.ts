import { describe, expect, it } from 'vitest';
import type { FeedEntry } from '../types';
import {
  buildFeedQueryKey,
  capNewestFirstEntries,
  hasExplicitTagOptIn,
  isLikelyExplicitEntry,
} from './useUnifiedFeed';

describe('useUnifiedFeed helpers', () => {
  const makeEntry = (overrides: Partial<FeedEntry>): FeedEntry => ({
    id: 'entry',
    timestamp: Date.now(),
    content: '',
    source: 'bluesky',
    media_urls: [],
    media_thumbnails: [],
    audiences: ['Local'],
    share_history: [],
    ...overrides,
  });

  it('builds distinct query keys per media lens while normalizing chip order', () => {
    const base = {
      tab: 'all' as const,
      sourceFilter: '__all__',
      selectedFeedUris: ['feed:b', 'feed:a'],
      selectedHashtagsFilter: ['rust', 'tauri'],
      mediaFilter: 'all' as const,
    };

    const keyA = buildFeedQueryKey(base);
    const keyB = buildFeedQueryKey({
      ...base,
      selectedFeedUris: ['feed:a', 'feed:b'],
      selectedHashtagsFilter: ['tauri', 'rust'],
    });
    const videoKey = buildFeedQueryKey({ ...base, mediaFilter: 'video' });

    expect(keyA).toBe(keyB);
    expect(videoKey).not.toBe(keyA);
  });

  it('caps entries in newest-first order by trimming oldest tail rows', () => {
    const entries = [5, 4, 3, 2, 1].map((id) => ({ id: String(id) } as FeedEntry));

    const capped = capNewestFirstEntries(entries, 3);

    expect(capped.map((e) => e.id)).toEqual(['5', '4', '3']);
  });

  it('flags likely explicit content from known adult markers', () => {
    const explicit = makeEntry({
      id: 'adult',
      content: 'Check this out on pornhub right now',
    });

    const safe = makeEntry({
      id: 'safe',
      content: 'release notes for bytescape',
      media_urls: ['https://example.com/demo.mp4'],
    });

    expect(isLikelyExplicitEntry(explicit)).toBe(true);
    expect(isLikelyExplicitEntry(safe)).toBe(false);
  });

  it('only enables explicit content when explicitly opted into adult tags', () => {
    expect(hasExplicitTagOptIn(['nsfw'])).toBe(true);
    expect(hasExplicitTagOptIn(['rust', 'tauri'])).toBe(false);
  });
});

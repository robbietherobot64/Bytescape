import { describe, expect, it } from 'vitest';
import type { FeedPost, StoryGroup, StoryItem } from '../../utils/api';
import { buildRailRings, isKnownNonVertical, storyPositionForPost, truncateToLines, videoPostToStoryItem, videoPostsToStoryGroups } from './storyItems';

function videoPost(id: string, handle: string, name?: string): FeedPost {
  return {
    id,
    source: handle.includes('.') ? 'bluesky' : 'lemmy',
    author: { handle, display_name: name, avatar: undefined },
    content: 'caption',
    content_type: 'video',
    media: [
      {
        url: `https://cdn.example/${id}.mp4`,
        mime_type: 'video/mp4',
        thumbnail_url: `https://cdn.example/${id}.jpg`,
        alt_text: '',
      },
    ],
    embeds: [],
    likes_count: 3,
    shares_count: 1,
    replies_count: 2,
    created_at: '2026-11-18T10:00:00Z',
  };
}

describe('videoPostToStoryItem', () => {
  it('carries direct-URL media and the backing post', () => {
    const p = videoPost('at://did:plc:a/app.bsky.feed.post/1', 'alice.bsky.social');
    const it = videoPostToStoryItem(p);
    expect(it.kind).toBe('video');
    expect(it.uri).toBe(p.id);
    expect(it.can_react).toBe(false);
    expect(it.can_reply).toBe(false);
    expect(it.media?.[0]).toMatchObject({ type: 'video', cid: '', url: 'https://cdn.example/at://did:plc:a/app.bsky.feed.post/1.mp4' });
    expect(it.post).toBe(p);
  });

  it('carries pixel dims when the post has them, null when absent (GH-12)', () => {
    const p = videoPost('p-dims', 'alice.bsky.social');
    p.media[0].width = 1080;
    p.media[0].height = 1920;
    const withDims = videoPostToStoryItem(p);
    expect(withDims.media?.[0].width).toBe(1080);
    expect(withDims.media?.[0].height).toBe(1920);

    const without = videoPostToStoryItem(videoPost('p-nodims', 'alice.bsky.social'));
    expect(without.media?.[0].width).toBeNull();
    expect(without.media?.[0].height).toBeNull();
  });
});

describe('isKnownNonVertical (GH-12 vertical-only rule)', () => {
  it('portrait is vertical — kept', () => {
    expect(isKnownNonVertical(1080, 1920)).toBe(false);
  });

  it('landscape and square are known-non-vertical — rejected', () => {
    expect(isKnownNonVertical(1920, 1080)).toBe(true);
    expect(isKnownNonVertical(1080, 1080)).toBe(true);
  });

  it('unmeasured media is NOT known-non-vertical (playback measures it)', () => {
    expect(isKnownNonVertical(null, null)).toBe(false);
    expect(isKnownNonVertical(undefined, undefined)).toBe(false);
    expect(isKnownNonVertical(0, 0)).toBe(false);
    expect(isKnownNonVertical(1080, null)).toBe(false);
  });
});

describe('videoPostsToStoryGroups', () => {
  it('groups by author in first-appearance order and keeps item order', () => {
    const posts = [
      videoPost('p1', 'alice.bsky.social', 'Alice'),
      videoPost('p2', 'bob.bsky.social', 'Bob'),
      videoPost('p3', 'alice.bsky.social'),
      videoPost('p4', 'carol.bsky.social', 'Carol'),
    ];
    const groups = videoPostsToStoryGroups(posts);
    expect(groups.map((g) => g.author.handle)).toEqual([
      'alice.bsky.social',
      'bob.bsky.social',
      'carol.bsky.social',
    ]);
    expect(groups[0].items.map((i) => i.uri)).toEqual(['p1', 'p3']);
  });
});

describe('storyPositionForPost', () => {
  it('maps a ring click to its author group and item index', () => {
    const groups = videoPostsToStoryGroups([
      videoPost('p1', 'alice.bsky.social'),
      videoPost('p2', 'bob.bsky.social'),
      videoPost('p3', 'alice.bsky.social'),
    ]);
    expect(storyPositionForPost(groups, 'p3')).toEqual({ group: 0, item: 1 });
    expect(storyPositionForPost(groups, 'p2')).toEqual({ group: 1, item: 0 });
    expect(storyPositionForPost(groups, 'missing')).toBeNull();
  });
});

describe('buildRailRings', () => {
  const storyGroup = (did: string, seen: boolean, uris: string[]): StoryGroup => ({
    author: { did, handle: `${did}.bsky.social`, display_name: null, avatar: null },
    seen,
    items: uris.map((uri) => ({ kind: 'story', uri }) as StoryItem),
  });

  it('keeps unseen rings at the front and moves seen rings to the end, stable', () => {
    const rings = buildRailRings(
      [storyGroup('a', false, ['s1']), storyGroup('b', true, ['s2'])],
      0,
      [videoPost('p1', 'x.bsky.social'), videoPost('p2', 'y.bsky.social')],
      new Set(['p1']),
    );
    expect(rings.map((r) => r.key)).toEqual(['s:a', 'v:p2', 's:b', 'v:p1']);
    expect(rings.filter((r) => r.seen).map((r) => r.key)).toEqual(['s:b', 'v:p1']);
  });

  it('marks a story ring seen only when all its items are seen', () => {
    const rings = buildRailRings(
      [storyGroup('a', false, ['s1', 's2'])],
      0,
      [],
      new Set(['s1']),
    );
    expect(rings[0].seen).toBe(false);
    const rings2 = buildRailRings(
      [storyGroup('a', false, ['s1', 's2'])],
      0,
      [],
      new Set(['s1', 's2']),
    );
    expect(rings2[0].seen).toBe(true);
  });

  it('offsets group indexes so ring clicks land on the right viewer group', () => {
    const rings = buildRailRings(
      [storyGroup('a', false, ['s1']), storyGroup('b', false, ['s2'])],
      2,
      [],
      new Set(),
    );
    expect(rings.map((r) => (r.kind === 'story' ? r.groupIndex : -1))).toEqual([2, 3]);
  });
});

describe('truncateToLines (inline "more" continuation)', () => {
  // Fit contracts here are character budgets over `slice + suffix` ('… more'
  // is 6 chars); the predicate names carry the arithmetic the assertions pin
  // down, so the magic constants stay readable at each call site.
  const SUFFIX_LEN = '… more'.length;
  const neverFits = () => false;
  const fits100 = (s: string) => s.length <= 100;
  const fits12 = (s: string) => s.length <= 12;
  const fits14 = (s: string) => s.length <= 14;
  const fits10 = (s: string) => s.length <= 10;
  const fits20 = (s: string) => s.length <= 20;

  it('returns null when the full text fits — no affordance needed', () => {
    expect(truncateToLines('short and sweet', fits100)).toBeNull();
  });

  it('returns null for empty text', () => {
    expect(truncateToLines('', neverFits)).toBeNull();
  });

  it('cuts at the largest prefix where the suffix still fits', () => {
    // Budget 12 chars for prefix + suffix → prefix of 6 raw chars; the full
    // 20-char text exceeds the budget so truncation engages at all.
    const out = truncateToLines('abcdefghijklmnopqrst', fits12);
    expect(out).toBe('abcdef'); // no whitespace to trim to
    expect(out!.length + SUFFIX_LEN).toBe(12);
  });

  it('trims a trailing partial word before the ellipsis', () => {
    // Budget 14 → raw prefix 8 = 'hello wo'; word-trim → 'hello'.
    const out = truncateToLines('hello wonderful world', fits14);
    expect(out).toBe('hello');
  });

  it('keeps the raw cut when the whole prefix is one unbreakable word', () => {
    const out = truncateToLines('supercalifragilistic', fits10);
    expect(out).toBe('supe'); // 4-char prefix budget = 10 − 6
  });

  it('is exact at the boundary: one more char would overflow', () => {
    const out = truncateToLines('a b c d e f g h i j k l m n o p q r s t u', fits20);
    expect(out).not.toBeNull();
    expect(fits20(out + '… more')).toBe(true);
    // Continuing the original text past the cut must overflow the budget.
    expect(fits20(out + ' x… more')).toBe(false);
  });
});

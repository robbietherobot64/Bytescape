import { describe, expect, it } from 'vitest';
import type { FeedPost } from '../../utils/api';
import { storyPositionForPost, videoPostToStoryItem, videoPostsToStoryGroups } from './storyItems';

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

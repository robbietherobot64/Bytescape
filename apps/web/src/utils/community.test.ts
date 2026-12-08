import { describe, expect, it } from 'vitest';
import type { FeedPost, GroupRef } from './api';
import { communityContext } from './community';

function post(fields: Partial<FeedPost>): FeedPost {
  return {
    id: 'p',
    source: 'lemmy',
    content: '',
    author: { handle: 'a@b' },
    ...fields,
  } as FeedPost;
}

const group: GroupRef = {
  actor_id: 'https://lemmy.world/c/news',
  name: 'news',
  instance: 'lemmy.world',
  kind: 'lemmy',
  nsfw: false,
};

describe('communityContext', () => {
  it('uses the group ref when present', () => {
    const c = communityContext(post({ content: 'Title\nmeta', group }), null);
    expect(c).toEqual({
      label: 'c/news@lemmy.world',
      actorId: 'https://lemmy.world/c/news',
      name: 'news@lemmy.world',
    });
  });

  it('falls back to the c/… meta line when there is no group ref', () => {
    const c = communityContext(
      post({ content: 'Some title\nc/asklemmy@lemmy.ml\nbody text' }),
      null,
    );
    expect(c?.label).toBe('c/asklemmy@lemmy.ml');
    expect(c?.name).toBe('asklemmy@lemmy.ml');
  });

  it('derives the actor id from thread_id when it carries one', () => {
    const c = communityContext(
      post({
        content: 'Title\nc/foo@bar.example',
        thread_id: 'lemmy|https://x/post/1|title|https://bar.example/c/foo',
      }),
      null,
    );
    expect(c?.actorId).toBe('https://bar.example/c/foo');
  });

  it('falls back to the instance base of the post URL for the actor id', () => {
    const c = communityContext(
      post({
        content: 'Title\nc/foo@bar.example',
        url: 'https://bar.example/post/42',
      }),
      null,
    );
    expect(c?.actorId).toBe('https://bar.example/c/foo@bar.example');
  });

  it('returns null for posts with no community context', () => {
    expect(communityContext(post({ content: 'plain text', source: 'mastodon' }), null)).toBeNull();
    expect(communityContext(post({ content: 'Title\nno meta line' }), null)).toBeNull();
  });

  it('does not read a community out of a non-group post body', () => {
    // The meta-line parse applies only to title-body (Lemmy/PieFed) posts —
    // a Mastodon post whose second line mentions c/foo has no community.
    expect(
      communityContext(post({ content: 'Hello\nc/foo@bar.example', source: 'mastodon' }), null),
    ).toBeNull();
  });

  it('prefers an explicit group argument over post.group', () => {
    const c = communityContext(
      post({ content: 'Title', group: { ...group, name: 'other', instance: 'x.example', actor_id: 'https://x.example/c/other' } }),
      group,
    );
    expect(c?.label).toBe('c/news@lemmy.world');
    expect(c?.actorId).toBe('https://lemmy.world/c/news');
  });
});
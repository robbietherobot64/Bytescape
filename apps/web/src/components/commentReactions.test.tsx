import { describe, expect, it } from 'vitest';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import type { CommentItem } from './PostCard';

// Phase 2 (owner 2026-11-20): each comment row carries a real interaction
// bar (heart, reaction picker, repost, reply) instead of the dead
// `♡ {likes_count}` span, and replies render as an indented tree with the
// display depth capped at 2.
//
// Node env (same convention as quoteEmbed.test.tsx / bandcampEmbed.test.tsx —
// renderToStaticMarkup, no DOM). useEffect never runs in a static render, so
// the assertions cover initial render: bar buttons present, depth classes
// from flattenCommentRows, and no leftover `comment-likes` markup.

// Browser-global stubs must exist BEFORE the PostCard module graph evaluates:
// PostCard.tsx and utils/api.ts read `window.location` at module load, so the
// module is loaded after the stubs via await import().
const g = globalThis as Record<string, unknown>;
g.window = {
  location: { hostname: 'test.bytescape.social' },
  dispatchEvent: () => true,
  addEventListener: () => {},
  removeEventListener: () => {},
};
g.localStorage = { getItem: () => null, setItem: () => {}, removeItem: () => {} };
g.fetch = () => Promise.resolve({ ok: true, json: async () => ({}) });

const { CommentReactionBar, flattenCommentRows, CommentBody } = await import('./PostCard');

/** A comment row in the shape the API returns (nested rows carry parent_id). */
function commentRow(id: string, parent_id: string | null = null, over: Partial<CommentItem> = {}): CommentItem {
  return {
    id,
    author_handle: '@feedqa-polish',
    author_avatar: null,
    content: `comment ${id}`,
    created_at: '2026-11-20T12:00:00Z',
    parent_id,
    likes_count: 3,
    ...over,
  };
}

/** The row markup PostCommentThread/StoryViewer render per flattened row. */
function renderRows(rows: { comment: CommentItem; depth: number }[]): string {
  return renderToStaticMarkup(
    createElement(
      'div',
      null,
      rows.map(({ comment: c, depth }) =>
        createElement(
          'div',
          { key: c.id, className: `comment-item comment-depth-${depth}` },
          createElement(CommentReactionBar, {
            comment: c,
            source: 'bytescape',
            onReply: () => {},
          }),
        ),
      ),
    ),
  );
}

describe('CommentReactionBar (phase 2)', () => {
  it('renders heart, add-reaction, repost, and reply buttons', () => {
    const html = renderToStaticMarkup(
      createElement(CommentReactionBar, {
        comment: commentRow('at://did:plc:c0/app.bsky.feed.post/3n2qj000'),
        source: 'bytescape',
        onReply: () => {},
      }),
    );
    expect(html).toContain('❤️');
    // Heart count falls back to the comment's likes_count.
    expect(html).toContain('action-count">3<');
    // Add-reaction picker toggle.
    expect(html).toContain('title="Add reaction"');
    // Repost-this-comment.
    expect(html).toContain('title="Repost this comment"');
    // Reply-to-this-comment.
    expect(html).toContain('title="Reply to this comment"');
    // The dead pre-phase-2 markup must be gone.
    expect(html).not.toContain('comment-likes');
  });

  it('shows server-hydrated reaction counts over likes_count when present', () => {
    const html = renderToStaticMarkup(
      createElement(CommentReactionBar, {
        comment: commentRow('at://did:plc:c1/app.bsky.feed.post/3n2qj001', null, {
          reaction_counts: { '❤️': 7 },
          user_reaction: '❤️',
        }),
        source: 'bytescape',
        onReply: () => {},
      }),
    );
    expect(html).toContain('action-count">7<');
  });

  // Round-14 (owner 2026-11-21): comment rows show federated vote tallies as
  // 👍/👎 chips folded into `reaction_counts` — same round-13 card treatment.
  it('renders federated vote tallies as 👍/👎 chips when folded into reaction_counts', () => {
    const html = renderToStaticMarkup(
      createElement(CommentReactionBar, {
        comment: commentRow('https://lemmy.world/c/123', null, {
          reaction_counts: { '👍': 5, '👎': 2 },
        }),
        source: 'lemmy',
        onReply: () => {},
      }),
    );
    expect(html).toContain('👍 <span class="action-count">5</span>');
    expect(html).toContain('👎 <span class="action-count">2</span>');
    expect(html).toContain('title="👍 reactions"');
  });
});

describe('flattenCommentRows (display depth cap 2)', () => {
  it('caps a 5-deep parent chain at [0,1,2,2,2] and preserves order', () => {
    const rows = [
      commentRow('A'),
      commentRow('B', 'A'),
      commentRow('C', 'B'),
      commentRow('D', 'C'),
      commentRow('E', 'D'),
    ];
    const flat = flattenCommentRows(rows);
    expect(flat.map(({ depth }) => depth)).toEqual([0, 1, 2, 2, 2]);
    expect(flat.map(({ comment }) => comment.id)).toEqual(['A', 'B', 'C', 'D', 'E']);
  });

  it('renders an orphan at depth 0', () => {
    const flat = flattenCommentRows([commentRow('X', 'does-not-exist')]);
    expect(flat[0].depth).toBe(0);
  });
});

describe('nested comment rows', () => {
  it('emits comment-depth-1 / comment-depth-2 classes and never depth 3', () => {
    const rows = flattenCommentRows([
      commentRow('A'),
      commentRow('B', 'A'),
      commentRow('C', 'B'),
      commentRow('D', 'C'), // depth-3 ancestor chain, capped at 2
    ]);
    const html = renderRows(rows);
    expect(html).toContain('comment-depth-0');
    expect(html).toContain('comment-depth-1');
    expect(html).toContain('comment-depth-2');
    expect(html).not.toContain('comment-depth-3');
    // The rendered row never carries the dead pre-phase-2 heart span.
    expect(html).not.toContain('comment-likes');
  });
});

// Round-15 (owner 2026-11-23): group comments render their markdown body
// (the old thread dumped the raw string, so `**bold**` and `[text](url)` showed
// as literal source) and image URLs that live inside that text render below the
// text — the comment payload never carries them as media/embeds.
describe('CommentBody (round-15)', () => {
  const render = (content: string, over: { media?: unknown[]; embeds?: unknown[] } = {}) =>
    renderToStaticMarkup(createElement(CommentBody, { content, ...over }));

  it('renders the content as markdown, not raw text', () => {
    const html = render('see [the docs](https://x.test/docs) now');
    expect(html).toContain('<a href="https://x.test/docs"');
    expect(html).toContain('the docs');
    // The raw markdown source is no longer visible as text.
    expect(html).not.toContain('[the docs]');
  });

  it('renders an image URL found in the content as an <img>', () => {
    const html = render('pic: https://lemmy.world/pictrs/image/a1b2c3.webp');
    expect(html).toContain('<img src="https://lemmy.world/pictrs/image/a1b2c3.webp"');
  });

  it('renders markdown image syntax as an <img> (owner comment case)', () => {
    const html = render('![](https://lemmy.world/pictrs/image/owner-shot.png?width=720)');
    expect(html).toContain('<img src="https://lemmy.world/pictrs/image/owner-shot.png?width=720"');
  });

  it('does not emit <img> for non-image links', () => {
    const html = render('read https://lemmy.world/post/30418840 first');
    expect(html).toContain('https://lemmy.world/post/30418840');
    expect(html).not.toContain('<img');
  });

  it('skips content-image extraction when the row has embeds (no double render)', () => {
    const html = render('pic https://x.test/i.png', { media: [{ url: 'https://x.test/i.png' }] });
    expect(html).not.toContain('<img');
  });
});

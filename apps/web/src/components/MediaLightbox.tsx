import { useCallback, useEffect, useRef, useState } from 'react';
import SafeMarkdown from './SafeMarkdown';
import {
  HlsVideo,
  formatTime,
  LinkPreview,
  QuotePostEmbed,
  type CommentItem,
} from './PostCard';
import {
  api,
  feedApi,
  groupsApi,
  type FeedPost,
  type GroupRef,
  type MediaAttachment,
} from '../utils/api';

const API = window.location.hostname === 'localhost' ? 'http://localhost:8080' : '';

/**
 * Fullscreen media viewer (Instagram-style split view) — the ONE media lightbox
 * for PostCard image/video clicks everywhere (main feed, group cards, community
 * page). Reworks the old `CarouselLightbox` plumbing (index, Escape, swipe) into
 * a split layout:
 *
 *   LEFT  — media fullscreen (image contain / video with controls).
 *   RIGHT — post author + community context (header), the full SafeMarkdown
 *           body (no clamping), the interaction row (👍/👎 votes + reaction
 *           counts), and the comments thread + add-comment composer.
 *
 * Close via Escape / backdrop click / X. Keyboard: Escape closes, ←/→ change
 * media, focus moves into the dialog on open and back out on close. Mobile
 * (≤550px): media on top, text/interactions/comments stacked + scrollable below.
 */
export default function MediaLightbox({
  post,
  group,
  startIndex,
  onClose,
  currentUserHandle,
}: {
  post: FeedPost;
  group?: GroupRef | null;
  startIndex: number;
  onClose: () => void;
  currentUserHandle?: string;
}) {
  const [index, setIndex] = useState(startIndex);
  const touchStartX = useRef<number | null>(null);
  const dialogRef = useRef<HTMLDivElement | null>(null);
  const restoreFocus = useRef<HTMLElement | null>(null);

  const media = post.media ?? [];
  const m: MediaAttachment | undefined = media[index];

  const goNext = useCallback(() => {
    setIndex((i) => Math.min(media.length - 1, i + 1));
  }, [media.length]);
  const goPrev = useCallback(() => {
    setIndex((i) => Math.max(0, i - 1));
  }, []);

  // Focus management: remember the opener, move focus into the dialog, restore
  // on close. Escape closes; ←/→ navigate media.
  useEffect(() => {
    restoreFocus.current = (document.activeElement as HTMLElement) ?? null;
    dialogRef.current?.focus();
    return () => {
      restoreFocus.current?.focus?.();
    };
  }, []);
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        onClose();
      } else if (e.key === 'ArrowRight') {
        goNext();
      } else if (e.key === 'ArrowLeft') {
        goPrev();
      }
    };
    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, [onClose, goNext, goPrev]);

  const handleTouchStart = (e: React.TouchEvent) => {
    touchStartX.current = e.touches[0].clientX;
  };
  const handleTouchEnd = (e: React.TouchEvent) => {
    if (touchStartX.current === null) return;
    const diff = e.changedTouches[0].clientX - touchStartX.current;
    if (Math.abs(diff) > 50) {
      if (diff > 0) goPrev();
      else goNext();
    }
    touchStartX.current = null;
  };

  return (
    <div
      className="mlb-overlay"
      onClick={onClose}
      onTouchStart={handleTouchStart}
      onTouchEnd={handleTouchEnd}
    >
      <div
        ref={dialogRef}
        className="mlb-dialog"
        role="dialog"
        aria-modal="true"
        aria-label="Media viewer"
        tabIndex={-1}
        onClick={(e) => e.stopPropagation()}
      >
        <button className="mlb-close" onClick={onClose} aria-label="Close">
          ×
        </button>

        {/* LEFT — media */}
        <div className="mlb-media">
          {m ? (
            m.mime_type?.startsWith('video') ? (
              <HlsVideo src={m.url} poster={m.thumbnail_url} />
            ) : (
              <img src={m.url} alt={m.alt_text || ''} className="mlb-img" draggable={false} />
            )
          ) : (
            <div className="mlb-img-empty">No media</div>
          )}
          {media.length > 1 && (
            <div className="mlb-nav">
              <button onClick={goPrev} disabled={index === 0} aria-label="Previous">
                ‹
              </button>
              <span>
                {index + 1} / {media.length}
              </span>
              <button onClick={goNext} disabled={index === media.length - 1} aria-label="Next">
                ›
              </button>
            </div>
          )}
        </div>

        {/* RIGHT — context + text + interactions + comments */}
        <div className="mlb-side">
          <div className="mlb-header">
            <div className="mlb-author">
              {post.author.avatar ? (
                <img src={post.author.avatar} alt="" className="mlb-avatar" />
              ) : (
                <span className="mlb-avatar mlb-avatar-fallback">
                  {(post.author.handle || '?').replace(/^@/, '')[0]?.toUpperCase() || '?'}
                </span>
              )}
              <span className="mlb-author-name">
                {post.display_name || post.author.display_name || post.author.handle}
              </span>
            </div>
            {group && (
              <div className="mlb-community">
                c/{group.name}@{group.instance}
              </div>
            )}
          </div>

          <div className="mlb-body">
            <SafeMarkdown text={post.content} />
          </div>

          <InteractionRow post={post} group={group} />

          <CommentsPanel post={post} currentUserHandle={currentUserHandle} />
        </div>
      </div>
    </div>
  );
}

/** 👍/👎 vote chips (federated for group posts) + reaction counts. */
function InteractionRow({ post, group }: { post: FeedPost; group?: GroupRef | null }) {
  const [counts, setCounts] = useState<Record<string, number>>({
    ...(post.reaction_counts || {}),
  });
  const [myVote, setMyVote] = useState<string | null>(post.my_vote ?? null);
  const [busy, setBusy] = useState(false);

  const up = post.upvotes ?? counts['👍'] ?? 0;
  const down = post.downvotes ?? counts['👎'] ?? 0;

  const vote = async (want: 'up' | 'down') => {
    if (busy) return;
    setBusy(true);
    try {
      const next = myVote === want ? 'clear' : want;
      const resp = await groupsApi.vote(post.id, next as 'up' | 'down' | 'clear');
      setMyVote(resp.my_vote);
      setCounts((c) => {
        const n = { ...c };
        if (resp.upvotes > 0) n['👍'] = resp.upvotes;
        else delete n['👍'];
        if (resp.downvotes > 0) n['👎'] = resp.downvotes;
        else delete n['👎'];
        return n;
      });
    } catch {
      /* best-effort */
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="mlb-interactions">
      <button
        className={`mlb-vote${myVote === 'up' ? ' active' : ''}`}
        onClick={() => vote('up')}
        disabled={busy}
        title="Upvote"
      >
        👍 {up}
      </button>
      <button
        className={`mlb-vote${myVote === 'down' ? ' active' : ''}`}
        onClick={() => vote('down')}
        disabled={busy}
        title="Downvote"
      >
        👎 {down}
      </button>
      {Object.entries(counts)
        .filter(([e]) => e !== '👍' && e !== '👎')
        .map(([emoji, count]) => (
          <span key={emoji} className="mlb-reaction">
            {emoji} {count}
          </span>
        ))}
      <span className="mlb-count">↩ {post.replies_count}</span>
    </div>
  );
}

/** Comments thread + add-comment composer (reuses PostCard's API shape). */
function CommentsPanel({ post, currentUserHandle }: { post: FeedPost; currentUserHandle?: string }) {
  const [comments, setComments] = useState<CommentItem[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [reply, setReply] = useState('');
  const [submitting, setSubmitting] = useState(false);

  const fetchComments = useCallback(async () => {
    if (loading) return;
    setLoading(true);
    try {
      const token = localStorage.getItem('bytescape_token');
      const source = post.source.startsWith('lemmy')
        ? 'lemmy'
        : post.source.startsWith('bluesky')
          ? 'bluesky'
          : post.source.startsWith('mastodon')
            ? 'mastodon'
            : post.source;
      const postId = post.source.startsWith('lemmy') ? post.id.replace('lemmy:', '') : post.id;
      const res = await fetch(
        `${API}/api/feed/comments?post_id=${encodeURIComponent(postId)}&source=${source}`,
        { headers: { Authorization: `Bearer ${token}` } },
      );
      setComments(res.ok ? await res.json() : []);
    } catch {
      setComments([]);
    } finally {
      setLoading(false);
    }
  }, [post.id, post.source, loading]);

  useEffect(() => {
    fetchComments();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [post.id]);

  const submit = async () => {
    if (submitting || !reply.trim()) return;
    setSubmitting(true);
    try {
      const source = post.source.startsWith('lemmy') ? 'lemmy' : post.source;
      const postId = post.source.startsWith('lemmy') ? post.id.replace('lemmy:', '') : post.id;
      await feedApi.reply(postId, source, reply.trim());
      setReply('');
      await fetchComments();
    } catch {
      /* best-effort */
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="mlb-comments">
      <h4 className="comments-title">Comments ({post.replies_count})</h4>
      <div className="mlb-comments-scroll">
        {loading ? (
          <p className="comments-loading">Loading...</p>
        ) : comments && comments.length > 0 ? (
          comments.map((c) => <CommentRow key={c.id} c={c} />)
        ) : (
          <p className="comments-empty">No comments yet.</p>
        )}
      </div>
      <div className="comment-composer">
        <textarea
          placeholder="Write a reply..."
          value={reply}
          onChange={(e) => setReply(e.target.value)}
          disabled={submitting}
        />
        <button onClick={submit} disabled={submitting || !reply.trim()}>
          {submitting ? '...' : 'Reply'}
        </button>
      </div>
    </div>
  );
}

function CommentRow({ c }: { c: CommentItem }) {
  return (
    <div className="comment-item">
      <div className="comment-header">
        <strong>{c.author_handle}</strong>
        <span className="comment-time">{formatTime(c.created_at)}</span>
        <span className="comment-likes">♡ {c.likes_count}</span>
      </div>
      <div className="comment-body">{c.content}</div>
      {c.media && c.media.length > 0 && (
        <div style={{ display: 'flex', gap: 4, marginTop: 8, flexWrap: 'wrap' }}>
          {c.media.slice(0, 4).map((mm, i) => (
            <img
              key={i}
              src={mm.thumbnail_url || mm.url}
              alt={mm.alt_text || ''}
              loading="lazy"
              style={{ width: c.media!.length === 1 ? '100%' : '48%', borderRadius: 6, objectFit: 'cover', maxHeight: 220 }}
            />
          ))}
        </div>
      )}
      {c.embeds?.map((e, i) =>
        e.kind === 'link' ? (
          <div key={i} style={{ marginTop: 8 }}>
            <LinkPreview url={e.url} title={e.title} description={e.description} thumbnail={e.thumbnail} />
          </div>
        ) : e.kind === 'quote' ? (
          <div key={i} style={{ marginTop: 8 }}>
            <QuotePostEmbed uri={e.url} />
          </div>
        ) : null,
      )}
    </div>
  );
}

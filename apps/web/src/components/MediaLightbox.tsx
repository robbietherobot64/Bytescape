import { useCallback, useEffect, useRef, useState } from 'react';
import PostCard, { CommunityFollowButton, FollowButton, HlsVideo, openAuthorProfile } from './PostCard';
import type { FeedPost, GroupRef } from '../utils/api';
import { authorNameSlot } from '../utils/authorName';
import { communityContext } from '../utils/community';

/**
 * Fullscreen media viewer (Instagram-style split view) — the ONE media lightbox
 * for PostCard image/video clicks everywhere (main feed, group cards, community
 * page). Reworks the old `CarouselLightbox` plumbing (index, Escape, swipe).
 *
 *   LEFT  — media fullscreen (image contain / video with controls).
 *   RIGHT — post author + community context (header), then the shared
 *           `<PostCard>` for body + interaction row + comments — the EXACT same
 *           controls as a regular post card (❤️ like + 👍/👎 votes-as-reactions
 *           on group posts + emoji reactions + the comment thread/composer),
 *           with the body shown in full (no clamping).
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
  isOwnPost,
}: {
  post: FeedPost;
  group?: GroupRef | null;
  startIndex: number;
  onClose: () => void;
  currentUserHandle?: string;
  /** The opener already computed this for the card header (hides Follow). */
  isOwnPost?: boolean;
}) {
  const [index, setIndex] = useState(startIndex);
  const touchStartX = useRef<number | null>(null);
  const dialogRef = useRef<HTMLDivElement | null>(null);
  const restoreFocus = useRef<HTMLElement | null>(null);

  const media = post.media ?? [];
  const m = media[index];

  const groupRef = group ?? post.group ?? null;
  const community = communityContext(post, groupRef);
  const ownPost = isOwnPost ?? post.is_own ?? false;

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
      onClick={(e) => {
        // The lightbox renders INSIDE the card's <article onClick=expand> —
        // a close click that kept bubbling toggled the underlying card's
        // comments open (owner: closing the lightbox left the card expanded).
        // Close clicks stop here; the card's expand handler never sees them.
        e.stopPropagation();
        onClose();
      }}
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
        <button
          className="mlb-close"
          onClick={(e) => {
            e.stopPropagation();
            onClose();
          }}
          aria-label="Close"
        >
          ×
        </button>

        {/* LEFT — media */}
        <div className="mlb-media">
          {m ? (
            m.mime_type?.startsWith('video') ? (
              // Shared HLS-capable player (hls.js for playlists, native for
              // direct mp4) — the plain <video> can't play bsky playlists.
              <HlsVideo src={m.url} poster={m.thumbnail_url ?? undefined} className="mlb-video" />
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

        {/* RIGHT — context header + the shared PostCard (body + interactions + comments) */}
        <div className="mlb-side">
          {/* Round-10 unified header treatment (owner item 3): author
              avatar/name/handle + follow on the first line, the community
              line c/name@instance [follow] under it — both names navigate
              (profile / community page) and both carry follow buttons. */}
          <div className="mlb-header">
            <div className="mlb-author">
              <span
                className="mlb-author-link"
                onClick={(e) => {
                  e.stopPropagation();
                  openAuthorProfile(post);
                }}
                title="Open profile"
              >
                {post.author.avatar ? (
                  <img src={post.author.avatar} alt="" className="mlb-avatar" />
                ) : (
                  <span className="mlb-avatar mlb-avatar-fallback">
                    {(post.author.handle || '?').replace(/^@/, '')[0]?.toUpperCase() || '?'}
                  </span>
                )}
                {(() => {
                  const name = authorNameSlot(
                    post.display_name || post.author.display_name,
                    post.author.handle,
                  );
                  return name ? <span className="mlb-author-name">{name}</span> : null;
                })()}
                <span className="post-author-handle">{post.author.handle}</span>
              </span>
              {!ownPost && post.author.handle && <FollowButton post={post} />}
            </div>
            {community && (
              <div className="mlb-community">
                <button
                  className="group-community-handle group-link"
                  onClick={(e) => {
                    e.stopPropagation();
                    window.dispatchEvent(
                      new CustomEvent('bytescape:viewCommunity', {
                        detail: { actorId: community.actorId },
                      }),
                    );
                  }}
                  title="Open community"
                >
                  {community.label}
                </button>
                {community.actorId && (
                  <CommunityFollowButton
                    actorId={community.actorId}
                    label={groupRef?.title || groupRef?.name || community.name}
                  />
                )}
              </div>
            )}
          </div>

          <div className="mlb-scroll">
            {/* The EXACT post-card controls: body (full, no clamp), the
                interaction row (❤️ like + 👍/👎 votes on group posts + emoji
                reactions + counts), and the comments thread + composer. */}
            <PostCard
              post={post}
              hideHeader
              hideMedia
              forceExpanded
              currentUserHandle={currentUserHandle}
            />
          </div>
        </div>
      </div>
    </div>
  );
}

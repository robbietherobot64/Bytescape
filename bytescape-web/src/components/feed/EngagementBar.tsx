import React from 'react';
import { HeartIcon, ReplyIcon, RepostIcon, ShareIcon, UpvoteIcon, DownvoteIcon } from './icons';
import { formatCount } from './helpers';

/**
 * PURPOSE:
 * Renders post-level engagement controls (like, reply, repost, thread toggle, share).
 *
 * HOW IT WORKS:
 * - Receives all interaction state and handlers from parent scope.
 * - Stays stateless to keep orchestration in feature hooks/store layers.
 * - Conditionally renders source-specific actions (for example Bluesky quote/thread).
 *
 * RELATED FILES:
 * - src/components/feed/icons.tsx (button icons)
 * - src/components/feed/helpers.ts (counter formatting)
 * - src/components/FeedEntryCard.tsx (caller that wires handlers/state)
 * - src/hooks/*, src/store/*, src/providers/* (upstream interaction state)
 */

interface EngagementBarProps {
    isInteractive: boolean;
    source: string;
    liked: boolean;
    likeCount: number;
    replyOpen: boolean;
    replyCount?: number;
    reposted: boolean;
    repostCount: number;
    repostMenuOpen: boolean;
    threadOpen: boolean;
    onLike: (e: React.MouseEvent) => void;
    downvoted?: boolean;
    onDownvote?: (e: React.MouseEvent) => void;
    onReplyToggle: (e: React.MouseEvent) => void;
    onRepostClick: (e: React.MouseEvent) => void;
    onDirectRepost: (e: React.MouseEvent) => void;
    onQuoteRepost: (e: React.MouseEvent) => void;
    onShareToGroup?: (e: React.MouseEvent) => void;
    onThreadToggle: (e: React.MouseEvent) => void;
    onShareClick: (e: React.MouseEvent) => void;
    /** F31-4: ForumPost upvote/downvote counts for display */
    upvoteCount?: number;
    downvoteCount?: number;
}

/**
 * Exported action bar used by feed item cards.
 *
 * Cross-system note:
 * Command/invoke side effects are expected to be handled by callback props,
 * not directly by this component.
 */
export function EngagementBar({
    isInteractive,
    source,
    liked,
    likeCount,
    replyOpen,
    replyCount,
    reposted,
    repostCount,
    repostMenuOpen,
    threadOpen,
    onLike,
    downvoted,
    onDownvote,
    onReplyToggle,
    onRepostClick,
    onDirectRepost,
    onQuoteRepost,
    onShareToGroup,
    onThreadToggle,
    onShareClick,
    upvoteCount,
    downvoteCount,
}: EngagementBarProps) {
    const isThreadiverse = ['lemmy', 'mbin', 'piefed'].includes(source.toLowerCase());
    const showUpvoteDownvote = isThreadiverse || upvoteCount !== undefined;

    return (
        <div className="engagement-bar">
            {/* ── Like / Upvote ───────────────────────────────────────────────────────── */}
            {showUpvoteDownvote ? (
                <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                    <button
                        className={`engagement-btn btn-upvote ${liked ? 'active' : ''}`}
                        title={liked ? 'Remove Upvote' : 'Upvote'}
                        onClick={onLike}
                        disabled={!isInteractive}
                        style={{ padding: '4px 6px' }}
                    >
                        <UpvoteIcon />
                    </button>
                    <span className="count" style={{ minWidth: '2ch', textAlign: 'center', fontSize: '0.85rem' }}>
                        {formatCount(likeCount || upvoteCount || 0)}
                    </span>
                    <button
                        className={`engagement-btn btn-downvote ${downvoted ? 'active' : ''}`}
                        title={downvoted ? 'Remove Downvote' : 'Downvote'}
                        onClick={onDownvote}
                        disabled={!isInteractive}
                        style={{ padding: '4px 6px' }}
                    >
                        <DownvoteIcon />
                    </button>
                    {downvoteCount !== undefined && (
                        <span className="count" style={{ minWidth: '2ch', textAlign: 'center', fontSize: '0.7rem', color: 'var(--text-muted)' }}>
                            {formatCount(downvoteCount)}
                        </span>
                    )}
                </div>
            ) : (
                <button
                    className={`engagement-btn btn-like ${liked ? 'active' : ''}`}
                    title={liked ? 'Unlike' : 'Like'}
                    onClick={onLike}
                    disabled={!isInteractive}
                >
                    <HeartIcon />
                    <span className="count">{formatCount(likeCount)}</span>
                </button>
            )}

            {/* ── Reply toggle ───────────────────────────────────────────────── */}
            <button
                className={`engagement-btn btn-reply ${replyOpen ? 'active' : ''}`}
                title="Comment"
                onClick={onReplyToggle}
                disabled={!isInteractive}
            >
                <ReplyIcon />
                <span className="count">{formatCount(replyCount)}</span>
            </button>

            {/* ── Repost + contextual menu ──────────────────────────────────── */}
            <div className="repost-btn-container">
                <button
                    className={`engagement-btn btn-repost ${reposted ? 'active' : ''}`}
                    title={reposted ? 'Undo repost' : 'Repost'}
                    onClick={onRepostClick}
                    disabled={!isInteractive}
                >
                    <RepostIcon />
                    <span className="count">{formatCount(repostCount)}</span>
                </button>
                {repostMenuOpen && (
                    <div className="repost-menu" onClick={e => e.stopPropagation()}>
                        <button className="repost-menu-item" onClick={onDirectRepost}>
                            🔁 Repost
                        </button>
                        {source === 'bluesky' && (
                            <button className="repost-menu-item" onClick={onQuoteRepost}>
                                💬 Quote Post
                            </button>
                        )}
                        {onShareToGroup && (
                            <button className="repost-menu-item" onClick={onShareToGroup}>
                                📋 Share to Group
                            </button>
                        )}
                    </div>
                )}
            </div>

            {/* ── Optional thread toggle (platform-specific) ────────────────── */}
            {source === 'bluesky' && replyCount && replyCount > 0 ? (
                <button
                    className={`engagement-btn btn-thread ${threadOpen ? 'active' : ''}`}
                    title={threadOpen ? 'Hide replies' : 'Show replies'}
                    onClick={onThreadToggle}
                >
                    💬 <span className="count">{formatCount(replyCount)}</span>
                </button>
            ) : null}

            {/* ── Share ──────────────────────────────────────────────────────── */}
            <button className="engagement-btn btn-share" title="Share" style={{ marginLeft: 'auto' } as React.CSSProperties}
                onClick={onShareClick}
            >
                <ShareIcon />
            </button>
        </div>
    );
}

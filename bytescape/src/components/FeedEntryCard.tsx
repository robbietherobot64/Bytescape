import React, { useState, useMemo } from 'react';
import { openProfile } from '../utils/openInApp';
import { createPortal } from 'react-dom';
import { invoke } from '@tauri-apps/api/core';
import { FeedEntry, Audience, LikeResult, ThreadReply, VoteForumPostResult } from '../types';
import { AudiencePills } from './AudiencePills';
import { AudienceDrawer } from './AudienceDrawer';
import { ReplyCompose } from './ReplyCompose';
import { QuoteRepostModal } from './QuoteRepostModal';
import { RepostModal } from './RepostModal';
import { safeHostname, looksLikeGif } from '../utils/content';
import { RichText } from './RichText';
import { BsTrash } from 'react-icons/bs';
import {
    RepostIcon,
    parseTaggedPeople,
    renderTaggedPeople,
    formatTimestamp,
    sanitizeDisplayContent,
    resolveAtUri,
    FeedMedia,
    EngagementBar,
    ThreadReplies,
} from './feed';

/**
 * PURPOSE
 * - Render one normalized `FeedEntry` card with source-aware interaction controls.
 * - Handle local optimistic UI for like/repost/reply/thread interactions.
 * - Compose shared feed primitives (`MediaGrid`, `EngagementBar`, `ThreadReplies`, etc.)
 *   into one cohesive card experience.
 *
 * HOW IT WORKS
 * - Derives display-level metadata (hashtags, syndicated links, media source paths).
 * - Tracks interaction state locally for responsive UX, then reconciles via Tauri `invoke()`.
 * - Branches behavior by source (`bluesky` vs `mastodon`) and degrades safely for non-interactive sources.
 * - Recursively renders quoted posts and owner replies using `FeedEntryCard` itself.
 *
 * RELATED FILES
 * - `src/types/index.ts` (shape of `FeedEntry`, `Audience`, reply and interaction payloads)
 * - `src/components/feed/*` (shared feed rendering helpers and UI primitives)
 * - `src/components/ReplyCompose.tsx` and `src/components/QuoteRepostModal.tsx`
 * - `src/utils/openInApp.ts` and `src/utils/VideoPlaybackManager.ts`
 * - `src-tauri/src/lib.rs` (command handlers invoked here, e.g. like/repost/thread)
 */

// ═══════════════════════════════════════════════════════════════════════════════
// Helpers
// ═══════════════════════════════════════════════════════════════════════════════

/** Extract unique hashtags from post text content */
function extractHashtags(text: string | undefined): string[] {
    if (!text) return [];
    const matches = text.match(/#[\w\u00C0-\u024F\u1E00-\u1EFF]+/g);
    if (!matches) return [];
    // Deduplicate case-insensitively, keep original casing of first occurrence
    const seen = new Set<string>();
    const result: string[] = [];
    for (const tag of matches) {
        const lower = tag.toLowerCase();
        if (!seen.has(lower)) {
            seen.add(lower);
            result.push(tag);
        }
    }
    return result;
}

/** Dispatch a custom event to navigate to a hashtag in the Subscribed tab */
function navigateToHashtag(tag: string) {
    const cleaned = tag.replace(/^#/, '');
    window.dispatchEvent(new CustomEvent('navigate-hashtag', { detail: cleaned }));
}

// ═══════════════════════════════════════════════════════════════════════════════
// Types
// ═══════════════════════════════════════════════════════════════════════════════

interface FeedEntryCardProps {
    entry: FeedEntry;
    resolveMediaPath?: (p: string) => string;
    mediaDir?: string;
    onEntryUpdated?: (id: string, audiences: Audience[]) => void;
    onDelete?: (id: string) => void;
    isQuote?: boolean;
    previewDisplayName?: string;
}

/* ─── Component ─── */

/**
 * Internal, non-exported card implementation.
 *
 * Cross-system notes:
 * - Calls backend commands through Tauri `invoke()` for engagement actions.
 * - Uses feed helper exports from `./feed` to keep layout primitives consistent across views.
 * - Emits browser-level `navigate-hashtag` custom events consumed by feed navigation listeners.
 */
function FeedEntryCardInner({ entry, resolveMediaPath, mediaDir, onEntryUpdated, onDelete, isQuote = false, previewDisplayName }: FeedEntryCardProps) {
    // ═══════════════════════════════════════════════════════════════════════════
    // Local UI state and derived presentation data
    // ═══════════════════════════════════════════════════════════════════════════

    const [drawerOpen, setDrawerOpen] = useState(false);
    const taggedPeople = parseTaggedPeople(entry.tagged_people);
    const tagLine = renderTaggedPeople(taggedPeople);

    // Interaction state
    const [liked, setLiked] = useState(!!entry.viewer_like);
    const [likeUri, setLikeUri] = useState<string | undefined>(entry.viewer_like);
    const [likeCount, setLikeCount] = useState(entry.like_count || 0);
    const [reposted, setReposted] = useState(!!entry.viewer_repost);
    const [repostUri, setRepostUri] = useState<string | undefined>(entry.viewer_repost);
    const [repostCount, setRepostCount] = useState(entry.repost_count || 0);
    const [downvoted, setDownvoted] = useState(!!entry.viewer_downvote);
    const [replyOpen, setReplyOpen] = useState(false);
    const [threadReplies, setThreadReplies] = useState<ThreadReply[]>([]);
    const [threadOpen, setThreadOpen] = useState(false);
    const [threadLoading, setThreadLoading] = useState(false);
    const [quoteModalOpen, setQuoteModalOpen] = useState(false);
    const [repostMenuOpen, setRepostMenuOpen] = useState(false);
    const [repostModalOpen, setRepostModalOpen] = useState(false);
    const [excerptExpanded, setExcerptExpanded] = useState(false);

    const isBluesky = entry.source === 'bluesky';
    const isForumPost = entry.content_source?.ap_kind === 'ForumPost';
    const isInteractive = isBluesky || isForumPost;

    const mediaSources = entry.media_urls.map(src => resolveMediaPath ? resolveMediaPath(src) : src);
    const thumbnailSources = entry.media_thumbnails.map(src => resolveMediaPath ? resolveMediaPath(src) : src);

    const authorName = entry.author_handle || (previewDisplayName ? previewDisplayName : 'You');
    const displayContent = sanitizeDisplayContent(entry.content || '');
    const isGif = looksLikeGif(entry.link_url);
    const externalHost = entry.link_url ? safeHostname(entry.link_url) : '';
    const hasMedia = entry.media_urls.length > 0;
    const shareHistory = entry.share_history || [];

    // Extract hashtags from post content for chips
    const hashtags = useMemo(() => extractHashtags(entry.content), [entry.content]);

    // Compute active syndicatedURIs for explicit links and the Drawer
    const syndicatedUris = shareHistory
        .filter(event => event.active)
        .reduce((acc, event) => {
            acc[event.platform.toLowerCase()] = event.uri;
            return acc;
        }, {} as Record<string, string>);

    const handleShareClick = (e: React.MouseEvent) => {
        e.stopPropagation();
        setDrawerOpen(true);
    };

    const handleAudienceUpdated = (newAudiences: Audience[]) => {
        if (onEntryUpdated) onEntryUpdated(entry.id, newAudiences);
    };

    // ═══════════════════════════════════════════════════════════════════════════
    // Engagement actions (optimistic UI + backend reconciliation)
    // ═══════════════════════════════════════════════════════════════════════════

    // ─── Like / Unlike ───
    const handleLike = async (e: React.MouseEvent) => {
        e.stopPropagation();
        if (!isInteractive) return;

        if (liked) {
            // Unlike
            setLiked(false);
            setLikeCount(c => Math.max(0, c - 1));
            try {
                if (likeUri) {
                    await invoke<boolean>('unlike_post', { likeUri });
                }
                setLikeUri(undefined);
            } catch (err) {
                console.error('Unlike failed:', err);
                setLiked(true);
                setLikeCount(c => c + 1);
            }
        } else {
            // Like
            setLiked(true);
            setLikeCount(c => c + 1);
            try {
                const result = await invoke<LikeResult>('like_post', { uri: resolveAtUri(entry), cid: getCid() });
                setLikeUri(result.uri);
            } catch (err) {
                console.error('Like failed:', err);
                setLiked(false);
                setLikeCount(c => Math.max(0, c - 1));
            }
        }
    };

    // ─── Downvote ───
    const handleDownvote = async (e: React.MouseEvent) => {
        e.stopPropagation();
        if (!isInteractive) return;

        if (downvoted) {
            setDownvoted(false);
            if (isForumPost) {
                try {
                    await invoke<VoteForumPostResult>('vote_forum_post', { postId: entry.id, vote: 0 });
                } catch { setDownvoted(true); }
            } else {
                try { /* invoke('remove_downvote', { uri: ... }) */ } catch { setDownvoted(true); }
            }
        } else {
            setDownvoted(true);
            if (liked) {
                setLiked(false);
                setLikeCount(c => Math.max(0, c - 1));
            }
            if (isForumPost) {
                try {
                    await invoke<VoteForumPostResult>('vote_forum_post', { postId: entry.id, vote: -1 });
                } catch { setDownvoted(false); }
            } else {
                try { /* invoke('downvote_post', { uri: ... }) */ } catch { setDownvoted(false); }
            }
        }
    }

    // ─── ForumPost upvote/downvote counts (F31-4) ───
    const [upvoteCount, setUpvoteCount] = useState(entry.upvote_count ?? 0);
    const [downvoteCount, setDownvoteCount] = useState(entry.downvote_count ?? 0);

    // Override handleLike for ForumPost to use vote_forum_post with +1
    const handleForumPostVote = async (e: React.MouseEvent) => {
        e.stopPropagation();
        if (!isForumPost) {
            handleLike(e);
            return;
        }
        if (liked) {
            setLiked(false);
            setUpvoteCount(c => Math.max(0, c - 1));
            try {
                await invoke<VoteForumPostResult>('vote_forum_post', { postId: entry.id, vote: 0 });
            } catch { setLiked(true); setUpvoteCount(c => c + 1); }
        } else {
            setLiked(true);
            setUpvoteCount(c => c + 1);
            if (downvoted) { setDownvoted(false); setDownvoteCount(c => Math.max(0, c - 1)); }
            try {
                await invoke<VoteForumPostResult>('vote_forum_post', { postId: entry.id, vote: 1 });
            } catch { setLiked(false); setUpvoteCount(c => Math.max(0, c - 1)); }
        }
    };

    // ─── Repost / Quote Repost ───
    const handleRepostClick = (e: React.MouseEvent) => {
        e.stopPropagation();
        if (!isInteractive) return;

        if (reposted && repostUri) {
            // Undo repost directly — immediate, no modal
            handleDirectRepost(e);
        } else {
            // Open multi-platform repost modal
            setRepostModalOpen(true);
        }
    };

    const handleDirectRepost = async (e: React.MouseEvent) => {
        e.stopPropagation();
        if (!isInteractive) return;
        setRepostMenuOpen(false);

        if (reposted) {
            setReposted(false);
            setRepostCount(c => Math.max(0, c - 1));
            try {
                if (repostUri) {
                    await invoke<boolean>('unrepost_post', { repostUri });
                }
                setRepostUri(undefined);
            } catch (err) {
                console.error('Unrepost failed:', err);
                setReposted(true);
                setRepostCount(c => c + 1);
            }
        } else {
            setReposted(true);
            setRepostCount(c => c + 1);
            try {
                const result = await invoke<{ uri: string; cid: string }>('repost_post', { uri: resolveAtUri(entry), cid: getCid() });
                setRepostUri(result.uri);
            } catch (err) {
                console.error('Repost failed:', err);
                setReposted(false);
                setRepostCount(c => Math.max(0, c - 1));
            }
        }
    };

    const handleQuoteRepost = (e: React.MouseEvent) => {
        e.stopPropagation();
        setRepostMenuOpen(false);
        setQuoteModalOpen(true);
    };

    // ═══════════════════════════════════════════════════════════════════════════
    // Reply/thread toggles and callbacks
    // ═══════════════════════════════════════════════════════════════════════════

    // ─── Reply Toggle ───
    const handleReplyToggle = (e: React.MouseEvent) => {
        e.stopPropagation();
        setReplyOpen(prev => !prev);
    };

    // ─── Thread Toggle ───
    const handleThreadToggle = async (e: React.MouseEvent) => {
        e.stopPropagation();
        if (threadOpen) {
            setThreadOpen(false);
            return;
        }
        if (!isBluesky) return;

        setThreadLoading(true);
        setThreadOpen(true);
        try {
            const postUri = resolveAtUri(entry);
            const replies = await invoke<ThreadReply[]>('get_post_thread', { uri: postUri, depth: 6 });
            setThreadReplies(replies);
        } catch (err) {
            console.error('Failed to load thread:', err);
            setThreadReplies([]);
        } finally {
            setThreadLoading(false);
        }
    };

    // Extract CID from entry
    const getCid = (): string => {
        return entry.cid || '';
    };

    // Callback when a reply is successfully posted
    const handleReplySent = () => {
        setReplyOpen(false);
        // Optimistically bump the reply count
        // The count state isn't tracked separately yet, but we could add it
    };

    // Determine repost banner text:
    //   1. If reason-based repost → "{handle} reposted"
    //   2. If viewer has reposted (no reason) → "You reposted"
    const isRepost = !isQuote && !!(entry.reposted_by_handle || entry.viewer_repost);
    const repostBannerText = entry.reposted_by_handle
        ? `${entry.reposted_by_handle} reposted`
        : (entry.viewer_repost ? 'You reposted' : null);

    // ═══════════════════════════════════════════════════════════════════════════
    // Render tree
    // ═══════════════════════════════════════════════════════════════════════════

    return (
        <div 
            className={`feed-entry-card ${isQuote ? 'is-quote' : ''} ${isRepost ? 'is-repost' : ''}`}
        >
            {/* Repost Banner */}
            {isRepost && repostBannerText && (
                <div className="repost-banner">
                    <RepostIcon /> {repostBannerText}
                </div>
            )}

            {/* Reply Context */}
            {entry.reply_parent_handle && !isQuote && (
                <div className="reply-context-chip">
                    ↩ replying to @{entry.reply_parent_handle}
                </div>
            )}

            {/* Header */}
            <div className="feed-entry-header">
                <div
                    className="avatar"
                    onClick={() => {
                        if (entry.author_handle && entry.author_handle !== 'You') {
                            openProfile(entry.author_handle, entry.source as any);
                        }
                    }}
                    style={{ cursor: entry.author_handle && entry.author_handle !== 'You' ? 'pointer' : 'default' } as React.CSSProperties}
                    title={entry.author_handle ? `View @${entry.author_handle}'s profile` : undefined}
                >
                    {entry.author_avatar ? (
                        <img src={entry.author_avatar} alt="" />
                    ) : (
                        authorName.charAt(0).toUpperCase()
                    )}
                </div>
                    <div className="author-info">
                    <div
                        className="author-name"
                        onClick={() => {
                            if (entry.author_handle && entry.author_handle !== 'You') {
                                openProfile(entry.author_handle, entry.source as any);
                            }
                        }}
                        style={{ cursor: entry.author_handle && entry.author_handle !== 'You' ? 'pointer' : 'default' } as React.CSSProperties}
                        title={entry.author_handle ? `View @${entry.author_handle}'s profile` : undefined}
                    >
                        {authorName}
                    </div>
                    {entry.content_source?.community && (
                        <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginTop: 4 }}>
                            <div
                                className="community-badge"
                                style={{
                                    display: 'inline-flex',
                                    alignItems: 'center',
                                    fontSize: '0.75rem',
                                    color: 'var(--text-secondary)',
                                    backgroundColor: 'var(--bg-tertiary)',
                                    padding: '2px 8px',
                                    borderRadius: '12px',
                                    border: '1px solid var(--border-color)',
                                }}
                                title={`Community: ${entry.content_source.community}`}
                            >
                                {entry.content_source.ap_kind === 'ForumPost' ? '📋' : entry.content_source.ap_kind === 'ForumComment' ? '💬' : '🌐'} {entry.content_source.community}
                            </div>
                        </div>
                    )}
                    {entry.community_name && !entry.content_source?.community && ['lemmy', 'mbin', 'piefed'].includes(entry.source?.toLowerCase() || '') && (
                        <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginTop: 4 }}>
                            <div 
                                className="community-badge" 
                                onClick={(e) => { e.stopPropagation(); /* TODO: Open community view */ }}
                                style={{ 
                                    display: 'inline-flex',
                                    alignItems: 'center',
                                    fontSize: '0.75rem', 
                                    color: 'var(--text-secondary)', 
                                    backgroundColor: 'var(--bg-tertiary)',
                                    padding: '2px 8px',
                                    borderRadius: '12px',
                                    cursor: 'pointer',
                                    border: '1px solid var(--border-color)',
                                }}
                                title={`View community c/${entry.community_name}`}
                            >
                                📋 c/{entry.community_name}
                            </div>
                        </div>
                    )}
                    <div className="post-time">
                        {entry.content_source?.protocol === 'activitypub' && entry.content_source?.ap_kind && entry.content_source.ap_kind !== 'Microblog' && (
                            <span style={{ marginRight: 6 }} title={entry.content_source.ap_kind}>
                                {entry.content_source.ap_kind === 'ForumPost' ? '📋' :
                                 entry.content_source.ap_kind === 'ForumComment' ? '💬' :
                                 entry.content_source.ap_kind === 'Photo' ? '📸' :
                                 entry.content_source.ap_kind === 'Video' ? '🎬' :
                                 entry.content_source.ap_kind === 'Event' ? '📅' : ''}
                            </span>
                        )}
                        {isForumPost && entry.upvote_count != null && (
                            <span style={{ marginRight: 8, fontSize: '0.75rem', color: 'var(--text-muted)' }}>
                                ▲ {entry.upvote_count} ▼ {entry.downvote_count ?? 0}
                            </span>
                        )}
                        {formatTimestamp(entry.timestamp)}
                    </div>
                </div>
                {!isQuote && (
                    <div className="header-actions">
                        {onDelete && (
                            <button
                                className="post-delete-btn"
                                onClick={(e) => { e.stopPropagation(); onDelete(entry.id); }}
                                title="Delete post"
                            >
                                <BsTrash size={12} />
                            </button>
                        )}
                        <AudiencePills
                            source={entry.source}
                            originalTimestamp={entry.timestamp}
                            shareHistory={shareHistory}
                            compact
                        />
                    </div>
                )}
            </div>

            {/* Syndicated links */}
            {Object.entries(syndicatedUris).length > 0 && (
                <div style={{ padding: '0 16px 4px', display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                    {Object.entries(syndicatedUris).map(([platform, uri]) => (
                        <a key={platform} href={uri} target="_blank" rel="noopener noreferrer"
                            style={{ fontSize: '0.72rem', color: 'var(--text-muted)', textDecoration: 'none' }}>
                            🔗 View on {platform.charAt(0).toUpperCase() + platform.slice(1)}
                        </a>
                    ))}
                </div>
            )}

            {/* Hashtag Chips */}
            {hashtags.length > 0 && !isQuote && (
                <div className="hashtag-chips" style={{
                    padding: '0 16px 4px',
                    display: 'flex',
                    gap: 4,
                    flexWrap: 'wrap',
                } as React.CSSProperties}>
                    {hashtags.slice(0, 6).map(tag => (
                        <button
                            key={tag}
                            className="hashtag-chip"
                            onClick={(e) => {
                                e.stopPropagation();
                                navigateToHashtag(tag);
                            }}
                            title={`View posts tagged ${tag}`}
                            style={{
                                background: 'var(--bg-tertiary, #1a1a2e)',
                                border: '1px solid var(--border-color, #333)',
                                borderRadius: 12,
                                padding: '1px 8px',
                                fontSize: '0.7rem',
                                color: 'var(--accent-blue, #3498db)',
                                cursor: 'pointer',
                                lineHeight: 1.6,
                                whiteSpace: 'nowrap',
                            } as React.CSSProperties}
                        >
                            {tag}
                        </button>
                    ))}
                </div>
            )}

            {/* Content Body */}
            <div className="feed-entry-body">
                {entry.title && (isForumPost || ['lemmy', 'mbin', 'piefed'].includes(entry.source?.toLowerCase() || '')) && (
                    <div className="post-title" style={{ fontWeight: 700, fontSize: '1.05rem', marginBottom: 6 }}>
                        {entry.title}
                    </div>
                )}
                {displayContent && (
                    <div className="post-text">
                        {isForumPost && displayContent.length > 200 && !excerptExpanded ? (
                            <>
                                <RichText text={displayContent.substring(0, 200) + '…'} />
                                <button
                                    className="btn-show-more"
                                    onClick={(e) => { e.stopPropagation(); setExcerptExpanded(true); }}
                                    style={{
                                        background: 'none', border: 'none', color: 'var(--accent-blue)',
                                        cursor: 'pointer', fontSize: '0.8rem', padding: 0, fontFamily: 'inherit',
                                    }}
                                >
                                    Show more
                                </button>
                            </>
                        ) : (
                            <RichText text={displayContent} />
                        )}
                        {tagLine && <span className="post-context-chip"> — {tagLine}</span>}
                    </div>
                )}

                {/* Location chip */}
                {entry.location && (
                    <div className="post-context-chip" style={{ marginTop: 4 }}>
                        📍 {typeof entry.location === 'string' ? entry.location : entry.location.name}
                    </div>
                )}

                {/* Link Preview — only show full card when there's actual rich link data */}
                {entry.link_url && !isGif && entry.link_title && (
                    <a href={entry.link_url} target="_blank" rel="noopener noreferrer" className="link-preview-card">
                        {entry.link_thumbnail && !hasMedia && (
                            <div className="link-thumb">
                                <img src={entry.link_thumbnail} alt="" />
                            </div>
                        )}
                        <div className="link-meta">
                            {externalHost && <div className="link-host">{externalHost}</div>}
                            <div className="link-title">{entry.link_title}</div>
                            {entry.link_description && <div className="link-desc">{entry.link_description}</div>}
                        </div>
                    </a>
                )}

                {/* Small source link button — for bare URLs without rich preview data */}
                {entry.link_url && !isGif && !entry.link_title && (
                    <a
                        href={entry.link_url}
                        target="_blank"
                        rel="noopener noreferrer"
                        className="source-link-btn"
                    >
                        🔗 {externalHost || 'Source'}
                    </a>
                )}

                {/* Quoted Post */}
                {entry.quoted_post && (
                    <FeedEntryCard entry={entry.quoted_post} isQuote={true} resolveMediaPath={resolveMediaPath} mediaDir={mediaDir} />
                )}
            </div>

            {/* Media — placed OUTSIDE .feed-entry-body as direct card child
                so it naturally fills card width without negative margin hacks */}
            {hasMedia && (
                <FeedMedia
                    mediaSources={mediaSources}
                    thumbnailSources={thumbnailSources}
                    mediaKinds={entry.media_kinds}
                    mediaMimes={entry.media_mimes}
                    itemType={entry.item_type}
                    mediaDir={mediaDir}
                />
            )}

            {/* Engagement Action Bar — React · Comment · Repost · Share */}
            {!isQuote && (
                <EngagementBar
                    isInteractive={isInteractive}
                    source={entry.source}
                    liked={liked}
                    likeCount={isForumPost ? upvoteCount : likeCount}
                    replyOpen={replyOpen}
                    replyCount={entry.reply_count}
                    reposted={reposted}
                    repostCount={repostCount}
                    repostMenuOpen={repostMenuOpen}
                    threadOpen={threadOpen}
                    onLike={isForumPost ? handleForumPostVote : handleLike}
                    downvoted={downvoted}
                    onDownvote={handleDownvote}
                    onReplyToggle={handleReplyToggle}
                    onRepostClick={handleRepostClick}
                    onDirectRepost={handleDirectRepost}
                    onQuoteRepost={handleQuoteRepost}
                    onThreadToggle={handleThreadToggle}
                    onShareClick={handleShareClick}
                    upvoteCount={isForumPost ? upvoteCount : undefined}
                    downvoteCount={isForumPost ? downvoteCount : undefined}
                />
            )}

            {/* Inline Reply Compose */}
            {replyOpen && isInteractive && !isQuote && (
                <ReplyCompose
                    parentUri={resolveAtUri(entry)}
                    parentCid={getCid()}
                    rootUri={resolveAtUri(entry)}
                    rootCid={getCid()}
                    replyToHandle={entry.author_handle || 'unknown'}
                    onReplySent={handleReplySent}
                    onCancel={() => setReplyOpen(false)}
                />
            )}

            {/* Thread / Replies */}
            {!isQuote && (
                <ThreadReplies
                    threadOpen={threadOpen}
                    threadLoading={threadLoading}
                    threadReplies={threadReplies}
                />
            )}

            {/* Owner Replies – your comments on this post, rendered as full interactive cards */}
            {entry.owner_replies && entry.owner_replies.length > 0 && !isQuote && (
                <div className="owner-replies">
                    {entry.owner_replies.map(reply => (
                        <div key={reply.id} className="owner-reply-wrapper">
                            <FeedEntryCard
                                entry={reply}
                                resolveMediaPath={resolveMediaPath}
                                mediaDir={mediaDir}
                                onEntryUpdated={onEntryUpdated}
                            />
                        </div>
                    ))}
                </div>
            )}

            {/* Multi-Platform Repost Modal */}
            {repostModalOpen && (
                <RepostModal
                    entry={entry}
                    onClose={() => setRepostModalOpen(false)}
                    onReposted={(uri) => {
                        setReposted(true);
                        setRepostCount(c => c + 1);
                        if (uri) setRepostUri(uri);
                        setRepostModalOpen(false);
                    }}
                />
            )}

            {/* Quote Repost Modal (legacy Bluesky-only deep quote flow) */}
            {quoteModalOpen && createPortal(
                <QuoteRepostModal
                    originalEntry={entry}
                    onClose={() => setQuoteModalOpen(false)}
                    onQuoted={(result) => {
                        console.log('Quote posted:', result);
                        setQuoteModalOpen(false);
                    }}
                />,
                document.body
            )}

            {/* Audience Drawer */}
            {drawerOpen && (
                <AudienceDrawer
                    itemId={entry.id}
                    shareHistory={shareHistory}
                    syndicatedUris={syndicatedUris}
                    onClose={() => setDrawerOpen(false)}
                    onUpdated={handleAudienceUpdated}
                />
            )}
        </div>
    );
}

/**
 * Memoized public feed card component.
 *
 * Cross-system notes:
 * - Receives normalized `FeedEntry` records from feed hooks/store orchestration layers.
 * - Triggers backend command pathways through child action handlers (`invoke()` usage inside).
 * - Uses conservative memo guards to reduce re-render churn in high-volume feed lists.
 */
export const FeedEntryCard = React.memo(FeedEntryCardInner, (prev, next) => {
    return (
        prev.entry.id === next.entry.id &&
        prev.entry.timestamp === next.entry.timestamp &&
        prev.entry.viewer_like === next.entry.viewer_like &&
        prev.entry.viewer_repost === next.entry.viewer_repost &&
        prev.entry.like_count === next.entry.like_count &&
        prev.entry.repost_count === next.entry.repost_count &&
        prev.entry.reply_count === next.entry.reply_count &&
        prev.isQuote === next.isQuote &&
        !!prev.onDelete === !!next.onDelete
    );
});

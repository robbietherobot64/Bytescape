import { useState, useEffect, useCallback, useRef } from 'react';
import Hls from 'hls.js';
import type { EmbedInfo, FeedPost, GroupRef, MediaAttachment } from '../utils/api';
import { isStoryQuoteUri, api, feedApi, groupsApi, muteApi, interactionFailedToast } from '../utils/api';
import { commentCountLabel } from '../utils/commentCount';
import { authorNameSlot } from '../utils/authorName';
import { communityContext } from '../utils/community';
import { replyPrefillText } from '../utils/replyPrefill';
import { formatSourceBadgeLabel } from '../utils/formatSource';
import { useLiveCounts, type LiveCountEntry } from '../utils/useLiveCounts';
import StoryPreviewCard from './stories/StoryPreviewCard';
import PostChips from './PostChips';
import SafeMarkdown from './SafeMarkdown';
import MediaLightbox from './MediaLightbox';
import AuthorHoverCard from './AuthorHoverCard';

const API = window.location.hostname === 'localhost' ? 'http://localhost:8080' : '';

export interface CommentItem {
  id: string;
  author_handle: string;
  author_avatar: string | null;
  content: string;
  created_at: string;
  parent_id: string | null;
  media?: MediaAttachment[];
  embeds?: EmbedInfo[];
  likes_count: number;
  reaction_counts?: Record<string, number>;
  user_reaction?: string;
  upvotes?: number;
  downvotes?: number;
  my_vote?: string | null;
  author_url?: string | null;
  author_following?: boolean;
  author_resolved?: boolean;
  /** Set by `apply_comment_nsfw_policy` under Blur (no comment-blur UI yet;
   *  Exclude drops the row server-side, Show clears the flag). */
  nsfw?: boolean;
}

function normalizeSource(source: string): string {
  return source.split('|')[0] || source;
}

/**
 * Author navigation shared by the card header and the lightbox header: the
 * remote profile URL when the feed carries one, else the in-app profile
 * screen via the `bytescape:viewProfile` event.
 */
export function openAuthorProfile(post: FeedPost): void {
  if (post.author_url) {
    window.open(post.author_url, '_blank');
  } else {
    window.dispatchEvent(new CustomEvent('bytescape:viewProfile', {
      detail: { handle: post.author.handle, source: post.source },
    }));
  }
}

/**
 * CR-8: when a reaction fails because the account's Mastodon grant is stale,
 * the server answers 403 with a "re-link" message naming the fix. Surface that
 * message verbatim (styled error toast) instead of the generic interaction
 * failure literal; returns null for any other failure.
 */
export function reactionErrorToastMessage(e: unknown): string | null {
  let msg = '';
  if (e && typeof e === 'object' && 'message' in e) {
    msg = String(e.message ?? '');
  }
  return /re-link/i.test(msg) ? msg : null;
}

/**
 * The instruction-focused re-link prompt (CR-8; identity-graph Phase 2 for
 * follows): the server names the fix ("re-link your Mastodon account…"), we
 * show it verbatim as a styled toast. Shared by reactions and follow actions.
 */
export function relinkToast(message: string) {
  const toast = document.createElement('div');
  toast.textContent = message;
  toast.style.cssText = 'position:fixed;bottom:20px;left:50%;transform:translateX(-50%);background:#c0392b;color:#fff;padding:10px 20px;border-radius:8px;z-index:9999;font-size:14px;';
  document.body.appendChild(toast);
  setTimeout(() => toast.remove(), 6000);
}

/** Server error envelope `{ error, message }` → the message to act on. */
async function serverErrorMessage(res: Response, fallback: string): Promise<string> {
  try {
    const j: unknown = await res.json();
    if (j && typeof j === 'object') {
      if ('message' in j && typeof j.message === 'string') return j.message;
      if ('error' in j && typeof j.error === 'string') return j.error;
    }
  } catch {}
  return fallback;
}

function CommentFollow({ handle, source, following }: { handle: string; source: string; following: boolean }) {
  const [isFollowing, setIsFollowing] = useState(following);
  const [busy, setBusy] = useState(false);
  const toggle = async (e: React.MouseEvent) => {
    e.stopPropagation();
    if (busy) return;
    setBusy(true);
    const prev = isFollowing;
    setIsFollowing(!prev);
    try {
      const token = localStorage.getItem('bytescape_token');
      const res = await fetch(`${API}/api/feed/${prev ? 'unfollow' : 'follow'}`, {
        method: 'POST',
        headers: {
          'Authorization': `Bearer ${token}`,
          'Content-Type': 'application/json',
        },
        body: JSON.stringify({ handle, source: normalizeSource(source) }),
      });
      if (!res.ok) {
        throw new Error(await serverErrorMessage(res, 'follow failed'));
      }
      // Server truth when it speaks: 'following'/'already_following' confirm
      // the follow, 'none' confirms the undo. 'pending' (locked accounts)
      // keeps the optimistic toggle — the request was made and a second
      // click cancels it via unfollow.
      const data = await res.json().catch(() => null);
      if (data?.status === 'following' || data?.status === 'already_following') {
        setIsFollowing(true);
      } else if (data?.status === 'none') {
        setIsFollowing(false);
      }
    } catch (e) {
      setIsFollowing(prev);
      const relink = reactionErrorToastMessage(e);
      if (relink) {
        relinkToast(relink);
      } else {
        // Never swallow the failure: a silently-reverting button reads as
        // "the click does nothing" (owner bug).
        interactionFailedToast();
      }
    } finally {
      setBusy(false);
    }
  };
  return (
    <button
      className={`comment-follow${isFollowing ? ' following' : ''}`}
      onClick={toggle}
      disabled={busy}
    >
      {isFollowing ? '✓ Following' : '+ Follow'}
    </button>
  );
}

export function FollowButton({ post }: { post: FeedPost }) {
  const [status, setStatus] = useState<'none' | 'pending' | 'following'>(
    post.follow_pending ? 'pending' : post.is_following ? 'following' : 'none'
  );
  const [loading, setLoading] = useState(false);

  const handleFollow = async () => {
    const prev = status;
    setStatus('pending');
    setLoading(true);
    try {
      const token = localStorage.getItem('bytescape_token');
      const res = await fetch(`${API}/api/feed/follow`, {
        method: 'POST',
        headers: {
          'Authorization': `Bearer ${token}`,
          'Content-Type': 'application/json',
        },
        body: JSON.stringify({
          handle: post.author.handle,
          source: normalizeSource(post.source),
        }),
      });
      if (!res.ok) {
        throw new Error(await serverErrorMessage(res, 'follow failed'));
      }
      const data = await res.json();
      setStatus(data.status === 'already_following' ? 'following' : data.status || 'pending');
    } catch (e) {
      setStatus(prev);
      const relink = reactionErrorToastMessage(e);
      if (relink) {
        relinkToast(relink);
      } else {
        interactionFailedToast();
      }
    } finally {
      setLoading(false);
    }
  };

  const handleUnfollow = async () => {
    const prev = status;
    setStatus('none');
    setLoading(true);
    try {
      const token = localStorage.getItem('bytescape_token');
      const res = await fetch(`${API}/api/feed/unfollow`, {
        method: 'POST',
        headers: {
          'Authorization': `Bearer ${token}`,
          'Content-Type': 'application/json',
        },
        body: JSON.stringify({
          handle: post.author.handle,
          source: normalizeSource(post.source),
        }),
      });
      if (!res.ok) {
        throw new Error(await serverErrorMessage(res, 'unfollow failed'));
      }
      const data = await res.json();
      setStatus(data.status || 'none');
    } catch (e) {
      setStatus(prev);
      const relink = reactionErrorToastMessage(e);
      if (relink) {
        relinkToast(relink);
      } else {
        interactionFailedToast();
      }
    } finally {
      setLoading(false);
    }
  };

  const baseBtnStyle = {
    borderRadius: 4,
    padding: '2px 8px',
    fontSize: 11,
    cursor: loading ? 'wait' as const : 'pointer' as const,
    whiteSpace: 'nowrap' as const,
    border: 'none',
  };

  if (status === 'following') {
    return (
      <button
        className="post-follow-btn"
        onClick={(e) => { e.stopPropagation(); handleUnfollow(); }}
        disabled={loading}
        style={{
          ...baseBtnStyle,
          background: 'var(--surface-hover, #333)',
          color: 'var(--text-secondary, #999)',
        }}
      >
        {loading ? '...' : 'Following'}
      </button>
    );
  }

  if (status === 'pending') {
    return (
      <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
        <span style={{ fontSize: 11, color: 'var(--text-secondary, #999)' }}>Pending...</span>
        <button
          className="post-follow-btn"
          onClick={(e) => { e.stopPropagation(); handleUnfollow(); }}
          disabled={loading}
          style={{
            ...baseBtnStyle,
            background: 'none',
            border: '1px solid var(--border-color, #444)',
            color: 'var(--text-secondary, #999)',
          }}
        >
          {loading ? '...' : 'Cancel Request'}
        </button>
      </span>
    );
  }

  return (
    <button
      className="post-follow-btn"
      onClick={(e) => { e.stopPropagation(); handleFollow(); }}
      disabled={loading}
      style={{
        ...baseBtnStyle,
        background: 'none',
        border: '1px solid var(--accent)',
        color: 'var(--accent)',
      }}
    >
      {loading ? '...' : '+ Follow'}
    </button>
  );
}

/**
 * The community's own follow control (groups API: POST /api/groups/follow,
 * DELETE ?actor_id=) — shared by the round-10 card header and the lightbox
 * header.
 */
export function CommunityFollowButton({
  actorId,
  label,
  onFollowChange,
}: {
  actorId: string;
  /** Community name/title hint for the subscription label. */
  label: string;
  onFollowChange?: (following: boolean) => void;
}) {
  const [following, setFollowing] = useState(false);
  const [busy, setBusy] = useState(false);
  const toggle = async (e: React.MouseEvent) => {
    e.stopPropagation();
    if (busy || !actorId) return;
    setBusy(true);
    try {
      const resp = following
        ? await groupsApi.unfollow(actorId)
        : await groupsApi.follow(actorId, label);
      setFollowing(resp.following);
      onFollowChange?.(resp.following);
    } catch {
      interactionFailedToast();
    } finally {
      setBusy(false);
    }
  };
  return (
    <button
      className={`group-follow-btn${following ? ' following' : ''}`}
      onClick={toggle}
      disabled={busy}
      title={following ? 'Unfollow this community' : 'Follow this community'}
    >
      {following ? '✓ Subscribed' : '+ Follow'}
    </button>
  );
}

export default function PostCard({
  post,
  currentUserHandle,
  hideHeader,
  hideMedia,
  forceExpanded,
  group,
  onFollowChange,
}: {
  post: FeedPost;
  currentUserHandle?: string;
  hideHeader?: boolean;
  hideMedia?: boolean;
  forceExpanded?: boolean;
  /** Community context for group posts (falls back to `post.group`). */
  group?: GroupRef;
  /** Community follow-state changes (the source line's Follow control). */
  onFollowChange?: (following: boolean) => void;
}) {
  const [nsfwRevealed, setNsfwRevealed] = useState(false);
  const time = formatTime(post.created_at);
  const isLong = post.content_type === 'long';
  // Use backend is_own field if available, otherwise fall back to handle comparison
  const isOwnPost = post.is_own ?? (() => {
    const ownHandle = currentUserHandle ? currentUserHandle.replace(/^@+/, '').toLowerCase() : null;
    const postHandle = post.author.handle ? post.author.handle.replace(/^@+/, '').toLowerCase() : null;
    return ownHandle && postHandle && (
      ownHandle === postHandle ||
      postHandle.startsWith(ownHandle + '@') ||
      ownHandle.startsWith(postHandle + '@')
    );
  })();
  const hasYouTube = post.embeds.some(e => e.kind === 'youtube' || isYtVideo(e.url))
    || isYtVideo(post.content);
  const hasSoundCloud = post.embeds.some(e => e.kind === 'soundcloud' || isSoundCloudUrl(e.url))
    || isSoundCloudUrl(post.content);
  const hasBandcamp = post.embeds.some(e => e.kind === 'bandcamp' || isBandcampUrl(e.url))
    || isBandcampUrl(post.content);
  const hasLinkEmbeds = post.embeds.some(e => !['youtube', 'soundcloud', 'bandcamp', 'quote'].includes(e.kind));
  const [lightboxIndex, setLightboxIndex] = useState<number | null>(null);
  const [expanded, setExpanded] = useState(forceExpanded ?? false);
  // Expandable body (item 6): clamp long bodies to a few lines with a fade +
  // "More" control; expanded shows clean full text (no fade). Overflow is
  // measured so short posts never show the control.
  const [bodyExpanded, setBodyExpanded] = useState(forceExpanded ?? false);
  const [bodyClamped, setBodyClamped] = useState(false);
  const bodyInnerRef = useRef<HTMLDivElement | null>(null);
  useEffect(() => {
    const el = bodyInnerRef.current;
    if (!el) return;
    // Compare full scroll height against the collapsed clamp height (5 lines).
    const clampPx = 5 * 21; // line-height 1.5 * 14px ≈ 21px per line
    setBodyClamped(el.scrollHeight > clampPx + 4);
  }, [post.content]);
  const groupRef = group ?? post.group;
  // Group cards render NO heart element in the interaction row (owner
  // 2026-11-24): hearts live only through the picker, whose ❤️ count reads
  // EXPLICIT picks (`localCounts['❤️']`) — never `likes_count`/`likeDelta`.
  const isGroup = !!groupRef;
  const [selectedEmoji, setSelectedEmoji] = useState(post.user_reaction || '');
  const [likeDelta, setLikeDelta] = useState(0);
  const [localCounts, setLocalCounts] = useState<Record<string, number>>(post.reaction_counts || {});
  // Live counts (gh-25): the last `likes_count` a /api/counts poll delivered.
  // Until the first poll lands, the heart renders `post.likes_count + likeDelta`
  // (load-time snapshot + in-session deltas); afterwards the poll value is the
  // base and in-session toggles adjust it directly.
  const [serverLikes, setServerLikes] = useState<number | null>(null);
  // In-handler mirror of `serverLikes`: async handlers must read the LIVE
  // polled value, not the closure's render-time snapshot (a poll can land
  // while a reaction request is in flight).
  const serverLikesRef = useRef<number | null>(null);
  const [pickerOpen, setPickerOpen] = useState(false);
  const [resharing, setResharing] = useState(false);
  const [shareOpen, setShareOpen] = useState(false);
  const [shareComment, setShareComment] = useState('');
  const [shareSuccess, setShareSuccess] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [muting, setMuting] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);

  // Live counts (gh-25): subscribe this post's uri (post.id IS the uri) to the
  // shared ~4s /api/counts poll. Every entry is fresher source truth: fold it
  // in wholesale — fetch failures never reach here (the hook swallows them),
  // so displayed counts converge and are never clobbered.
  useLiveCounts(post.id, (entry: LiveCountEntry) => {
    if (typeof entry.likes_count === 'number') {
      serverLikesRef.current = entry.likes_count;
      setServerLikes(entry.likes_count);
    }
    if (entry.reaction_counts) {
      const next: Record<string, number> = { ...entry.reaction_counts };
      // Group 👍/👎 chips read `localCounts`; expose the vote fold through the
      // optional upvote/downvote fields with the same fold the vote handler
      // uses, so chips stay correct whether or not the map carries 👍/👎.
      if (isGroup && typeof entry.upvotes === 'number') {
        if (entry.upvotes > 0) next['👍'] = entry.upvotes; else delete next['👍'];
      }
      if (isGroup && typeof entry.downvotes === 'number') {
        if (entry.downvotes > 0) next['👎'] = entry.downvotes; else delete next['👎'];
      }
      // The poll is server truth: record it for optimistic revert/absorb.
      truthCountsRef.current = { ...next };
      setLocalCounts(next);
    } else if (isGroup && (typeof entry.upvotes === 'number' || typeof entry.downvotes === 'number')) {
      // Vote-only entry (no reaction map): keep live emoji picks, fold votes.
      setLocalCounts(prev => {
        const next = { ...prev };
        if (typeof entry.upvotes === 'number') {
          if (entry.upvotes > 0) next['👍'] = entry.upvotes; else delete next['👍'];
        }
        if (typeof entry.downvotes === 'number') {
          if (entry.downvotes > 0) next['👎'] = entry.downvotes; else delete next['👎'];
        }
        return next;
      });
      const tNext = { ...truthCountsRef.current };
      if (typeof entry.upvotes === 'number') {
        if (entry.upvotes > 0) tNext['👍'] = entry.upvotes; else delete tNext['👍'];
      }
      if (typeof entry.downvotes === 'number') {
        if (entry.downvotes > 0) tNext['👎'] = entry.downvotes; else delete tNext['👎'];
      }
      truthCountsRef.current = tNext;
    }
  });

  const isLemmy = post.source.startsWith('lemmy');

  // Close menu on outside click
  useEffect(() => {
    if (!menuOpen) return;
    const handler = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
      }
    };
    document.addEventListener('mousedown', handler);
    return () => document.removeEventListener('mousedown', handler);
  }, [menuOpen]);

  // Group posts (Lemmy/PieFed) carry a title line above the body — the
  // unified card anatomy renders it as its own row for every group source.
  const isTitleBody = isLemmy || post.source.startsWith('piefed') || !!groupRef;
  let lemmyTitle = '';
  let bodyContent = post.content;
  if (isTitleBody) {
    const lines = post.content.split('\n');
    lemmyTitle = lines[0] || '';
    const metaLine = lines[1] || '';
    const metaCommunity = metaLine.match(/c\/(\S+)/)?.[1] || '';
    // Skip the legacy meta line only when it is actually there — never drop
    // the body's first line.
    bodyContent = metaCommunity ? lines.slice(2).join('\n') : lines.slice(1).join('\n');
  }
  // The body box exists for text or the embedded reshare — never as an empty
  // box under the media of a title-only group post (owner bug 3, 2026-11-23).
  const hasReshareEmbed = post.is_reshare && !!post.original_post;
  const showBodyBox = !!bodyContent.trim() || hasReshareEmbed;
  // Source line (unified group anatomy): the community the post came from,
  // with its own follow control — no regular-post equivalent exists for a
  // community follow, so it lives here (recorded in the commit). The
  // derivation is shared with the lightbox header (utils/community).
  const community = communityContext(post, groupRef);
  const communityActor = community?.actorId || '';
  const communityFollowLabel = groupRef?.title || groupRef?.name || community?.name || '';
  const openCommunity = (e: React.MouseEvent) => {
    e.stopPropagation();
    window.dispatchEvent(
      new CustomEvent('bytescape:viewCommunity', { detail: { actorId: communityActor } }),
    );
  };

  // The last reaction state the SERVER confirmed for this post. Echoed back as
  // `seen_user_reaction` so a repeat click or stale client can never flip the
  // toggle the wrong way server-side, and rendered from the response so the UI
  // never shows state the server didn't confirm.
  const lastServerReaction = useRef(post.user_reaction || '');
  // True while a reaction request for this post is in flight (serializes
  // sends; repeat clicks land in `pendingReaction` instead of being dropped).
  const reactionInFlight = useRef(false);
  // Un-sent reaction intents, FIFO. The display flips synchronously on every
  // click; `pumpReaction` drains the queue one request at a time so each
  // send toggles from fresh server truth and N clicks = N coherent toggles.
  const pendingReaction = useRef<string[]>([]);
  // SERVER truth for the counts map: updated only by the live-counts poll,
  // vote responses and reaction echoes — never by optimistic flips. Failure
  // revert and post-confirm absorb rebase the display from here.
  const truthCountsRef = useRef<Record<string, number>>({ ...(post.reaction_counts || {}) });
  // Displayed mirrors of the reaction/vote state: the baselines for
  // optimistic flips (a repeat click toggles what the user SEES, never
  // stale server truth) and for confirm deltas.
  const shownReactionRef = useRef(post.user_reaction || '');
  const shownVoteRef = useRef(post.my_vote ?? null);

  // Heart count adjustment for one toggle step. Before the first live poll
  // lands, the display is the load-time snapshot + likeDelta; afterwards the
  // polled `likes_count` is the base and toggles adjust it directly — so an
  // in-session toggle is never double-counted when the next poll arrives.
  const bumpHeart = (diff: number) => {
    if (serverLikesRef.current !== null) {
      const next = serverLikesRef.current + diff;
      serverLikesRef.current = next;
      setServerLikes(next);
    } else {
      setLikeDelta(d => d + diff);
    }
  };

  // Optimistic apply: flip the displayed reaction state NOW — every click
  // registers a visible change before any request leaves the tab. Baselines
  // are the shown* mirrors (what the user SEES), so a repeat click toggles
  // coherently even while a request is in flight.
  const applyOptimistic = (emoji: string) => {
    if (post.group && (emoji === '👍' || emoji === '👎')) {
      const want = emoji === '👍' ? 'up' : 'down';
      const seen = shownVoteRef.current;
      const nextVote = seen === want ? null : want;
      shownVoteRef.current = nextVote;
      setLocalCounts(prev => {
        const next = { ...prev };
        if (seen) {
          const k = seen === 'up' ? '👍' : '👎';
          const v = (next[k] ?? 0) - 1;
          if (v > 0) next[k] = v; else delete next[k];
        }
        if (nextVote) {
          const k = nextVote === 'up' ? '👍' : '👎';
          next[k] = (next[k] ?? 0) + 1;
        }
        return next;
      });
      return;
    }
    const shown = shownReactionRef.current;
    const want = emoji === shown ? '' : emoji;
    shownReactionRef.current = want;
    setSelectedEmoji(want);
    // Row heart: `serverLikes`/`likeDelta` on regular posts (owner rule: the
    // ❤️ row never reads reaction_counts), plus the picked emoji's count row.
    if (!isGroup) bumpHeart((want === '❤️' ? 1 : 0) - (shown === '❤️' ? 1 : 0));
    setLocalCounts(prev => {
      const next = { ...prev };
      if (shown) next[shown] = Math.max(0, (next[shown] ?? 0) - 1);
      if (want) next[want] = (next[want] ?? 0) + 1;
      return next;
    });
  };

  // Display ← server truth: the confirmed-failure revert and the
  // post-confirm absorb both land here — restore the reaction state and
  // rebase every count display on the truth refs (idempotent).
  const applyServerTruth = () => {
    const truth = lastServerReaction.current;
    const shownHeart = shownReactionRef.current === '❤️';
    const truthHeart = truth === '❤️';
    setSelectedEmoji(truth);
    shownReactionRef.current = truth;
    // Vote mirror too: the optimistic flip lives only in shownVoteRef, so a
    // failed vote must restore it from `post.my_vote` (server truth) —
    // otherwise the stale flip makes the NEXT click's toggle math and count
    // revert disagree with what stands (the chip "unselects" wrong / counts
    // jump the wrong way on the retry).
    shownVoteRef.current = post.my_vote ?? null;
    if (!isGroup) bumpHeart((truthHeart ? 1 : 0) - (shownHeart ? 1 : 0));
    setLocalCounts({ ...truthCountsRef.current });
  };

  // One serialized send. Repeat clicks are never dropped: they land in
  // `pendingReaction` and drain through pumpReaction once this settles.
  const sendReaction = async (emoji: string) => {
    try {
      // Group posts: 👍/👎 are VOTES (owner model — votes ARE reactions). A
      // click dispatches the federated AP Like/Dislike via the proven
      // ui_like/ui_dislike path; a repeat click toggles it off (Undo). The
      // standard reaction chip row renders the counts (fed by
      // `reaction_counts`, which folds the federated upvote/downvote counts).
      if (post.group && (emoji === '👍' || emoji === '👎')) {
        const my = post.my_vote;
        const want = emoji === '👍' ? 'up' : 'down';
        const vote = my === want ? 'clear' : want;
        const resp = await groupsApi.vote(post.id, vote as 'up' | 'down' | 'clear');
        // Server truth: rebuild the vote chips on top of the LIVE counts
        // state (functional base — an emoji echo applied earlier in this
        // session lives only there; the `post.reaction_counts` prop is the
        // load-time snapshot) and keep the 👍/👎 fold.
        setLocalCounts(prev => {
          const next = { ...prev };
          if (resp.upvotes > 0) next['👍'] = resp.upvotes; else delete next['👍'];
          if (resp.downvotes > 0) next['👎'] = resp.downvotes; else delete next['👎'];
          return next;
        });
        truthCountsRef.current = { ...truthCountsRef.current };
        if (resp.upvotes > 0) truthCountsRef.current['👍'] = resp.upvotes; else delete truthCountsRef.current['👍'];
        if (resp.downvotes > 0) truthCountsRef.current['👎'] = resp.downvotes; else delete truthCountsRef.current['👎'];
        // The ❤️ picker count reads `localCounts['❤️']` on group posts —
        // explicit heart picks only — so votes never move it (owner rule 1);
        // only the standing-vote echo is mirrored for the next toggle.
        post.my_vote = resp.my_vote;
        shownVoteRef.current = resp.my_vote;
        return;
      }
      const source = isLemmy ? 'lemmy' : post.source;
      // SERVER-confirmed heart state at send time: the write-through below
      // decides from truth (the optimistic flip lives only in the shown*
      // mirrors, never here).
      const prevServerHeart = lastServerReaction.current === '❤️';
      // Group ❤️ write-through (owner rule 1): a heart pick also writes an
      // upvote — one-way heart→upvote mapping. Vote FIRST so the chip ratio
      // reflects it without waiting on the AP round-trip; heart-ON only votes
      // when no upvote stands (a fresh 'up' is always safe), heart-OFF clears
      // any standing vote like any other un-pick (proper clear end-to-end,
      // NO downvote detour). Skipping a redundant up-vote also avoids the
      // server's repeat-vote retraction window. The 👍/👎 chips then rebase
      // from the vote response below.
      if (isGroup && emoji === '❤️') {
        // Heart-ON: only dispatch when no upvote stands — a fresh 'up' is
        // always safe, a repeat 'up' would hit the server's retraction
        // window and clear the just-placed vote. Heart-OFF: clear ANY
        // standing vote (proper undo end-to-end, NO downvote detour); a
        // null vote has nothing to clear.
        const needVote = prevServerHeart ? post.my_vote !== null : post.my_vote !== 'up';
        if (needVote) {
          const voteWant = prevServerHeart ? 'clear' : 'up';
          const vresp = await groupsApi.vote(post.id, voteWant);
          setLocalCounts(prev => {
            const next = { ...prev };
            if (vresp.upvotes > 0) next['👍'] = vresp.upvotes; else delete next['👍'];
            if (vresp.downvotes > 0) next['👎'] = vresp.downvotes; else delete next['👎'];
            return next;
          });
          truthCountsRef.current = { ...truthCountsRef.current };
          if (vresp.upvotes > 0) truthCountsRef.current['👍'] = vresp.upvotes; else delete truthCountsRef.current['👍'];
          if (vresp.downvotes > 0) truthCountsRef.current['👎'] = vresp.downvotes; else delete truthCountsRef.current['👎'];
          post.my_vote = vresp.my_vote;
          shownVoteRef.current = vresp.my_vote;
        }
        // Local heartbeat follows: only THIS reaction POST mints the ❤️ row —
        // the vote above queues an AP Like and bumps `like_count`, never a
        // reactions row, and its federated Like collapses into the standing
        // one via `ui_like`'s active-Like idempotency, so a vote can never
        // inflate the heart (owner rule 1). A failed vote throws before this
        // POST, aborting the whole heart pick (an upvote it didn't write
        // wouldn't stand).
      }
      // api() auto-refreshes an expired token, so a refreshable 401 recovers
      // instead of surfacing a misleading "re-link" error.
      const data = await api<{ reaction_counts?: Record<string, number>; user_reaction?: string | null; undo_queued?: boolean | null }>(`/api/feed/reaction`, {
        method: 'POST',
        body: JSON.stringify({ post_id: post.id, source, reaction: emoji, url: post.url, cid: post.cid, seen_user_reaction: lastServerReaction.current }),
      });
      // Server truth, never the optimistic flip: `user_reaction` is what now
      // actually stands (a repeat click / stale unlike resolves to a no-op).
      const before = lastServerReaction.current;
      const now = data.user_reaction ?? '';
      // Rebase on what the UI currently SHOWS: applyOptimistic already moved
      // the heart/emoji display to the clicked state, so the confirm only
      // applies the remaining difference — never a second full flip.
      const shownHeart = shownReactionRef.current === '❤️';
      lastServerReaction.current = now;
      setSelectedEmoji(now);
      shownReactionRef.current = now;
      const nowHeart = now === '❤️';
      if (!isGroup) bumpHeart((nowHeart ? 1 : 0) - (shownHeart ? 1 : 0));
      if (data.reaction_counts) {
        if (isGroup) {
          // The echo is the RAW reactions-table map: votes are NOT folded
          // in, and rows this click didn't touch may be omitted. It is
          // authoritative for every key it carries, but an omitted key that
          // isn't the emoji just picked is a live row this click never
          // touched — carry it across instead of wiping it (clicks never
          // clobber live emoji picks; the /api/counts poll still rebases
          // the whole map wholesale within its interval). The 👍/👎 ratio
          // chips are never in the echo: carry the live values across
          // (owner rule 2), same precedence as before. An omitted PICKED
          // emoji is a real clear (an un-heart returns no row) — it must
          // drop to 0, not linger from prev.
          const echo: Record<string, number> = { ...data.reaction_counts };
          setLocalCounts(prev => {
            const next: Record<string, number> = { ...prev, ...echo };
            if (prev['👍']) next['👍'] = prev['👍'];
            if (prev['👎']) next['👎'] = prev['👎'];
            if (!(emoji in echo)) delete next[emoji];
            return next;
          });
          // Counts truth takes the same merge over the TRUTH base (never an
          // optimistic row), so absorb/failure revert lands on server state.
          const tNext: Record<string, number> = { ...truthCountsRef.current, ...echo };
          if (truthCountsRef.current['👍']) tNext['👍'] = truthCountsRef.current['👍'];
          if (truthCountsRef.current['👎']) tNext['👎'] = truthCountsRef.current['👎'];
          if (!(emoji in echo)) delete tNext[emoji];
          truthCountsRef.current = tNext;
        } else {
          setLocalCounts(data.reaction_counts);
          truthCountsRef.current = { ...data.reaction_counts };
        }
      } else {
        // Echo-less response: fold the confirmed reaction change into counts
        // truth (one standing reaction per actor) so absorb never reverts a
        // confirmation the server just accepted.
        const next = { ...truthCountsRef.current };
        if (before && before !== now) next[before] = Math.max(0, (next[before] ?? 0) - 1);
        if (now && now !== before) next[now] = (next[now] ?? 0) + 1;
        truthCountsRef.current = next;
      }
      // Rebase onto server truth only when nothing else is queued — a queued
      // intent keeps its optimistic flip visible until IT settles.
      const isLast = pendingReaction.current.length === 0;
      if (isLast) applyServerTruth();
      // An un-like that dispatched nothing federated (no original to resolve):
      // say so instead of silently pretending. Local-only emojis never
      // federate, so `undo_queued: false` is expected for them. Gated on
      // `isLast` so a queued re-like isn't announced as a settled removal.
      if (isLast && data.undo_queued === false && !['😢', '😡', '👎'].includes(emoji) && !isGroup) {
        const toast = document.createElement('div');
        toast.textContent = 'Removed here, but nothing could be sent to the fediverse — the post may still show your like remotely.';
        toast.style.cssText = 'position:fixed;bottom:20px;left:50%;transform:translateX(-50%);background:#333;color:#fff;padding:10px 20px;border-radius:8px;z-index:9999;font-size:14px;';
        document.body.appendChild(toast);
        setTimeout(() => toast.remove(), 6000);
      }
    } catch (e) {
      // Confirmed failure: drop any queued intents, revert the optimistic
      // display to server truth, and surface the error — a silently
      // reverting button reads as "the click does nothing" (owner bug).
      pendingReaction.current.length = 0;
      applyServerTruth();
      const relink = reactionErrorToastMessage(e);
      if (relink) {
        relinkToast(relink);
      } else {
        interactionFailedToast();
      }
    }
  };

  // Serialized drain: one request per post at a time. Each send runs against
  // FRESH server truth (`seen_user_reaction` / `my_vote` / write-through
  // decisions read refs updated by the previous confirm), so coalesced
  // repeat clicks toggle correctly instead of racing on a stale echo. The
  // queue is FIFO — every click becomes exactly one toggle request (the
  // reaction API toggles via `seen`), so N clicks reproduce N toggles of
  // user intent in order rather than collapsing to the last one.
  const pumpReaction = () => {
    if (reactionInFlight.current) return;
    const emoji = pendingReaction.current.shift();
    if (emoji === undefined) return;
    reactionInFlight.current = true;
    void sendReaction(emoji).finally(() => {
      reactionInFlight.current = false;
      if (pendingReaction.current.length > 0) pumpReaction();
    });
  };

  // Entry point: EVERY click flips the display synchronously (no dead-click
  // guard, no disabled gate) and queues one intent behind the in-flight
  // request instead of being swallowed.
  const handleReaction = (emoji: string) => {
    applyOptimistic(emoji);
    pendingReaction.current.push(emoji);
    pumpReaction();
  };

  const handleExpand = () => {
    // The lightbox renders this card permanently expanded (owner bug: one
    // stray click on the body — text select, scroll drag, anything bubbling
    // to the article — collapsed the thread and the comments "vanished" with
    // no visible way back). forceExpanded = never toggle: the thread loads on
    // mount (PostCommentThread fetches on mount) and stays.
    if (forceExpanded) return;
    setExpanded((v) => !v);
  };

  const handleShare = async () => {
    if (resharing) return;
    setResharing(true);
    setShareSuccess(false);
    try {
      await api(`/api/posts/repost`, {
        method: 'POST',
        body: JSON.stringify({ post_id: post.id, source: post.source, url: post.url, comment: shareComment.trim() || undefined }),
      });
      setShareSuccess(true);
      setTimeout(() => { setShareOpen(false); setShareComment(''); setShareSuccess(false); }, 1200);
      window.dispatchEvent(new CustomEvent('bytescape:refreshFeed'));
    } catch {
      interactionFailedToast();
    }
    finally { setResharing(false); }
  };

  const handleDelete = async (e: React.MouseEvent) => {
    e.stopPropagation();
    if (deleting) return;
    if (!confirm('Delete this post?')) return;
    setDeleting(true);
    try {
      const token = localStorage.getItem('bytescape_token');
      const res = await fetch(`${API}/api/posts/${encodeURIComponent(post.id)}`, {
        method: 'DELETE',
        headers: { Authorization: `Bearer ${token}` },
      });
      const data = await res.json().catch(() => null);
      if (data?.deleted === true) {
        window.dispatchEvent(new CustomEvent('bytescape:refreshFeed'));
      } else if (data?.deleted === false) {
        const errMsg = Array.isArray(data.errors) ? data.errors.join('\n') : 'Remote deletion failed';
        alert(`Failed to delete:\n${errMsg}`);
      } else {
        alert('Failed to delete: unexpected server response');
      }
    } catch {
      alert('Failed to delete: network error');
    } finally { setDeleting(false); }
  };

  const handleMute = async () => {
    if (muting) return;
    setMuting(true);
    setMenuOpen(false);
    try {
      const did = post.author_external_id || null;
      const handle = post.author.handle?.replace(/^@+/, '') || null;
      await muteApi.mute(did, handle, 'mute');
      // Optimistic: remove post from feed
      window.dispatchEvent(new CustomEvent('bytescape:refreshFeed'));
      // Show toast
      const toast = document.createElement('div');
      toast.textContent = `Muted ${post.author.handle}`;
      toast.style.cssText = 'position:fixed;bottom:20px;left:50%;transform:translateX(-50%);background:#333;color:#fff;padding:10px 20px;border-radius:8px;z-index:9999;font-size:14px;';
      document.body.appendChild(toast);
      setTimeout(() => toast.remove(), 2500);
    } catch (e: any) {
      const toast = document.createElement('div');
      toast.textContent = `Failed to mute: ${e.message || 'unknown error'}`;
      toast.style.cssText = 'position:fixed;bottom:20px;left:50%;transform:translateX(-50%);background:#c0392b;color:#fff;padding:10px 20px;border-radius:8px;z-index:9999;font-size:14px;';
      document.body.appendChild(toast);
      setTimeout(() => toast.remove(), 3000);
    } finally { setMuting(false); }
  };

  // ── Media-first layout (owner round-11 rules) ───────────────────────────
  // Media-first ordering applies ONLY to posts with actual image/video
  // attachments or visual embeds (players, story previews); link previews are
  // never media-first — they render below the text. Quote/repost embeds are
  // not media either: the added text renders first and the quoted original
  // below it (owner 2026-11-20). Visual posts: media → text (subtle box) →
  // quote cards → link previews → reactions (owner flip 2026-11-21,
  // supersedes round-11 item 2's media → reactions → text). Text
  // posts: text → quote cards → link previews → reactions.
  const videoItems = post.media.filter((m) => m.mime_type?.startsWith('video'));
  const imageItems = post.media.filter((m) => !m.mime_type?.startsWith('video'));
  // Extract URLs from content ONLY if the post has no media and no embeds
  // (Bluesky/Mastodon posts already have proper embeds — don't double-render)
  const shouldExtractContentUrls = post.media.length === 0 && post.embeds.length === 0;
  const contentUrls = shouldExtractContentUrls ? extractUrls(post.content) : [];
  const contentImageUrls = contentUrls.filter((u) => /\.(gif|png|jpg|jpeg|webp)(\?|$)/i.test(u));
  // One video → AT MOST ONE preview (owner #24: "now TWO youtube previews per
  // post, only one should show"). Both YouTube buckets share a seen-set keyed
  // by extracted video id — URL variants of the same video (watch vs youtu.be,
  // duplicate og/embed entries, a URL repeated in content) collapse to one —
  // falling back to the raw URL for non-extractable entries.
  const seenYt = new Set<string>();
  const keepYtOnce = (url: string): boolean => {
    const key = extractYouTubeId(url) ?? url;
    if (seenYt.has(key)) return false;
    seenYt.add(key);
    return true;
  };
  const contentYouTubeUrls = contentUrls.filter((u) => isYtVideo(u)).filter(keepYtOnce);
  const contentBandcampUrls = contentUrls.filter(isBandcampUrl);
  const contentLinkUrls = contentUrls.filter(
    (u) => !isYtVideo(u) && !isBandcampUrl(u) && !/\.(gif|png|jpg|jpeg|webp)(\?|$)/i.test(u),
  );
  const ytEmbeds = post.embeds
    .filter((e) => e.kind === 'youtube' || isYtVideo(e.url))
    .filter((e) => keepYtOnce(e.url));
  const linkEmbeds = post.embeds
    .filter((e) => !['youtube', 'soundcloud', 'bandcamp', 'quote'].includes(e.kind))
    .filter((e) => !isYtVideo(e.url) && !isBandcampUrl(e.url));
  const quoteEmbeds = post.embeds.filter((e) => e.kind === 'quote');
  // Story preview cards are media (a reshared story IS visual content). Plain
  // quote embeds are a nested ORIGINAL, not the post's own media — they never
  // get the media-first order (owner 2026-11-20: quote/reshare renders the
  // added text first, the quoted original below it).
  const storyQuoteEmbeds = quoteEmbeds.filter((e) => isStoryQuoteUri(e.url));
  const postQuoteEmbeds = quoteEmbeds.filter((e) => !isStoryQuoteUri(e.url));
  const hasVisual =
    post.media.length > 0 ||
    ytEmbeds.length > 0 ||
    contentImageUrls.length > 0 ||
    contentYouTubeUrls.length > 0 ||
    contentBandcampUrls.length > 0 ||
    storyQuoteEmbeds.length > 0 ||
    hasSoundCloud ||
    hasBandcamp;
  const hasLinkPreviews = linkEmbeds.length > 0 || contentLinkUrls.length > 0;

  // The interaction row: trailing the card on every post (owner flip
  // 2026-11-21 — media → text → reactions on visual posts, text → quotes →
  // link previews → reactions on text posts); same live vote/comment data
  // paths in both layouts.
  const renderActions = () => (
    <div className="post-actions">
      <div className="reaction-picker" style={{ position: 'relative' }} onClick={e => e.stopPropagation()}>
        {/* Group cards (owner 2026-11-24): NO heart element in the row —
            hearts stay reachable only through the picker's ❤️ — and votes
            take the row's first slot (votes own the display): the upvote
            count always renders (even 0), the downvote only when nonzero.
            Regular cards keep the heart exactly as before. */}
        {isGroup ? (
          <>
            <button
              className="action-btn reaction-badge vote-chip"
              onClick={() => handleReaction('👍')}
              title="👍 reactions"
            >
              👍 <span className="action-count">{localCounts['👍'] ?? 0}</span>
            </button>
            {(localCounts['👎'] ?? 0) > 0 && (
              <button
                className="action-btn reaction-badge vote-chip"
                onClick={() => handleReaction('👎')}
                title="👎 reactions"
              >
                👎 <span className="action-count">{localCounts['👎']}</span>
              </button>
            )}
          </>
        ) : (
          <button
            className={`action-btn reaction-main ${selectedEmoji === '❤️' ? 'has-reaction' : ''}`}
            onClick={() => handleReaction('❤️')}
            title={selectedEmoji === '❤️' ? 'Unlike' : 'Like'}
          >
            ❤️
            <span className="action-count">{serverLikes ?? (post.likes_count + likeDelta)}</span>
          </button>
        )}
        {/* Small affordance for the full reaction picker */}
        <button
          className="action-btn reaction-badge"
          onClick={() => setPickerOpen(!pickerOpen)}
          title="Add reaction"
          style={{ fontSize: 12 }}
        >
          😊+
        </button>
        {/* Show other reacted emojis inline (regular: next to the heart;
            group: the vote chips above render 👍/👎 explicitly). */}
        {Object.entries(localCounts)
          .filter(([emoji]) => emoji !== '❤️' && !(isGroup && (emoji === '👍' || emoji === '👎')))
          .sort((a, b) => b[1] - a[1])
          .map(([emoji, count]) => (
            <button
              key={emoji}
              className="action-btn reaction-badge"
              onClick={() => handleReaction(emoji)}
              title={`${emoji} reactions`}
            >
              {emoji} <span className="action-count">{count}</span>
            </button>
          ))}
        {pickerOpen && (
          <div className="reaction-popover">
            {EMOJIS.map(emoji => {
              const count = localCounts[emoji] || 0;
              return (
                <button
                  key={emoji}
                  className={`reaction-popover-btn ${selectedEmoji === emoji ? 'selected' : ''}`}
                  onClick={() => { setPickerOpen(false); handleReaction(emoji); }}
                  title={emoji}
                >
                  <span className="popover-emoji">{emoji}</span>
                  {count > 0 && <span className="popover-count">{count}</span>}
                </button>
              );
            })}
          </div>
        )}
      </div>
      <button className="action-btn" onClick={e => { e.stopPropagation(); setShareOpen(true); }} title="Share / Reshare">
        ↗ <span className="action-count">{post.shares_count}</span>
      </button>
      {post.media.length > 0 ? (
        /* Image/video posts: comments open the post view (lightbox with the
           thread loaded inside) — owner round-11. */
        <button
          className="action-btn"
          onClick={e => { e.stopPropagation(); setLightboxIndex(0); }}
          title="Comments — opens the post view"
        >
          ↩ <span className="action-count">{post.replies_count}</span>
        </button>
      ) : (
        <button
          className="action-btn"
          onClick={e => { e.stopPropagation(); handleExpand(); }}
          title="View comments"
        >
          ↩ <span className="action-count">{post.replies_count}</span>
        </button>
      )}
      {isOwnPost && (
        <button
          className="action-btn"
          onClick={handleDelete}
          disabled={deleting}
          title="Delete post"
          style={{ color: 'var(--danger)', marginLeft: 'auto' }}
        >
          🗑
        </button>
      )}
    </div>
  );

  // Link previews — never media-first (owner round-11): below the text.
  const renderLinkPreviews = () => (
    <>
      {linkEmbeds.slice(0, 1).map((e, i) => (
        <LinkPreview key={`link-${i}`} url={e.url} title={e.title} description={e.description} thumbnail={e.thumbnail} />
      ))}
      {contentLinkUrls.slice(0, 1).map((url, i) => (
        <LinkPreview key={`ct-link-${i}`} url={url} />
      ))}
    </>
  );

  return (
    <article className={`post-card ${expanded ? 'post-card-expanded' : ''}`} onClick={handleExpand} style={{ position: 'relative' }}>
      {post.nsfw && !nsfwRevealed && (
        <button
          className="nsfw-reveal"
          onClick={(e) => { e.stopPropagation(); setNsfwRevealed(true); }}
          style={{
            position: 'absolute', inset: 0, zIndex: 10, width: '100%',
            background: 'rgba(0,0,0,0.55)', color: '#fff', border: 'none',
            fontSize: 15, fontWeight: 700, cursor: 'pointer',
          }}
        >
          ⚠️ NSFW — click to reveal
        </button>
      )}
      <div style={{ filter: post.nsfw && !nsfwRevealed ? 'blur(22px)' : 'none' }}>
      {post.is_reshare && (
        <div className="repost-banner">
          🔁 Reshared from{' '}
          <AuthorHoverCard
            handle={post.original_post?.author?.handle || 'unknown'}
            source={post.source}
            displayName={post.original_post?.author?.display_name}
            avatarUrl={post.original_post?.author?.avatar}
            isFollowing={post.original_post?.is_following}
          >
            <span style={{ textDecoration: 'underline', textUnderlineOffset: 2 }}>
              {(() => { const h = post.original_post?.author?.handle || 'unknown'; return h.startsWith('@') ? h : `@${h}`; })()}
            </span>
          </AuthorHoverCard>
        </div>
      )}
      {post.reposted_by && (
        <div className="repost-banner">
          🔁 Reposted by{' '}
          <AuthorHoverCard handle={post.reposted_by} source={post.source}>
            <span style={{ textDecoration: 'underline', textUnderlineOffset: 2 }}>
              {post.reposted_by.startsWith('@') ? post.reposted_by : `@${post.reposted_by}`}
            </span>
          </AuthorHoverCard>
        </div>
      )}
      {post.boosted_by && (
        <div className="boost-banner">
          🔄 Boosted by{' '}
          <AuthorHoverCard handle={post.boosted_by} source={post.source}>
            <span style={{ textDecoration: 'underline', textUnderlineOffset: 2 }}>
              {post.boosted_by.startsWith('@') ? post.boosted_by : `@${post.boosted_by}`}
            </span>
          </AuthorHoverCard>
        </div>
      )}

      {/* Delete button for own posts */}

      {!hideHeader && (
        <div className="post-header" style={{ flexWrap: 'wrap' }}>
          <div className="post-avatar">
            {post.author.avatar ? (
              <img src={post.author.avatar} alt="" className="post-avatar-img" />
            ) : (
              <span className="post-avatar-fallback">{post.author.handle[1]?.toUpperCase() || '?'}</span>
            )}
          </div>
          <div className="post-author-info post-author-clickable"
               onClick={(e) => {
                 e.stopPropagation();
                 openAuthorProfile(post);
               }}
               style={{ cursor: 'pointer' }}>
            {/* Group anatomy (owner round-11): the community line is the
                FIRST line of the author block, directly above the poster's
                username — one stacked header, no separate community
                frame/divider/container. */}
            {community && (
              <div className="group-post-community-row" style={{ flex: '1 0 100%', minWidth: 0, padding: 0 }}>
                <button className="group-community-handle group-link" onClick={openCommunity} title="Open community">
                  {community.label}
                </button>
                {communityActor && (
                  <CommunityFollowButton
                    actorId={communityActor}
                    label={communityFollowLabel}
                    onFollowChange={onFollowChange}
                  />
                )}
              </div>
            )}
            {(() => {
              const name = authorNameSlot(
                post.display_name || post.author.display_name,
                post.author.handle,
              );
              return name ? <span className="post-author-name">{name}</span> : null;
            })()}
            <span className="post-author-handle">{post.author.handle}</span>
            <span className="post-action-chip" title="Network this post came from">
              {formatSourceBadgeLabel(post.source)}
            </span>
            <PostChips
              sources={post.matched_sources || []}
              onOpenSource={(m) => {
                window.dispatchEvent(new CustomEvent('bytescape:openSourceView', { detail: m }));
              }}
            />
            {post.action_text && (() => {
              // Archive imports carry action_text "via {Source} archive" —
              // render those as a distinct archive badge so they don't read as
              // native Bytescape posts.
              const m = /^via (.+) archive$/i.exec(post.action_text);
              if (m) {
                return (
                  <span className="post-archive-chip" title={`Imported from a ${m[1]} data archive`}>
                    📦 {m[1]} archive
                  </span>
                );
              }
              return <span className="post-action-chip">{post.action_text}</span>;
            })()}
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            {!isOwnPost && post.author.handle && (
              <FollowButton post={post} />
            )}
            {/* Three-dot menu */}
            {!isOwnPost && (
              <div ref={menuRef} style={{ position: 'relative' }} onClick={e => e.stopPropagation()}>
                <button
                  onClick={() => setMenuOpen(!menuOpen)}
                  style={{
                    background: 'none', border: 'none', cursor: 'pointer',
                    color: 'var(--text-secondary, #999)', fontSize: 18, padding: '2px 6px',
                    borderRadius: 4, lineHeight: 1,
                  }}
                  title="More options"
                >
                  ⋯
                </button>
                {menuOpen && (
                  <div style={{
                    position: 'absolute', right: 0, top: '100%', zIndex: 100,
                    background: 'var(--bg-primary, #1a1a1a)', border: '1px solid var(--border-color, #333)',
                    borderRadius: 8, minWidth: 160, boxShadow: '0 4px 12px rgba(0,0,0,0.4)',
                    overflow: 'hidden',
                  }}>
                    <button
                      onClick={handleMute}
                      disabled={muting}
                      style={{
                        display: 'block', width: '100%', padding: '10px 14px',
                        background: 'none', border: 'none', cursor: muting ? 'wait' : 'pointer',
                        color: 'var(--text-primary, #fff)', fontSize: 13, textAlign: 'left',
                      }}
                      onMouseEnter={(e) => (e.currentTarget.style.background = 'var(--surface-hover, #333)')}
                      onMouseLeave={(e) => (e.currentTarget.style.background = 'none')}
                    >
                      🔇 {muting ? 'Muting...' : `Mute ${post.author.handle}`}
                    </button>
                  </div>
                )}
              </div>
            )}
            <span className="post-time">{time}</span>
          </div>
        </div>
      )}

      {/* Group anatomy: the post title below the header block (owner
          round-10/11: one card grammar — community line lives INSIDE the
          author header above the author line). */}
      {!hideHeader && isTitleBody && lemmyTitle && (
        <a
          className="group-post-title group-link"
          style={{ display: 'block', padding: '2px 14px 4px' }}
          href={post.url || '#'}
          target="_blank"
          rel="noopener noreferrer"
          onClick={(e) => e.stopPropagation()}
          title="Open the post on its home instance"
        >
          {lemmyTitle}
        </a>
      )}

      {!hideMedia && hasVisual && (
      <div className="post-media-block">
      {/* ═══ VISUAL MEDIA + EMBEDS — the media-first block ═══ */}
      {(
          <>
          {/* 1. Videos from media[] — click opens the shared MediaLightbox */}
          {videoItems.map((m, i) => (
            <div
              key={`vid-${i}`}
              className="post-media"
              style={{ padding: '0 14px 10px', cursor: 'pointer' }}
              onClick={(e) => {
                e.stopPropagation();
                const fullIdx = post.media.findIndex((x) => x.url === m.url);
                setLightboxIndex(fullIdx >= 0 ? fullIdx : 0);
              }}
            >
              <HlsVideo src={m.url} poster={m.thumbnail_url} />
            </div>
          ))}

          {/* 2. Images from media[] — carousel style: single cover, arrows to browse */}
          {imageItems.length > 0 && (
            <ImageCarousel
              images={imageItems}
              onExpand={(idx) => {
                const fullIdx = post.media.findIndex((x) => x.url === imageItems[idx]?.url);
                setLightboxIndex(fullIdx >= 0 ? fullIdx : 0);
              }}
            />
          )}

          {/* 3. YouTube embeds */}
          {ytEmbeds.map((e, i) => (
            <div key={`yt-${i}`} className="post-embed">
              <YouTubeEmbed url={e.url} />
            </div>
          ))}
          {/* YouTube from content (only if no embeds) */}
          {contentYouTubeUrls.map((url, i) => (
            <div key={`ct-yt-${i}`} className="post-embed">
              <YouTubeEmbed url={url} />
            </div>
          ))}

          {/* Bandcamp from content (only if no embeds) */}
          {contentBandcampUrls.map((url, i) => (
            <div key={`ct-bc-${i}`} className="post-embed">
              <BandcampEmbed url={url} />
            </div>
          ))}

          {/* 4. SoundCloud */}
          {hasSoundCloud && post.embeds.filter(e => e.kind === 'soundcloud' || isSoundCloudUrl(e.url)).map((e, i) => (
            <div key={`sc-${i}`} className="post-embed">
              <iframe src={`https://w.soundcloud.com/player/?url=${encodeURIComponent(e.url)}&color=%2300ff41&auto_play=false`}
                      className="soundcloud-embed" allow="autoplay" loading="lazy" />
            </div>
          ))}

          {/* 5. Bandcamp */}
          {hasBandcamp && post.embeds.filter(e => e.kind === 'bandcamp' || isBandcampUrl(e.url)).map((e, i) => (
            <div key={`bc-${i}`} className="post-embed">
              <BandcampEmbed url={e.url} />
            </div>
          ))}

          {/* 7. Image URLs from content (only if no media/embeds) */}
          {contentImageUrls.map((url, i) => (
            <div key={`ct-img-${i}`} className="post-media" style={{ padding: '0 14px 10px' }}>
              <img src={url} alt="" className="post-media-img" loading="lazy" style={{ width: '100%', height: 'auto', borderRadius: '8px' }} />
            </div>
          ))}

          {/* 9. Story reshares render as story-preview cards (media). Plain
              quote/repost cards render BELOW the added text — see the quote
              block after the post body. */}
          {storyQuoteEmbeds.map((_, i) => (
            <StoryPreviewCard
              key={`quote-${i}`}
              embeds={post.embeds}
              onOpenStory={(uri) => window.dispatchEvent(new CustomEvent('bytescape:openStory', { detail: uri }))}
            />
          ))}
          </>
        )}
      </div>
      )}

      {showBodyBox && (
      <div className={`post-body${hasVisual ? ' post-text-box' : ''}`}>
        <div
          ref={bodyInnerRef}
          className={`post-body-inner${bodyClamped && !bodyExpanded && !forceExpanded ? ' post-body-clamped' : ''}`}
        >
          <SafeMarkdown text={bodyContent} />
        </div>
        {/* Fade overlay exists ONLY in the collapsed state (owner: no dim
            residue when expanded). */}
        {bodyClamped && !bodyExpanded && !forceExpanded && <div className="post-body-fade" />}
        {bodyClamped && !forceExpanded && (
          <button
            className="post-body-toggle"
            onClick={(e) => { e.stopPropagation(); setBodyExpanded((v) => !v); }}
          >
            {bodyExpanded ? 'Less' : 'More'}
          </button>
        )}
        {post.is_reshare && post.original_post && (
          <div className="repost-embed">
            <div className="repost-embed-header">
              <span className="repost-icon">🔁</span>
              <AuthorHoverCard
                handle={post.original_post.author?.handle || 'unknown'}
                source={post.source}
                displayName={post.original_post.author?.display_name}
                avatarUrl={post.original_post.author?.avatar}
                isFollowing={post.original_post.is_following}
              >
                <span className="repost-author">{(() => { const h = post.original_post.author?.handle || 'unknown'; return h.startsWith('@') ? h : `@${h}`; })()}</span>
              </AuthorHoverCard>
            </div>
            <div className="repost-embed-content"><SafeMarkdown text={post.original_post.content} /></div>
            {post.original_post.media && post.original_post.media.length > 0 && (
              <div className="repost-embed-media">
                {post.original_post.media.slice(0, 4).map((m, i) => (
                  m.mime_type?.startsWith('video') ? (
                    <video key={i} src={m.url} style={{ width: 80, height: 80, objectFit: 'cover', borderRadius: 6 }} muted />
                  ) : (
                    <img key={i} src={m.url} alt={m.alt_text || ''} style={{ width: 80, height: 80, objectFit: 'cover', borderRadius: 6 }} loading="lazy" />
                  )
                ))}
              </div>
            )}
          </div>
        )}
      </div>
      )}

      {/* Quote/repost cards: the added text renders FIRST, the quoted
          original below it (owner 2026-11-20 — a quote embed is a nested
          original, never media-first content). */}
      {!hideMedia && (postQuoteEmbeds.length > 0 || post.quoted_post_uri) && (
        <>
          {postQuoteEmbeds.map((e, i) => (
            <QuotePostEmbed key={`quote-${i}`} uri={e.url} />
          ))}
          {post.quoted_post_uri && quoteEmbeds.length === 0 && (
            <QuotePostEmbed uri={post.quoted_post_uri} />
          )}
        </>
      )}

      {/* Link previews render below the text — never media-first. */}
      {!hideMedia && hasLinkPreviews && renderLinkPreviews()}

      {/* Owner flip (2026-11-21, supersedes round-11 item 2): the
          interaction row closes EVERY card — media → text (box) → quotes →
          link previews → reactions on visual posts, text → quotes → link
          previews → reactions on text posts. */}
      {renderActions()}

      {lightboxIndex !== null && post.media[lightboxIndex] && (
        <MediaLightbox
          post={post}
          group={groupRef ?? null}
          startIndex={lightboxIndex}
          onClose={() => setLightboxIndex(null)}
          currentUserHandle={currentUserHandle}
          isOwnPost={!!isOwnPost}
        />
      )}

      {shareOpen && (
        <div className="share-dialog-overlay" onClick={e => { e.stopPropagation(); setShareOpen(false); }} style={{ position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.6)', zIndex: 200, display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
          <div className="share-dialog" onClick={e => e.stopPropagation()} style={{ background: 'var(--bg-primary)', border: '1px solid var(--border-color)', borderRadius: 12, width: 520, maxWidth: '92vw', maxHeight: '90vh', overflow: 'auto', padding: 20 }}>
            <h3 style={{ margin: '0 0 12px', fontFamily: 'var(--font-retro)', fontSize: 16 }}>Share Post</h3>
            {shareSuccess ? (
              <div style={{ padding: '24px 0', textAlign: 'center', color: 'var(--accent)', fontFamily: 'var(--font-retro)' }}>Shared! ✓</div>
            ) : (
              <>
                <textarea
                  className="input-field"
                  placeholder="Add a comment (optional)..."
                  value={shareComment}
                  onChange={e => setShareComment(e.target.value)}
                  rows={3}
                  style={{ width: '100%', resize: 'vertical', marginBottom: 12, fontSize: 14 }}
                />
                <div style={{ border: '1px solid var(--border-color)', borderRadius: 8, padding: 12, background: 'var(--bg-secondary)', marginBottom: 16, opacity: 0.9 }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
                    {post.author?.avatar && <img src={post.author.avatar} alt="" style={{ width: 28, height: 28, borderRadius: '50%' }} />}
                    {(() => {
                      const name = authorNameSlot(
                        post.author?.display_name || post.display_name,
                        post.author?.handle,
                      );
                      return name ? <strong style={{ fontSize: 13 }}>{name}</strong> : null;
                    })()}
                    <span style={{ color: 'var(--text-muted)', fontSize: 12 }}>@{post.author?.handle}</span>
                  </div>
                  <p style={{ whiteSpace: 'pre-wrap', margin: 0, fontSize: 13, color: 'var(--text-secondary)' }}>{post.content}</p>
                  {post.media && post.media.length > 0 && (
                    <div style={{ display: 'flex', gap: 6, marginTop: 8, flexWrap: 'wrap' }}>
                      {post.media.slice(0, 4).map((m, i) => (
                        <div key={i} style={{ width: 80, height: 80, borderRadius: 6, overflow: 'hidden', background: '#000', flexShrink: 0 }}>
                          {m.mime_type?.startsWith('video') ? <video src={m.url} style={{ width: '100%', height: '100%', objectFit: 'cover' }} /> : <img src={m.url} alt={m.alt_text || ''} style={{ width: '100%', height: '100%', objectFit: 'cover' }} />}
                        </div>
                      ))}
                    </div>
                  )}
                </div>
                <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8 }}>
                  <button className="btn" onClick={() => { setShareOpen(false); setShareComment(''); }}>Cancel</button>
                  <button className="btn btn-primary" onClick={handleShare} disabled={resharing}>
                    {resharing ? 'Sharing...' : 'Share'}
                  </button>
                </div>
              </>
            )}
          </div>
        </div>
      )}

      {expanded && <PostCommentThread post={post} />}
      </div>
    </article>
  );
}

// The shared emoji set for the reaction picker — module scope so the post
// card's picker and the comment reaction bar draw from one list.
const EMOJIS = ['❤️', '👍', '🔥', '😄', '😂', '😮', '😢', '😡', '👎'];

/** A comment plus its display depth after parent-tree flattening. */
export interface FlatCommentRow {
  comment: CommentItem;
  depth: number;
}

/**
 * Flatten comment rows into render order with a display depth capped at 2
 * (the server walks to depth 5; the UI indents only two levels). Orphans and
 * cycle-broken chains render at depth 0. Original (server) order preserved.
 */
export function flattenCommentRows<T extends { id: string; parent_id: string | null }>(
  rows: T[],
): { comment: T; depth: number }[] {
  const byId = new Map(rows.map(r => [r.id, r]));
  const out: { comment: T; depth: number }[] = [];
  for (const row of rows) {
    let depth = 0;
    let cur = row.parent_id;
    const guard = new Set<string>([row.id]);
    // Walk ancestors while each hop exists and no cycle is detected.
    while (cur && byId.has(cur) && !guard.has(cur)) {
      guard.add(cur);
      depth += 1;
      if (depth >= 2) break; // cap display depth at 2
      cur = byId.get(cur)!.parent_id;
    }
    out.push({ comment: row, depth });
  }
  return out;
}

/**
 * Phase 2 comment interaction bar: heart (optimistic), reaction chips +
 * picker, repost-this-comment, reply-to-comment. Reuses the post card's
 * `POST /api/feed/reaction` endpoint (keyed by the comment URI) and the
 * `POST /api/posts/repost` endpoint; counts come from the server-hydrated
 * `reaction_counts`/`user_reaction` on the comment row.
 */
export function CommentReactionBar({
  comment,
  source,
  group,
  onReply,
}: {
  comment: CommentItem;
  source: string;
  /** The comment's owning group (from the parent post) — gates the 👍/👎
   *  vote branch, mirroring PostCard's group vote routing. */
  group?: GroupRef | null;
  onReply: (commentId: string) => void;
}) {
  const [counts, setCounts] = useState<Record<string, number>>(comment.reaction_counts || {});
  const [userReaction, setUserReaction] = useState<string | null>(comment.user_reaction ?? null);
  const [pickerOpen, setPickerOpen] = useState(false);
  const [resharing, setResharing] = useState(false);
  // Display mirrors (exactly what the JSX renders) and server truth — the
  // optimistic baselines read the mirrors so a repeat click mid-flight flips
  // from the SHOWN state (never a dead zero-diff click), while confirm/
  // revert land on truth. Every setCounts/setUserReaction write updates the
  // matching mirror in the same step.
  const shownRef = useRef({ counts: { ...(comment.reaction_counts || {}) }, reaction: comment.user_reaction ?? null, myVote: comment.my_vote ?? null });
  const truthRef = useRef({ counts: { ...(comment.reaction_counts || {}) }, reaction: comment.user_reaction ?? null, myVote: comment.my_vote ?? null });
  // Un-sent reaction intents, FIFO — every click becomes exactly one
  // toggle request, serialized behind the in-flight one (never swallowed).
  const pendingCommentReaction = useRef<string[]>([]);
  const reactionInFlight = useRef(false);

  // Optimistic apply — runs SYNCHRONOUSLY on every click (no guard, no
  // `disabled` gate): the display always moves, the send follows.
  const applyCommentOptimistic = (emoji: string) => {
    if (group && (emoji === '👍' || emoji === '👎')) {
      // Vote chips: toggle from the SHOWN vote (a repeat click mid-flight
      // flips back visibly instead of being swallowed).
      const shownVote = shownRef.current.myVote;
      const want = emoji === '👍' ? 'up' : 'down';
      const nextVote = shownVote === want ? null : want;
      const next = { ...shownRef.current.counts };
      if (nextVote === 'up') { next['👍'] = (next['👍'] ?? 0) + 1; next['👎'] = Math.max(0, (next['👎'] ?? 0) - 1); }
      else if (nextVote === 'down') { next['👎'] = (next['👎'] ?? 0) + 1; next['👍'] = Math.max(0, (next['👍'] ?? 0) - 1); }
      else { next['👍'] = Math.max(0, (next['👍'] ?? 0) - 1); next['👎'] = Math.max(0, (next['👎'] ?? 0) - 1); }
      shownRef.current.counts = next;
      shownRef.current.myVote = nextVote;
      setCounts(next);
      return;
    }
    // Emoji reaction: same-emoji click clears, otherwise (re)sets the
    // standing reaction.
    const shown = shownRef.current;
    const nextUser = emoji === shown.reaction ? null : emoji;
    const next = { ...shown.counts };
    if (shown.reaction) next[shown.reaction] = Math.max(0, (next[shown.reaction] ?? 0) - 1);
    if (nextUser) next[nextUser] = (next[nextUser] ?? 0) + 1;
    shown.counts = next;
    shown.reaction = nextUser;
    setCounts(next);
    setUserReaction(nextUser);
  };

  const sendCommentReaction = async (emoji: string) => {
    try {
      // Group comments: 👍/👎 are VOTES (owner model — votes ARE reactions),
      // mirroring PostCard's group vote branch: a click dispatches the
      // federated AP Like/Dislike via /api/groups/vote (works for any
      // appview_posts URI, comment rows included), a repeat click toggles it
      // off. The chip row below renders the counts folded into
      // `reaction_counts`. The clear/set decision reads TRUTH at send time —
      // a queued intent drains after the previous confirm, never on a stale
      // closure snapshot.
      if (group && (emoji === '👍' || emoji === '👎')) {
        const want = emoji === '👍' ? 'up' : 'down';
        const resp = await groupsApi.vote(comment.id, truthRef.current.myVote === want ? 'clear' : want);
        // Display: rebuild the vote chips on top of the SHOWN counts (emoji
        // picks applied optimistically live there; votes never move the ❤️
        // display — owner rule 1: heart = explicit picks only).
        const dNext = { ...shownRef.current.counts };
        if (resp.upvotes > 0) dNext['👍'] = resp.upvotes; else delete dNext['👍'];
        if (resp.downvotes > 0) dNext['👎'] = resp.downvotes; else delete dNext['👎'];
        shownRef.current.counts = dNext;
        shownRef.current.myVote = resp.my_vote;
        setCounts(dNext);
        // Server truth: same fold over the TRUTH base for revert/absorb.
        const tNext = { ...truthRef.current.counts };
        if (resp.upvotes > 0) tNext['👍'] = resp.upvotes; else delete tNext['👍'];
        if (resp.downvotes > 0) tNext['👎'] = resp.downvotes; else delete tNext['👎'];
        truthRef.current.counts = tNext;
        truthRef.current.myVote = resp.my_vote;
        return;
      }
      const data = await api<{ reaction_counts?: Record<string, number>; user_reaction?: string | null }>(
        `/api/feed/reaction`,
        {
          method: 'POST',
          body: JSON.stringify({
            post_id: comment.id,
            source,
            reaction: emoji,
            seen_user_reaction: truthRef.current.reaction ?? '',
          }),
        },
      );
      const before = truthRef.current.reaction;
      const now = data.user_reaction ?? null;
      truthRef.current.reaction = now;
      shownRef.current.reaction = now;
      setUserReaction(now);
      if (data.reaction_counts) {
        if (group) {
          // The echo is the RAW reactions-table map (votes are NOT folded
          // in). Replace would wipe the 👍/👎 ratio chips (owner rule 2), so
          // carry the live vote chips across; the echo is authoritative for
          // all other reaction-row keys (incl. ❤️).
          const echo: Record<string, number> = { ...data.reaction_counts };
          const dNext: Record<string, number> = { ...echo };
          if (shownRef.current.counts['👍']) dNext['👍'] = shownRef.current.counts['👍'];
          if (shownRef.current.counts['👎']) dNext['👎'] = shownRef.current.counts['👎'];
          shownRef.current.counts = dNext;
          setCounts(dNext);
          // Counts truth: the echo itself plus the live truth vote chips.
          const tNext: Record<string, number> = { ...echo };
          if (truthRef.current.counts['👍']) tNext['👍'] = truthRef.current.counts['👍'];
          if (truthRef.current.counts['👎']) tNext['👎'] = truthRef.current.counts['👎'];
          truthRef.current.counts = tNext;
        } else {
          setCounts(data.reaction_counts);
          shownRef.current.counts = { ...data.reaction_counts };
          truthRef.current.counts = { ...data.reaction_counts };
        }
      } else {
        // Echo-less response: fold the confirmed change into counts truth so
        // absorb never reverts a confirmation the server just accepted.
        const tNext = { ...truthRef.current.counts };
        if (before && before !== now) tNext[before] = Math.max(0, (tNext[before] ?? 0) - 1);
        if (now && now !== before) tNext[now] = (tNext[now] ?? 0) + 1;
        truthRef.current.counts = tNext;
      }
      // Rebase onto server truth only when nothing else is queued — a queued
      // intent keeps its optimistic flip visible until IT settles.
      if (pendingCommentReaction.current.length === 0) {
        setCounts({ ...truthRef.current.counts });
        setUserReaction(truthRef.current.reaction);
        shownRef.current.counts = { ...truthRef.current.counts };
        shownRef.current.reaction = truthRef.current.reaction;
      }
    } catch (e) {
      // Confirmed failure: drop any queued intent, revert the display to
      // server truth, and surface the error — a silently reverting button
      // reads as "the click does nothing" (owner bug).
      pendingCommentReaction.current.length = 0;
      setCounts({ ...truthRef.current.counts });
      setUserReaction(truthRef.current.reaction);
      shownRef.current.counts = { ...truthRef.current.counts };
      shownRef.current.reaction = truthRef.current.reaction;
      shownRef.current.myVote = truthRef.current.myVote;
      const relink = reactionErrorToastMessage(e);
      if (relink) relinkToast(relink);
      else interactionFailedToast();
    }
  };

  // Serialized drain: one request per comment at a time; queued intents
  // send FIFO after the previous confirm (each send reads fresh truth refs,
  // so N clicks reproduce N coherent toggles instead of racing on a stale
  // closure snapshot).
  const pumpCommentReaction = () => {
    if (reactionInFlight.current) return;
    const emoji = pendingCommentReaction.current.shift();
    if (emoji === undefined) return;
    reactionInFlight.current = true;
    void sendCommentReaction(emoji).finally(() => {
      reactionInFlight.current = false;
      if (pendingCommentReaction.current.length > 0) pumpCommentReaction();
    });
  };

  // Entry point: EVERY click flips the display synchronously and queues one
  // intent behind the in-flight request — no dead clicks, no swallowed taps.
  const react = (emoji: string) => {
    applyCommentOptimistic(emoji);
    pendingCommentReaction.current.push(emoji);
    pumpCommentReaction();
  };

  const handleRepost = async () => {
    if (resharing) return;
    setResharing(true);
    try {
      await api(`/api/posts/repost`, {
        method: 'POST',
        body: JSON.stringify({ post_id: comment.id, source }),
      });
      // Refresh the feed where the reposted item appears — harmless if the
      // comment bar shows no visible repost count.
      window.dispatchEvent(new CustomEvent('bytescape:refreshFeed'));
    } catch {
      interactionFailedToast();
    } finally {
      setResharing(false);
    }
  };

  const chips = Object.entries(counts).filter(([, n]) => n > 0);
  return (
    <div className="post-actions comment-actions" onClick={e => e.stopPropagation()}>
      <div className="reaction-picker" style={{ position: 'relative' }}>
        <button
          className={`action-btn reaction-main ${userReaction === '❤️' ? 'has-reaction' : ''}`}
          onClick={() => react('❤️')}
          title={userReaction === '❤️' ? 'Unlike' : 'Like'}
        >
          ❤️
          {/* Group comments: heart = explicit ❤️ picks only (owner rule 1) —
              `comment.likes_count` is vote-inflated, so never read it there. */}
          <span className="action-count">{counts['❤️'] ?? (group ? 0 : comment.likes_count)}</span>
        </button>
        <button
          className="action-btn reaction-badge"
          onClick={() => setPickerOpen(!pickerOpen)}
          title="Add reaction"
          style={{ fontSize: 12 }}
        >
          😊+
        </button>
        {chips
          .filter(([emoji]) => emoji !== '❤️')
          .sort((a, b) => b[1] - a[1])
          .map(([emoji, count]) => (
            <button
              key={emoji}
              className="action-btn reaction-badge"
              onClick={() => react(emoji)}
              title={`${emoji} reactions`}
            >
              {emoji} <span className="action-count">{count}</span>
            </button>
          ))}
        {pickerOpen && (
          <div className="reaction-popover">
            {EMOJIS.map(emoji => {
              const count = counts[emoji] || 0;
              return (
                <button
                  key={emoji}
                  className={`reaction-popover-btn ${userReaction === emoji ? 'selected' : ''}`}
                  onClick={() => {
                    setPickerOpen(false);
                    react(emoji);
                  }}
                  title={emoji}
                >
                  <span className="popover-emoji">{emoji}</span>
                  {count > 0 && <span className="popover-count">{count}</span>}
                </button>
              );
            })}
          </div>
        )}
      </div>
      <button
        className="action-btn"
        onClick={handleRepost}
        disabled={resharing}
        title="Repost this comment"
      >
        ↗
      </button>
      <button
        className="action-btn"
        onClick={() => onReply(comment.id)}
        title="Reply to this comment"
      >
        ↩
      </button>
    </div>
  );
}

/**
 * A comment's body: markdown text (same parser as post bodies) plus any image
 * URLs that live inside that text, rendered below (owner round-15: group/Lemmy
 * comment images arrive as markdown links in the content — the comment item
 * payload never carries them as `media`/`embeds`). Extraction mirrors the post
 * card's `contentImageUrls` rule and is skipped when the row has separately
 * rendered embeds, so an image never shows up twice.
 */
export function CommentBody({
  content,
  media,
  embeds,
}: {
  content: string;
  media?: unknown[];
  embeds?: unknown[];
}) {
  const hasEmbeds = (media?.length ?? 0) > 0 || (embeds?.length ?? 0) > 0;
  const images = hasEmbeds
    ? []
    : extractUrls(content)
        // `extractUrls` is greedy: it swallows markdown's closing `)` in
        // `![](url)` and sentence punctuation after a link, which would ship a
        // broken `src`. Strip only what is NOT part of the URL (a balanced
        // paren such as `wiki/Foo_(bar)` stays).
        .map(u => {
          let out = u;
          while (out.length > 0 && '.,;:!?'.includes(out[out.length - 1])) {
            out = out.slice(0, -1);
          }
          while (
            out.endsWith(')') &&
            out.split('(').length < out.split(')').length
          ) {
            out = out.slice(0, -1);
          }
          return out;
        })
        .filter(u => /\.(gif|png|jpg|jpeg|webp)(\?|$)/i.test(u));
  return (
    <div className="comment-body">
      <SafeMarkdown text={content} />
      {images.length > 0 && (
        <div style={{ display: 'flex', gap: 4, marginTop: 8, flexWrap: 'wrap' }}>
          {images.map((url, i) => (
            <img
              key={`cb-img-${i}`}
              src={url}
              alt=""
              loading="lazy"
              style={{ width: '100%', height: 'auto', borderRadius: 6 }}
            />
          ))}
        </div>
      )}
    </div>
  );
}

/**
 * The comment thread + composer — shared by the post card's expanded section
 * and the story viewer's detail panel (owner round-11: reuse the comment
 * components from regular post cards; never fork the thread). Fetches on
 * mount; the render-fast-then-hydrate re-pull loop lives here.
 */
export function PostCommentThread({ post }: { post: FeedPost }) {
  const [comments, setComments] = useState<CommentItem[] | null>(null);
  const [loadingComments, setLoadingComments] = useState(false);
  const [replyContent, setReplyContent] = useState('');
  const [replySubmitting, setReplySubmitting] = useState(false);
  const [replyTargetId, setReplyTargetId] = useState<string | null>(null);
  // Reply prefill: the target we seeded the composer with, and its prior text —
  // used to keep focus/selection right and to restore cleanly on cancel.
  const [prefillTarget, setPrefillTarget] = useState<string | null>(null);
  const prefillPrevTextRef = useRef('');
  const replyInputRef = useRef<HTMLTextAreaElement | null>(null);
  const isLemmy = post.source.startsWith('lemmy');

  const fetchComments = async () => {
    if (loadingComments) return;
    setLoadingComments(true);
    try {
      const source = post.source.startsWith('lemmy') ? 'lemmy' : post.source.startsWith('bluesky') ? 'bluesky' : post.source.startsWith('mastodon') ? 'mastodon' : post.source;
      const postId = post.source.startsWith('lemmy') ? post.id.replace('lemmy:', '') : post.id;
      // api() auto-refreshes an expired token (the raw-fetch version silently
      // rendered "No comments yet." whenever the 15-minute access token had
      // expired — a thread that loaded fine on a fresh session "never loaded"
      // on a stale one).
      const items = await api<CommentItem[]>(`/api/feed/comments?post_id=${encodeURIComponent(postId)}&source=${source}`);
      setComments(items);
      // "Render fast with placeholder, then hydrate": if any author handle
      // is a did-derived placeholder (backend spawned an async real-handle
      // resolve), re-pull the thread shortly so the real handle replaces it.
      if (items.some(c => c.author_resolved === false)) {
        window.setTimeout(() => { fetchComments(); }, 2500);
      }
    } catch {
      setComments([]);
    } finally {
      setLoadingComments(false);
    }
  };

  useEffect(() => {
    if (comments === null) fetchComments();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleReply = async () => {
    if (replySubmitting || !replyContent.trim()) return;
    setReplySubmitting(true);
    try {
      const source = isLemmy ? 'lemmy' : post.source;
      const postId = isLemmy ? post.id.replace('lemmy:', '') : post.id;
      await feedApi.reply(postId, source, replyContent.trim(), replyTargetId ?? undefined);
      setReplyContent('');
      setReplyTargetId(null);
      await fetchComments();
    } catch {
      interactionFailedToast();
    }
    finally { setReplySubmitting(false); }
  };

  return (
    <div className="post-comments" onClick={e => e.stopPropagation()}>
      <h4 className="comments-title">
        Comments ({commentCountLabel(comments ? comments.length : null, post.replies_count)})
      </h4>
      {loadingComments ? (
        <p className="comments-loading">Loading...</p>
      ) : comments && comments.length > 0 ? (
        flattenCommentRows(comments).map(({ comment: c, depth }) => (
          <div key={c.id} className={`comment-item comment-depth-${depth}`}>
            <div className="comment-header">
              {c.author_url ? (
                <a
                  className="comment-author-link"
                  href={c.author_url}
                  target="_blank"
                  rel="noopener noreferrer"
                  onClick={(e) => e.stopPropagation()}
                >
                  <strong>{c.author_handle}</strong>
                </a>
              ) : (
                // No remote profile URL in the payload — still navigate like
                // the card's author line instead of rendering dead text.
                <strong
                  className="comment-author-link"
                  style={{ cursor: 'pointer' }}
                  title="Open profile"
                  onClick={(e) => {
                    e.stopPropagation();
                    window.dispatchEvent(new CustomEvent('bytescape:viewProfile', {
                      detail: { handle: c.author_handle, source: post.source },
                    }));
                  }}
                >
                  {c.author_handle}
                </strong>
              )}
              <CommentFollow
                handle={c.author_handle}
                source={post.source}
                following={!!c.author_following}
              />
              <span className="comment-time">{formatTime(c.created_at)}</span>
            </div>
            <CommentBody content={c.content} media={c.media} embeds={c.embeds} />
            <CommentReactionBar
              comment={c}
              source={isLemmy ? 'lemmy' : post.source}
              group={post.group}
              onReply={id => setReplyTargetId(prev => {
                if (prev === id) {
                  // Re-clicking the active target cancels the reply; drop the
                  // seeded mention only if the composer still holds it.
                  if (prefillTarget === prev) {
                    const seeded = replyPrefillText(c.author_handle, prefillPrevTextRef.current, true);
                    if (seeded !== null && replyContent === seeded) setReplyContent(prefillPrevTextRef.current);
                    setPrefillTarget(null);
                  }
                  return null;
                }
                // Fresh open: prefill "@authorhandle " only when the composer
                // is empty — never clobber text the user already typed, and
                // never fabricate a missing handle.
                if (replyContent === '') {
                  const seeded = replyPrefillText(c.author_handle, replyContent, true);
                  if (seeded !== null) {
                    prefillPrevTextRef.current = replyContent;
                    setReplyContent(seeded);
                    setPrefillTarget(id);
                    requestAnimationFrame(() => {
                      const el = replyInputRef.current;
                      if (el) { el.focus(); el.setSelectionRange(seeded.length, seeded.length); }
                    });
                  }
                }
                return id;
              })}
            />
            {(() => {
              // Comment embeds (images, link cards, quotes) — the API
              // previously dropped these, leaving comments text-only.
              const cMedia = c.media ?? [];
              const cEmbeds = c.embeds ?? [];
              const videoItems = cMedia.filter((m) => m.mime_type?.startsWith('video'));
              const imageItems = cMedia.filter((m) => !m.mime_type?.startsWith('video'));
              const linkEmbeds = cEmbeds.filter((e) => e.kind === 'link');
              const quoteEmbeds = cEmbeds.filter((e) => e.kind === 'quote');
              return (
                <>
                  {videoItems.map((m, i) => (
                    <div key={`cv-${i}`} style={{ marginTop: 8 }}>
                      <HlsVideo src={m.url} poster={m.thumbnail_url} />
                    </div>
                  ))}
                  {imageItems.length > 0 && (
                    <div style={{ display: 'flex', gap: 4, marginTop: 8, flexWrap: 'wrap' }}>
                      {imageItems.slice(0, 4).map((m, i) => (
                        <img
                          key={`ci-${i}`}
                          src={m.thumbnail_url || m.url}
                          alt={m.alt_text || ''}
                          loading="lazy"
                          style={{
                            width: imageItems.length === 1 ? '100%' : '48%',
                            height: 'auto',
                            borderRadius: 6,
                            cursor: 'pointer',
                            objectFit: 'cover',
                            maxHeight: 260,
                          }}
                          onClick={() => window.open(m.url, '_blank', 'noopener')}
                        />
                      ))}
                    </div>
                  )}
                  {linkEmbeds.map((e, i) => (
                    <div key={`cl-${i}`} style={{ marginTop: 8 }}>
                      <LinkPreview url={e.url} title={e.title} description={e.description} thumbnail={e.thumbnail} />
                    </div>
                  ))}
                  {quoteEmbeds.map((e, i) => (
                    <div key={`cq-${i}`} style={{ marginTop: 8 }}>
                      <QuotePostEmbed uri={e.url} />
                    </div>
                  ))}
                </>
              );
            })()}
          </div>
        ))
      ) : (
        <p className="comments-empty">No comments yet.</p>
      )}
      <div className="comment-composer">
        <textarea
          ref={replyInputRef}
          placeholder="Write a reply..."
          value={replyContent}
          onChange={e => setReplyContent(e.target.value)}
          disabled={replySubmitting}
        />
        <button onClick={handleReply} disabled={replySubmitting || !replyContent.trim()}>
          {replySubmitting ? '...' : 'Reply'}
        </button>
      </div>
    </div>
  );
}

// ── Carousel Lightbox ────────────────────────────────────────────────────
export function YouTubeEmbed({ url }: { url: string }) {
  const id = extractYouTubeId(url);
  if (!id) return <a href={url} target="_blank" rel="noopener noreferrer">{url}</a>;
  return (
    <div className="youtube-wrapper">
      <iframe src={`https://www.youtube-nocookie.com/embed/${id}?rel=0`} className="youtube-embed"
        allow="accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture"
        allowFullScreen loading="lazy" />
    </div>
  );
}

function BandcampEmbed({ url }: { url: string }) {
  const [bc, setBc] = useState<{ id: string; kind: 'track' | 'album' } | null>(null);
  const [failed, setFailed] = useState(false);

  // Bandcamp's EmbeddedPlayer only accepts a numeric track/album id, never a
  // permalink — resolve the id via the same /api/og metadata path the link
  // preview uses (og.rs extracts bandcamp:track / bandcamp:album).
  useEffect(() => {
    let cancelled = false;
    const token = localStorage.getItem('bytescape_token');
    fetch(`${API}/api/og?url=${encodeURIComponent(url)}`, {
      headers: { Authorization: `Bearer ${token}` },
    })
      .then(r => (r.ok ? r.json() : Promise.reject()))
      .then(d => {
        if (cancelled) return;
        if (d?.bandcamp_id) setBc({ id: d.bandcamp_id, kind: d.bandcamp_kind === 'album' ? 'album' : 'track' });
        else setFailed(true);
      })
      .catch(() => { if (!cancelled) setFailed(true); });
    return () => { cancelled = true; };
  }, [url]);

  // Plain anchor while the id resolves or after failure — a working link
  // beats a broken iframe (owner 2026-11-20).
  if (failed || !bc) {
    return <a href={url} target="_blank" rel="noopener noreferrer">{url}</a>;
  }
  return (
    <iframe src={`https://bandcamp.com/EmbeddedPlayer/${bc.kind}=${bc.id}/size=large/bgcol=0a0a0a/linkcol=00ff41/tracklist=false/artwork=small/transparent=true/`}
      className="bandcamp-embed" seamless loading="lazy" />
  );
}

function extractYouTubeId(url: string): string | null {
  const patterns = [
    /(?:youtube\.com\/watch\?v=|youtu\.be\/|youtube\.com\/embed\/|music\.youtube\.com\/watch\?v=)([a-zA-Z0-9_-]{11})/,
    /youtube\.com\/shorts\/([a-zA-Z0-9_-]{11})/,
  ];
  for (const p of patterns) {
    const m = url.match(p);
    if (m) return m[1];
  }
  return null;
}

function isYouTubeUrl(url: string): boolean {
  return /youtube\.com|youtu\.be|music\.youtube\.com/.test(url);
}

// A YouTube URL only counts as an embeddable video if we can extract a video
// id (watch/shorts/youtu.be/embed). Channel, playlist-browse, and other
// youtube.com URLs fall through to LinkPreview instead (#24).
function isYtVideo(url: string): boolean {
  return isYouTubeUrl(url) && extractYouTubeId(url) !== null;
}

function isSoundCloudUrl(url: string): boolean {
  return /soundcloud\.com/.test(url);
}

function isBandcampUrl(url: string): boolean {
  return /bandcamp\.com/.test(url);
}

function extractUrls(text: string): string[] {
  const urlRe = /https?:\/\/(?:www\.)?[-a-zA-Z0-9@:%._\+~#=]{1,256}\.[a-zA-Z0-9()]{1,6}\b(?:[-a-zA-Z0-9()@:%_\+.~#?&//=]*)/g;
  return [...text.matchAll(urlRe)].map(m => m[0]);
}

function extractHandleFromUri(uri: string): string {
  try {
    const parts = uri.replace('at://', '').split('/');
    return parts[0] || uri;
  } catch {
    return uri;
  }
}

export function formatTime(iso: string): string {
  if (!iso) return '';
  try {
    const d = new Date(iso);
    const now = Date.now();
    const postTime = d.getTime();
    // If post is in the future (spam/scam with fake timestamps), show as "now"
    // but cap it so it doesn't show future dates as "now" forever
    const diff = now - postTime;
    if (diff < 0) {
      // Future-dated post — treat as "now" but don't show future dates
      return 'now';
    }
    const mins = Math.floor(diff / 60000);
    if (mins < 1) return 'now';
    if (mins < 60) return `${mins}m`;
    const hours = Math.floor(mins / 60);
    if (hours < 24) return `${hours}h`;
    const days = Math.floor(hours / 24);
    if (days < 7) return `${days}d`;
    return d.toLocaleDateString();
  } catch { return ''; }
}

export function LinkPreview({ url, title, description, thumbnail }: { url: string; title?: string; description?: string; thumbnail?: string }) {
  const [ogData, setOgData] = useState<{ title?: string; description?: string; image?: string; site_name?: string } | null>(null);
  const [loading, setLoading] = useState(!title && !thumbnail);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    if (title || thumbnail) return; // Already have data
    let cancelled = false;
    const token = localStorage.getItem('bytescape_token');
    fetch(`${API}/api/og?url=${encodeURIComponent(url)}`, {
      headers: { Authorization: `Bearer ${token}` },
    })
      .then(r => r.ok ? r.json() : Promise.reject())
      .then(d => { if (!cancelled) { setOgData(d); setLoading(false); } })
      .catch(() => { if (!cancelled) { setFailed(true); setLoading(false); } });
    return () => { cancelled = true; };
  }, [url]);

  const displayTitle = title || ogData?.title || ogData?.site_name;
  const displayDesc = description || ogData?.description;
  const displayImg = thumbnail || ogData?.image;
  const domain = (() => { try { return new URL(url).hostname.replace('www.', ''); } catch { return url; } })();

  if (loading) {
    return (
      <a href={url} target="_blank" rel="noopener noreferrer" className="post-link-card" onClick={e => e.stopPropagation()}>
        <div className="link-card-body" style={{ padding: 16, opacity: 0.5 }}>
          <strong className="link-card-title">{domain}</strong>
          <p className="link-card-desc">Loading preview...</p>
        </div>
      </a>
    );
  }

  if (failed || (!displayTitle && !displayDesc && !displayImg)) {
    return (
      <a href={url} target="_blank" rel="noopener noreferrer" className="post-link-card" onClick={e => e.stopPropagation()}>
        <div className="link-card-body" style={{ padding: 14 }}>
          <strong className="link-card-title" style={{ fontSize: 13, opacity: 0.7 }}>{domain}</strong>
          <p className="link-card-desc" style={{ fontSize: 12, opacity: 0.5, margin: '4px 0 0' }}>{url}</p>
        </div>
      </a>
    );
  }

  return (
    <a href={url} target="_blank" rel="noopener noreferrer" className="post-link-card" onClick={e => e.stopPropagation()}>
      {displayImg && <img src={displayImg} alt="" className="link-card-thumb" loading="lazy" onError={(e) => { (e.target as HTMLImageElement).style.display = 'none'; }} />}
      <div className="link-card-body">
        {displayTitle && <strong className="link-card-title">{displayTitle}</strong>}
        {displayDesc && <p className="link-card-desc">{displayDesc}</p>}
        <span style={{ fontSize: 11, color: 'var(--text-muted)', marginTop: 4, display: 'block' }}>{domain}</span>
      </div>
    </a>
  );
}

// ── HLS Video Player (for Bluesky videos) ──
export function HlsVideo({
  src,
  poster,
  className,
  style,
}: {
  src: string;
  poster?: string | null;
  /** Overrides the default `post-media-video` class (e.g. the lightbox's `mlb-video`). */
  className?: string;
  /** Overrides the default sizing inline style; omit to use the class's CSS. */
  style?: React.CSSProperties;
}) {
  const videoRef = useRef<HTMLVideoElement>(null);

  useEffect(() => {
    const video = videoRef.current;
    if (!video) return;

    if (src.endsWith('.m3u8')) {
      if (Hls.isSupported()) {
        const hls = new Hls({ enableWorker: true });
        hls.loadSource(src);
        hls.attachMedia(video);
        return () => { hls.destroy(); };
      } else if (video.canPlayType('application/vnd.apple.mpegurl')) {
        video.src = src;
      }
    } else {
      video.src = src;
    }
  }, [src]);

  return (
    <video
      ref={videoRef}
      className={className ?? 'post-media-video'}
      autoPlay
      muted
      controls
      playsInline
      loop
      poster={poster || undefined}
      style={style ?? { width: '100%', maxHeight: '600px', objectFit: 'contain', borderRadius: '8px' }}
    />
  );
}

// ── Image Carousel (single cover, arrows to browse, swipe on mobile) ──
function ImageCarousel({ images, onExpand }: { images: any[]; onExpand: (idx: number) => void }) {
  const [index, setIndex] = useState(0);
  const touchStartX = useRef<number | null>(null);

  const goPrev = (e: React.MouseEvent) => { e.stopPropagation(); setIndex(i => Math.max(0, i - 1)); };
  const goNext = (e: React.MouseEvent) => { e.stopPropagation(); setIndex(i => Math.min(images.length - 1, i + 1)); };

  const onTouchStart = (e: React.TouchEvent) => { touchStartX.current = e.touches[0].clientX; };
  const onTouchEnd = (e: React.TouchEvent) => {
    if (touchStartX.current === null) return;
    const diff = e.changedTouches[0].clientX - touchStartX.current;
    if (Math.abs(diff) > 50) {
      if (diff > 0) setIndex(i => Math.max(0, i - 1));
      else setIndex(i => Math.min(images.length - 1, i + 1));
    }
    touchStartX.current = null;
  };

  const img = images[index];

  return (
    <div className="post-media" style={{ padding: '0 14px 10px' }}>
      <div
        className="image-carousel"
        style={{ position: 'relative', borderRadius: '8px', overflow: 'hidden' }}
        onTouchStart={onTouchStart}
        onTouchEnd={onTouchEnd}
        onClick={(e) => { e.stopPropagation(); onExpand(index); }}
      >
        <img
          src={img.url}
          alt={img.alt_text || ''}
          className="post-media-img"
          loading="lazy"
          style={{ width: '100%', height: 'auto', display: 'block', cursor: 'pointer' }}
        />

        {/* Left arrow */}
        {images.length > 1 && index > 0 && (
          <button
            className="carousel-arrow carousel-prev"
            onClick={goPrev}
            style={{
              position: 'absolute', left: 8, top: '50%', transform: 'translateY(-50%)',
              background: 'rgba(0,0,0,0.6)', color: '#fff', border: 'none', borderRadius: '50%',
              width: 32, height: 32, fontSize: 18, cursor: 'pointer', display: 'flex',
              alignItems: 'center', justifyContent: 'center'
            }}
          >‹</button>
        )}

        {/* Right arrow */}
        {images.length > 1 && index < images.length - 1 && (
          <button
            className="carousel-arrow carousel-next"
            onClick={goNext}
            style={{
              position: 'absolute', right: 8, top: '50%', transform: 'translateY(-50%)',
              background: 'rgba(0,0,0,0.6)', color: '#fff', border: 'none', borderRadius: '50%',
              width: 32, height: 32, fontSize: 18, cursor: 'pointer', display: 'flex',
              alignItems: 'center', justifyContent: 'center'
            }}
          >›</button>
        )}

        {/* Counter */}
        {images.length > 1 && (
          <div style={{
            position: 'absolute', bottom: 8, right: 8,
            background: 'rgba(0,0,0,0.6)', color: '#fff',
            fontSize: 12, padding: '2px 8px', borderRadius: 12,
            fontFamily: 'var(--font-mono)'
          }}>
            {index + 1} / {images.length}
          </div>
        )}

        {/* Dots */}
        {images.length > 1 && images.length <= 8 && (
          <div style={{
            position: 'absolute', bottom: 8, left: '50%', transform: 'translateX(-50%)',
            display: 'flex', gap: 4
          }}>
            {images.map((_, i) => (
              <div key={i} style={{
                width: 6, height: 6, borderRadius: '50%',
                background: i === index ? '#fff' : 'rgba(255,255,255,0.4)'
              }} />
            ))}
          </div>
        )}
      </div>
    </div>
  );
}

// ── Quote Post Embed ──
/** AppView view-shape of a fetched quoted post — only the fields we render. */
interface QuoteAuthor {
  did?: string;
  handle?: string;
  displayName?: string;
  avatar?: string;
}
interface QuoteImage {
  fullsize?: string;
  thumb?: string;
  image?: { ref?: { $link?: string } };
}
interface QuoteEmbed {
  $type?: string;
  images?: QuoteImage[];
  video?: { ref?: { $link?: string } };
  playlist?: string;
  external?: { uri?: string; title?: string; description?: string; thumb?: string };
  /** recordWithMedia: the media half carries images / video / a link card. */
  media?: QuoteEmbed;
}

/**
 * The embed that actually holds the quoted post's media.
 *
 * A quoted post can itself be a quote-with-media (`recordWithMedia` — the
 * "10 year challenge" post that rendered text-only); its images live under
 * `embed.media.images`, not `embed.images`. Everything else is direct.
 */
function quotedMediaEmbed(embed: QuoteEmbed | undefined): QuoteEmbed | undefined {
  if (embed?.$type?.includes('recordWithMedia')) return embed.media;
  return embed;
}

export interface QuotedPostView {
  author?: QuoteAuthor;
  record?: { text?: string; labels?: { values?: Array<{ val?: string }> } };
  embed?: QuoteEmbed;
  labels?: Array<{ val?: string } | string>;
}

/** Content labels that make a post sensitive (mirrors backend NSFW_LABELS). */
const QUOTE_NSFW_LABELS = [
  'nsfw', 'porn', 'sexual', 'nudity', 'graphic-media', 'adult',
  '!warn', '!hide', '!no-unspecified',
];

/** Labels on a proxied quoted post — applied labels plus record self-labels. */
function quotedPostLabels(post: QuotedPostView): string[] {
  const vals = [
    ...(post.labels ?? []).map((l) => (typeof l === 'string' ? l : l?.val)),
    ...((post.record?.labels?.values ?? []).map((l) => l?.val)),
  ];
  return vals
    .filter((v): v is string => typeof v === 'string' && v.length > 0)
    .map((v) => v.toLowerCase());
}

function isQuotedPostView(v: unknown): v is QuotedPostView {
  return typeof v === 'object' && v !== null;
}

export function QuotePostEmbed({ uri }: { uri: string }) {
  const [quotedPost, setQuotedPost] = useState<QuotedPostView | null>(null);
  const [loading, setLoading] = useState(true);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let cancelled = false;

    // Fetch the quoted post via our server proxy (avoids CORS/rate-limit issues).
    // The endpoint resolves at:// (remote AppView, then local index) and
    // https:// (local index) URIs alike, so no scheme gate is needed here.
    const url = `${API}/api/bluesky/post?uri=${encodeURIComponent(uri)}`;

    fetch(url)
      .then((r) => (r.ok ? r.json() : Promise.reject()))
      .then((d: unknown) => {
        if (cancelled) return;
        const posts: unknown =
          d && typeof d === 'object' && 'posts' in d ? d.posts : undefined;
        const post: unknown = Array.isArray(posts) ? posts[0] : undefined;
        if (isQuotedPostView(post)) {
          setQuotedPost(post);
        } else {
          setFailed(true);
        }
        setLoading(false);
      })
      .catch(() => {
        if (!cancelled) { setFailed(true); setLoading(false); }
      });

    return () => { cancelled = true; };
  }, [uri]);

  if (loading) return <div className="quote-embed loading">Loading quoted post...</div>;
  if (failed || !quotedPost) {
    // Fallback: a safe external link to the original. The endpoint already
    // tried local resolution; if it is still unavailable, link out by scheme —
    // an at:// record maps to its bsky.app permalink, any other scheme (an
    // https:// twin or AP object) is used verbatim, never mangled by the at://
    // rewrite.
    const isAt = uri.startsWith('at://');
    const href = isAt
      ? uri.replace(/^at:\/\//, 'https://bsky.app/profile/').replace(/app\.bsky\.feed\.post\//, 'post/')
      : uri;
    return (
      <a href={href} target="_blank" rel="noopener noreferrer" className="quote-embed failed" onClick={e => e.stopPropagation()}>
        Quoted post unavailable — {isAt ? 'view on Bluesky' : 'view original'}
      </a>
    );
  }

  return <QuotePostCard quotedPost={quotedPost} />;
}

/**
 * The fetched quoted original — rendered like a normal post card: its text,
 * then its link preview card(s), then its media. Split from the
 * `QuotePostEmbed` fetch wrapper so the rendered card is directly testable.
 */
export function QuotePostCard({ quotedPost }: { quotedPost: QuotedPostView }) {
  const [enlarged, setEnlarged] = useState<string | null>(null);
  const [quoteRevealed, setQuoteRevealed] = useState(false);
  const author: QuoteAuthor = quotedPost.author ?? {};
  const record: { text?: string } = quotedPost.record ?? {};
  const embed: QuoteEmbed = quotedPost.embed ?? {};
  // A clean outer post can quote an explicitly labeled one (the 2026-11-15
  // leak: caption + quote of a `porn`-labeled video). The quoted post's own
  // labels gate its media here — never render it clear while flagged.
  const quoteFlagged = quotedPostLabels(quotedPost).some((v) => QUOTE_NSFW_LABELS.includes(v));

  // Extract all images from the quoted post. AppView returns view-form
  // embeds (direct fullsize/thumb URLs); record-form only carries blob refs.
  // A quoted quote-with-media keeps its media one level down (`embed.media`).
  const mediaEmbed = quotedMediaEmbed(embed);
  let quoteImages: string[] = [];
  if (mediaEmbed?.$type?.includes('images') && mediaEmbed.images) {
    quoteImages = mediaEmbed.images.map((img) => {
      if (img.fullsize) return img.fullsize;
      if (img.thumb) return img.thumb;
      const imgRef = img.image?.ref?.$link;
      return imgRef ? `https://cdn.bsky.app/img/feed_fullsize/plain/${author.did}/${imgRef}@jpeg` : null;
    }).filter((url): url is string => url !== null);
  }

  // Video: view-form carries the HLS playlist directly; record-form only the
  // blob ref from which the watch URL is built.
  let quoteVideoUrl: string | null = null;
  if (mediaEmbed?.$type?.includes('video')) {
    quoteVideoUrl =
      mediaEmbed.playlist ||
      (mediaEmbed.video?.ref?.$link
        ? `https://video.bsky.app/watch/${author.did}/${mediaEmbed.video.ref.$link}/playlist.m3u8`
        : null);
  }

  // External link card embedded in the quoted post
  const quoteExternal = mediaEmbed?.$type?.includes('external') ? mediaEmbed.external : null;

  // Link previews render exactly like a normal post card (owner 2026-11-20:
  // the reshared original must show its link preview card). The external
  // embed becomes a full LinkPreview; a text-only link-bearing original gets
  // its URLs extracted the same way the plain card extracts them (only when
  // the original carries no media and no embed — no double render).
  const quoteHasMedia = quoteImages.length > 0 || !!quoteVideoUrl;
  const quoteLinkUrls = (!quoteExternal && !quoteHasMedia ? extractUrls(record.text || '') : [])
    .filter((u) => !isYtVideo(u) && !/\.(gif|png|jpg|jpeg|webp)(\?|$)/i.test(u));

  const bskyProfileUrl = `https://bsky.app/profile/${author.handle || author.did}`;

  return (
    <>
    <div style={{ position: 'relative' }}>
    {quoteFlagged && !quoteRevealed && (
      <button
        className="nsfw-reveal"
        onClick={(e) => { e.stopPropagation(); setQuoteRevealed(true); }}
        style={{
          position: 'absolute', inset: 0, zIndex: 10, width: '100%',
          background: 'rgba(0,0,0,0.55)', color: '#fff', border: 'none',
          fontSize: 14, fontWeight: 700, cursor: 'pointer', borderRadius: 8,
        }}
      >
        ⚠️ NSFW — click to reveal
      </button>
    )}
    <div
      className="quote-embed"
      onClick={e => e.stopPropagation()}
      style={{ filter: quoteFlagged && !quoteRevealed ? 'blur(22px)' : 'none' }}
    >
      <a href={bskyProfileUrl} target="_blank" rel="noopener noreferrer" style={{ textDecoration: 'none', color: 'inherit' }}>
        <div className="quote-header">
          {author.avatar && <img src={author.avatar} className="quote-avatar" alt="" />}
          <span className="quote-author">{author.displayName || author.handle || 'Unknown'}</span>
          <span className="quote-handle">@{author.handle || 'unknown'}</span>
        </div>
      </a>
      <div className="quote-content"><SafeMarkdown text={record.text || ''} /></div>
      {(quoteExternal?.uri || quoteLinkUrls.length > 0) && (
        <div style={{ marginTop: 6 }} onClick={(e) => e.stopPropagation()}>
          {quoteExternal?.uri ? (
            <LinkPreview
              url={quoteExternal.uri}
              title={quoteExternal.title}
              description={quoteExternal.description}
              thumbnail={quoteExternal.thumb}
            />
          ) : (
            quoteLinkUrls.slice(0, 1).map((u, i) => <LinkPreview key={`q-link-${i}`} url={u} />)
          )}
        </div>
      )}
      {quoteImages.length > 0 && (
        <div className="quote-media">
          {quoteImages.length === 1 ? (
            <img
              src={quoteImages[0]}
              alt=""
              className="quote-media-img"
              loading="lazy"
              onClick={() => setEnlarged(quoteImages[0])}
            />
          ) : (
            <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}>
              {quoteImages.map((url, i) => (
                <img
                  key={i}
                  src={url}
                  alt=""
                  style={{ width: 'calc(50% - 2px)', height: 'auto', borderRadius: 6, objectFit: 'cover', cursor: 'zoom-in' }}
                  loading="lazy"
                  onClick={() => setEnlarged(url)}
                />
              ))}
            </div>
          )}
        </div>
      )}
      {quoteVideoUrl && (
        <div className="quote-media">
          <HlsVideo src={quoteVideoUrl} />
        </div>
      )}
    </div>
    </div>
    {enlarged && (
      <div
        onClick={() => setEnlarged(null)}
        style={{
          position: 'fixed',
          inset: 0,
          background: 'rgba(0, 0, 0, 0.88)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          zIndex: 1000,
          cursor: 'zoom-out',
        }}
      >
        <img src={enlarged} alt="" style={{ maxWidth: '92vw', maxHeight: '92vh', objectFit: 'contain' }} />
      </div>
    )}
    </>
  );
}

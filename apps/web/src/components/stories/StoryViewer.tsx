import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { CSSProperties, MutableRefObject } from 'react';
import MediaLightbox from '../MediaLightbox';
import PostChips from '../PostChips';
import SafeMarkdown from '../SafeMarkdown';
import { CommentReactionBar, flattenCommentRows, PostCommentThread, reactionErrorToastMessage, relinkToast } from '../PostCard';
import { isKnownNonVertical, truncateToLines } from './storyItems';
import { api, feedApi, interactionFailedToast, storiesApi, storyMediaUrl } from '../../utils/api';
import { replyPrefillText } from '../../utils/replyPrefill';
import type { FeedPost, StoryComment, StoryGroup, StoryItem, StoryMediaItem } from '../../utils/api';
import { formatSourceBadgeLabel } from '../../utils/formatSource';
import { authorNameSlot } from '../../utils/authorName';
import Hls from 'hls.js';

const REACTIONS = ['❤️', '🔥', '👍', '😂', '😮', '😢'];

function ageOf(iso: string): string {
  const mins = Math.max(0, Math.floor((Date.now() - new Date(iso).getTime()) / 60000));
  if (mins < 60) return `${mins}m`;
  const h = Math.floor(mins / 60);
  if (h < 24) return `${h}h`;
  return `${Math.floor(h / 24)}d`;
}

// Display/hold duration for a story item, in seconds.
function displaySecs(it: StoryItem): number {
  return it.media?.[0]?.duration || 5;
}

function StoryMedia({ authorDid, media, onEnded, videoRef, onTimeUpdate, onDims }: { authorDid: string; media: StoryMediaItem; onEnded?: () => void; videoRef: MutableRefObject<HTMLVideoElement | null>; onTimeUpdate?: (t: number, d: number) => void; onDims?: (w: number, h: number) => void }) {
  const [muted, setMuted] = useState(true);
  // Federated video moments carry a direct media URL; story records serve
  // from the PDS blob route.
  const url = media.url || storyMediaUrl(authorDid, media);

  useEffect(() => {
    const el = videoRef.current;
    if (!el) return;
    // Kick playback explicitly: for large relayed videos Chrome defers the
    // autoplay attribute well past canplay, leaving the story frozen on the
    // first frame ("never loads"). play() starts the moment data allows —
    // the element is still muted here, so autoplay policy permits it.
    const kick = () => el.play().catch(() => {});
    let hls: Hls | null = null;
    if (url.endsWith('.m3u8') && Hls.isSupported()) {
      // Synchronous construction (static import) with a REAL effect
      // cleanup: the previous async `import('hls.js').then(...)` returned
      // its cleanup from inside the promise — React never saw it — so
      // navigating between video stories stacked live Hls instances on the
      // same reused <video> element (two MediaSources fighting over one
      // element) and every story after the first rendered a black,
      // never-loading screen (#18).
      hls = new Hls();
      hls.loadSource(url);
      hls.attachMedia(el);
      el.addEventListener('loadeddata', kick);
    } else {
      // Native source (mp4, or the non-MSE fallback): no MediaSource is
      // attached to this element, so assigning src is safe.
      el.src = url;
      kick();
    }
    return () => {
      // Runs on navigation, item switches, and unmount — exactly one live
      // player per element, torn down before the next story attaches.
      el.removeEventListener('loadeddata', kick);
      hls?.destroy();
    };
  }, [url]);

  if (media.type === 'video') {
    return (
      <>
        <video
          ref={videoRef}
          className="story-media"
          // Stories start muted (Instagram/TikTok convention): unmuting
          // mid-playback without a gesture re-inits the Android audio
          // sink — audible glitch — and leaves the element outside muted
          // autoplay, so a later stall-resume can be blocked by policy
          // ("flat out does not play", #18). The sound button below is the
          // only unmute path.
          autoPlay
          preload="metadata"
          muted={muted}
          playsInline
          poster={media.thumbnail_url || undefined}
          onEnded={onEnded}
          onLoadedMetadata={(e) => onDims?.(e.currentTarget.videoWidth, e.currentTarget.videoHeight)}
          onTimeUpdate={(e) => onTimeUpdate?.(e.currentTarget.currentTime, e.currentTarget.duration || 0)}
        />
        <button
          className="story-sound-toggle"
          title={muted ? 'Unmute' : 'Mute'}
          onClick={(e) => {
            e.stopPropagation();
            const el = videoRef.current;
            if (!el) return;
            el.muted = !el.muted;
            setMuted(el.muted);
          }}
        >
          {muted ? '\u{1F507}' : '\u{1F50A}'}
        </button>
      </>
    );
  }
  return <img className="story-media" src={url} alt={media.alt || ''} onLoad={(e) => onDims?.(e.currentTarget.naturalWidth, e.currentTarget.naturalHeight)} />;
}

function StatusCardBody({ item }: { item: StoryItem }) {
  const bg = item.style?.bg;
  const style: CSSProperties = bg?.image
    ? { backgroundImage: `url(${bg.image})`, backgroundSize: 'cover', backgroundPosition: 'center' }
    : { background: bg?.color || 'linear-gradient(135deg, #0a2a0a, #003311)' };
  return (
    <div className="story-status-card" style={style}>
      {item.is_live ? (
        <div className="story-status-text">🔴 Live · started {ageOf(item.created_at)} ago</div>
      ) : (
        <div className="story-status-text"><SafeMarkdown text={item.text || '…'} /></div>
      )}
      {item.is_live && item.text && item.text !== 'Live now' && (
        <div className="story-status-title">{item.text}</div>
      )}
      {item.music_url && (item.music_url.includes('soundcloud.com') || item.music_url.includes('bandcamp.com')) && (
        item.music_url.includes('soundcloud.com') ? (
          <iframe
            className="story-music-player"
            title="music"
            width="100%"
            height="80"
            scrolling="no"
            frameBorder="no"
            src={`https://w.soundcloud.com/player/?url=${encodeURIComponent(item.music_url)}&color=%2300ff41`}
            onClick={(e) => e.stopPropagation()}
          />
        ) : (
          <a
            className="story-music-link"
            href={item.music_url}
            target="_blank"
            rel="noreferrer"
            onClick={(e) => e.stopPropagation()}
          >
            ♪ Listen on Bandcamp
          </a>
        )
      )}
      {item.music_url
        && !item.music_url.includes('soundcloud.com')
        && !item.music_url.includes('bandcamp.com') && (
        <a
          className="story-music-link"
          href={item.music_url}
          target="_blank"
          rel="noreferrer"
          onClick={(e) => e.stopPropagation()}
        >
          ▶ Watch on {hostOf(item.music_url)}
        </a>
      )}
    </div>
  );
}

function hostOf(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, '');
  } catch {
    return 'stream';
  }
}

export default function StoryViewer({
  groups,
  startGroup,
  startItem = 0,
  onClose,
}: {
  groups: StoryGroup[];
  startGroup: number;
  startItem?: number;
  onClose: () => void;
}) {
  const [gi, setGi] = useState(startGroup);
  const [ii, setIi] = useState(startItem);
  // The right-column detail panel owns ALL comment surfaces now — post-backed
  // items mount the shared PostCommentThread, story records their own comment
  // stream (owner follow-up: 'more'/comments open the same right column).
  const [comments, setComments] = useState<StoryComment[] | null>(null);
  const [commentText, setCommentText] = useState('');
  const [replyTargetId, setReplyTargetId] = useState<string | null>(null);
  // Reply prefill: the target we seeded the composer with, and its prior text —
  // used to keep focus/selection right and to restore cleanly on cancel.
  const [prefillTarget, setPrefillTarget] = useState<string | null>(null);
  const prefillPrevTextRef = useRef('');
  const replyInputRef = useRef<HTMLInputElement | null>(null);
  const [localCounts, setLocalCounts] = useState<Record<string, { like: number; repost: number; reply: number }>>({});
  const [ownReactions, setOwnReactions] = useState<Record<string, string>>({});
  const timerRef = useRef<number | null>(null);
  const mediaRef = useRef<HTMLVideoElement | null>(null);
  const activeFillRef = useRef<HTMLDivElement | null>(null);
  // Grace pause before auto-advancing a finished video — manual skip wins:
  // next()/prev() clear the pending timer before navigating.
  const advanceGraceRef = useRef<number | null>(null);
  // Swipe state (mobile): a swipe navigates AND suppresses the synthesized
  // click so the click zones can't double-skip.
  const touchXRef = useRef<number | null>(null);
  const swipedRef = useRef(false);
  // "View post" — the full post view (comments/interactions) for
  // federated video-moment items. Story mode is for browsing.
  const [fullPost, setFullPost] = useState<FeedPost | null>(null);
  // Right-column detail panel (owner round-11): full text + likes + comments
  // — the deep surface; the inline heart row is the quick surface.
  const [detailOpen, setDetailOpen] = useState(false);
  // Caption clamp + inline 'more' (owner round-11, refined): the caption is
  // measured and truncated so `text… more` is ONE inline run at the end of
  // the last visible line — the affordance is inline content inside the
  // caption block, never a sibling that displaces the story box.
  const captionRef = useRef<HTMLDivElement | null>(null);
  const captionMirrorRef = useRef<HTMLDivElement | null>(null);
  const [captionTrunc, setCaptionTrunc] = useState<string | null>(null);
  // Native like (owner round-11): heart writes through to the underlying
  // post via the same reaction API the cards use. Per-item so navigation
  // preserves each item's state.
  const [likeState, setLikeState] = useState<Map<string, { liked: boolean; delta: number }>>(new Map());
  // Optimistic queues (gh-25): every click flips the display synchronously
  // (no in-flight guard, no `disabled` gate), and intents drain one request
  // at a time — FIFO, each send reading fresh truth so N clicks = N
  // coherent toggles; a confirmed failure reverts to truth and toasts.
  const pendingLike = useRef<Array<{ uri: string; p: FeedPost }>>([]);
  const likeInFlight = useRef(false);
  const likeTruthRef = useRef<Map<string, { liked: boolean; delta: number }>>(new Map());
  // Display mirrors (exactly what the JSX renders) — optimistic flips read
  // these so a click mid-flight always registers a visible change.
  const shownLikeRef = useRef<Map<string, { liked: boolean; delta: number }>>(new Map());
  const shownOwnRef = useRef<Map<string, string>>(new Map());
  const pendingReact = useRef<Array<{ uri: string; emoji: string; likeCount: number }>>([]);
  const reactInFlight = useRef(false);
  const reactTruthRef = useRef<Map<string, { own: string; like: number }>>(new Map());

  // The active video's progress fill is written directly to the DOM here —
  // React state on timeupdate re-rendered the whole viewer ~4x/sec and
  // contended with video decode (#18).
  const handleTime = useCallback((t: number, d: number) => {
    const el = activeFillRef.current;
    if (!el || d <= 0) return;
    el.style.width = `${Math.min(100, (t / d) * 100)}%`;
  }, []);

  // Clicking the story (media or letterbox) pauses/resumes.
  const togglePlayPause = () => {
    const el = mediaRef.current;
    if (!el) return;
    if (el.paused) el.play().catch(() => {});
    else el.pause();
  };

  // Clicking the tracker seeks within the current video item; clicking
  // another item's segment jumps to that item.
  const scrubTo = (e: React.MouseEvent<HTMLDivElement>, idx: number) => {
    if (idx !== ii) {
      setIi(idx);
      return;
    }
    const el = mediaRef.current;
    if (!el || !Number.isFinite(el.duration) || el.duration <= 0) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const frac = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    el.currentTime = frac * el.duration;
  };

  const group = groups[gi];
  const item: StoryItem | undefined = group?.items[ii];

  const countsFor = (uri: string) => {
    const l = localCounts[uri];
    return {
      like: (item && item.uri === uri ? item.like_count : 0) + (l?.like ?? 0),
      repost: (item && item.uri === uri ? item.repost_count : 0) + (l?.repost ?? 0),
      reply: (item && item.uri === uri ? item.reply_count : 0) + (l?.reply ?? 0),
    };
  };

  const next = useCallback(() => {
    // Manual skip always wins over the video-end grace advance.
    if (advanceGraceRef.current !== null) {
      window.clearTimeout(advanceGraceRef.current);
      advanceGraceRef.current = null;
    }
    setDetailOpen(false);
    if (!group) return;
    if (ii < group.items.length - 1) setIi(ii + 1);
    else if (gi < groups.length - 1) {
      setGi(gi + 1);
      setIi(0);
    } else onClose();
  }, [gi, ii, group, groups.length, onClose]);

  const prev = useCallback(() => {
    if (advanceGraceRef.current !== null) {
      window.clearTimeout(advanceGraceRef.current);
      advanceGraceRef.current = null;
    }
    setDetailOpen(false);
    if (ii > 0) setIi(ii - 1);
    else if (gi > 0) {
      const p = gi - 1;
      setGi(p);
      setIi(Math.max(0, groups[p].items.length - 1));
    }
  }, [gi, ii, groups]);

  // GH-12 playback backstop: measured dims convict media the ingest-time
  // filter could not classify (dim-less story records kept by the lenient
  // story filter). Advance exactly like a manual skip — the item never
  // plays beyond its first frame; a last-item skip closes the viewer.
  const handleMediaDims = useCallback(
    (w: number, h: number) => {
      if (isKnownNonVertical(w, h)) next();
    },
    [next],
  );

  // Auto-advance: per-item display duration (ms/1000) or default 5s; pauses
  // while comments are open. Status cards never auto-advance: they carry
  // reading/link content and the timer would close the viewer mid-click.
  useEffect(() => {
    if (!item || detailOpen) return;
    if (item.kind === 'status') return;
    // Videos advance when playback finishes (StoryMedia onEnded); images
    // and text hold for their duration or 5s.
    if (item.media?.[0]?.type === 'video') return;
    const secs = displaySecs(item);
    timerRef.current = window.setTimeout(next, secs * 1000);
    return () => {
      if (timerRef.current) window.clearTimeout(timerRef.current);
    };
  }, [item, detailOpen, next]);

  // Mark seen as items play; reset the tracker per item. Seen state feeds
  // the rail's viewed-story queue (seen rings drop their outline and move to
  // the end) — persisted via the stories seen API and broadcast immediately.
  useEffect(() => {
    if (advanceGraceRef.current !== null) {
      window.clearTimeout(advanceGraceRef.current);
      advanceGraceRef.current = null;
    }
    if (item) {
      setComments(null);
      storiesApi.seen(item.uri).catch(() => {});
      window.dispatchEvent(new CustomEvent('bytescape:storyViewed', { detail: item.uri }));
    }
  }, [item]);

  // Caption measurement (owner round-11 follow-up): a hidden mirror with the
  // caption's exact typography finds the longest run where `text… more` fits
  // the clamp height as one inline flow. Re-measured on resize and after
  // webfonts settle so the cut never clips the affordance.
  useLayoutEffect(() => {
    const text = item?.text;
    const el = captionRef.current;
    const mirror = captionMirrorRef.current;
    if (!text || !el || !mirror) {
      setCaptionTrunc(null);
      return;
    }
    const measure = () => {
      const width = el.clientWidth;
      if (width <= 0) return;
      mirror.style.width = `${width}px`;
      mirror.textContent = 'M';
      const lineH = mirror.scrollHeight;
      mirror.textContent = '';
      setCaptionTrunc(
        truncateToLines(text, (s) => {
          mirror.textContent = s;
          return mirror.scrollHeight <= 5 * lineH + 1;
        }),
      );
      mirror.textContent = '';
    };
    measure();
    window.addEventListener('resize', measure);
    document.fonts?.ready.then(measure).catch(() => {});
    return () => window.removeEventListener('resize', measure);
  }, [item?.text, item?.uri]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        // Escape peels one layer at a time: panel → full post → viewer.
        if (fullPost) {
          setFullPost(null);
          return;
        }
        if (detailOpen) {
          setDetailOpen(false);
          return;
        }
        onClose();
      }
      if (e.key === 'ArrowRight') next();
      if (e.key === 'ArrowLeft') prev();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [next, prev, onClose, fullPost, detailOpen]);

  // Any source-view request from inside the story (caption hashtag, status
  // hashtag, detail-panel hashtag, provenance chip) exits the story so the
  // FeedLayout listener can open the target feed behind it — same contract
  // as a hashtag/chip click on a regular feed post.
  useEffect(() => {
    window.addEventListener('bytescape:openSourceView', onClose);
    return () => window.removeEventListener('bytescape:openSourceView', onClose);
  }, [onClose]);

  if (!group || !item) return null;
  const counts = countsFor(item.uri);
  const authorName = authorNameSlot(group.author.display_name, group.author.handle);

  // Absorb server truth into the story reaction display (queue empty or
  // failure revert): state, display mirror, and count rebase together.
  const applyReactTruth = (uri: string) => {
    const truth = reactTruthRef.current.get(uri);
    if (!truth) return;
    shownOwnRef.current.set(uri, truth.own);
    setOwnReactions((m) => ({ ...m, [uri]: truth.own }));
    setLocalCounts((m) => ({ ...m, [uri]: { like: truth.like, repost: 0, reply: 0 } }));
  };

  const pumpReact = () => {
    if (reactInFlight.current) return;
    const intent = pendingReact.current.shift();
    if (!intent) return;
    reactInFlight.current = true;
    const { uri, emoji, likeCount } = intent;
    void (async () => {
      try {
        const res = await storiesApi.react(uri, emoji);
        const total = Object.values(res.reaction_counts || {}).reduce((a, b) => a + b, 0);
        reactTruthRef.current.set(uri, { own: res.user_reaction || '', like: total - likeCount });
        // Mid-queue confirms keep the optimistic display (more clicks are
        // already queued); only the last settled request rebases the shown UI.
        if (pendingReact.current.length === 0) applyReactTruth(uri);
      } catch (e) {
        pendingReact.current.length = 0;
        applyReactTruth(uri);
        const relink = reactionErrorToastMessage(e);
        if (relink) relinkToast(relink);
        else interactionFailedToast();
      } finally {
        reactInFlight.current = false;
        if (pendingReact.current.length > 0) pumpReact();
      }
    })();
  };

  // Instant reaction: flip the display synchronously, queue exactly one
  // request behind whatever is in flight (repeat clicks are never swallowed).
  // The server toggles echo-less clients off when the standing emoji matches
  // the payload, so the optimistic flip mirrors that contract.
  const react = (emoji: string) => {
    if (!item.can_react) return;
    const uri = item.uri;
    const likeCount = item.like_count;
    if (!reactTruthRef.current.has(uri)) reactTruthRef.current.set(uri, { own: ownReactions[uri] ?? '', like: localCounts[uri]?.like ?? 0 });
    if (!shownOwnRef.current.has(uri)) shownOwnRef.current.set(uri, ownReactions[uri] ?? '');
    const shownOwn = shownOwnRef.current.get(uri)!;
    const want = shownOwn === emoji ? '' : emoji;
    // Switch between non-like emoji is net-zero for the like delta; add +1,
    // clear -1 — same total-minus-like_count accounting the confirm uses.
    const flip = want ? (shownOwn ? 0 : 1) : -1;
    shownOwnRef.current.set(uri, want);
    setOwnReactions((m) => ({ ...m, [uri]: want }));
    setLocalCounts((m) => ({
      ...m,
      [uri]: { like: (m[uri]?.like ?? 0) + flip, repost: m[uri]?.repost ?? 0, reply: m[uri]?.reply ?? 0 },
    }));
    pendingReact.current.push({ uri, emoji, likeCount });
    pumpReact();
  };

  // Native like (owner round-11): writes through to the underlying post via
  // the same reaction API + toggle contract the cards use (the `seen` echo
  // keeps repeat clicks honest).
  const backing = item?.post;
  const likeEntry = item ? likeState.get(item.uri) : undefined;
  const liked = backing ? (likeEntry ? likeEntry.liked : backing.user_reaction === '❤️') : false;
  const likeCount = backing ? backing.likes_count + (likeEntry?.delta ?? 0) : 0;
  // Absorb the server's like truth into the display (queue empty or failure
  // revert): state map and display mirror rebase together.
  const applyLikeTruth = (uri: string) => {
    const truth = likeTruthRef.current.get(uri);
    if (!truth) return;
    shownLikeRef.current.set(uri, { ...truth });
    setLikeState((m) => {
      const next = new Map(m);
      next.set(uri, { ...truth });
      return next;
    });
  };

  const pumpLike = () => {
    if (likeInFlight.current) return;
    const intent = pendingLike.current.shift();
    if (!intent) return;
    likeInFlight.current = true;
    const { uri, p } = intent;
    // Fresh truth decides the `seen` echo, so coalesced repeat clicks toggle
    // correctly instead of racing on a stale one.
    const truthPrev = likeTruthRef.current.get(uri) ?? { liked: p.user_reaction === '❤️', delta: 0 };
    void (async () => {
      try {
        const data = await api<{ user_reaction?: string | null }>('/api/feed/reaction', {
          method: 'POST',
          body: JSON.stringify({
            post_id: p.id,
            source: p.source,
            reaction: '❤️',
            url: p.url,
            cid: p.cid,
            seen_user_reaction: truthPrev.liked ? '❤️' : '',
          }),
        });
        const now = data.user_reaction ?? '';
        likeTruthRef.current.set(uri, {
          liked: now === '❤️',
          delta: truthPrev.delta + (now === '❤️' ? 1 : 0) - (truthPrev.liked ? 1 : 0),
        });
        // Mid-queue confirms keep the optimistic display; only the last
        // settled request rebases the shown heart.
        if (pendingLike.current.length === 0) applyLikeTruth(uri);
      } catch (e) {
        pendingLike.current.length = 0;
        applyLikeTruth(uri);
        const relink = reactionErrorToastMessage(e);
        if (relink) relinkToast(relink);
        else interactionFailedToast();
      } finally {
        likeInFlight.current = false;
        if (pendingLike.current.length > 0) pumpLike();
      }
    })();
  };

  // Instant like: flip the heart synchronously (no in-flight guard, no
  // `disabled` gate), queue exactly one request behind whatever is in flight.
  const toggleLike = () => {
    const p = item?.post;
    if (!p || !item) return;
    const uri = item.uri;
    if (!likeTruthRef.current.has(uri)) likeTruthRef.current.set(uri, { liked: p.user_reaction === '❤️', delta: 0 });
    if (!shownLikeRef.current.has(uri)) {
      const entry = likeState.get(uri);
      shownLikeRef.current.set(uri, entry ? { ...entry } : { liked: p.user_reaction === '❤️', delta: 0 });
    }
    const shown = shownLikeRef.current.get(uri)!;
    const want = !shown.liked;
    const next = { liked: want, delta: shown.delta + (want ? 1 : 0) - (shown.liked ? 1 : 0) };
    shownLikeRef.current.set(uri, next);
    setLikeState((m) => {
      const n = new Map(m);
      n.set(uri, { ...next });
      return n;
    });
    pendingLike.current.push({ uri, p });
    pumpLike();
  };

  // The right column is the one deep surface (owner round-11 follow-up):
  // 'more' and the comment affordance both land here. Story records load
  // their own comment stream on open; post-backed items mount the shared
  // PostCommentThread, which fetches on its own.
  const openDetail = () => {
    setDetailOpen(true);
    if (!item?.post && comments === null) {
      storiesApi.comments(item.uri).then(setComments).catch(() => setComments([]));
    }
  };

  const sendComment = async () => {
    const text = commentText.trim();
    if (!text || !item) return;
    setCommentText('');
    try {
      if (replyTargetId) {
        await feedApi.reply(item.uri, 'story', text, replyTargetId);
        setReplyTargetId(null);
      } else {
        await storiesApi.comment(item.uri, text);
      }
      setComments(await storiesApi.comments(item.uri));
      setLocalCounts((m) => ({
        ...m,
        [item.uri]: {
          like: m[item.uri]?.like ?? 0,
          repost: m[item.uri]?.repost ?? 0,
          reply: (m[item.uri]?.reply ?? 0) + 1,
        },
      }));
    } catch {
      /* keep viewing */
    }
  };

  const reshare = async () => {
    try {
      await storiesApi.reshare(item.uri);
      setLocalCounts((m) => ({
        ...m,
        [item.uri]: {
          like: m[item.uri]?.like ?? 0,
          repost: (m[item.uri]?.repost ?? 0) + 1,
          reply: m[item.uri]?.reply ?? 0,
        },
      }));
    } catch {
      /* keep viewing */
    }
  };

  return (
    <div
      className="story-viewer-overlay"
      role="dialog"
      aria-label="Stories"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="story-viewer">
        <div className="story-progress-row">
          {group.items.map((it, idx) => {
            const isVideo = it.media?.[0]?.type === 'video';
            const fill =
              idx < ii
                ? { width: '100%' }
                : idx === ii
                  ? isVideo
                    // Width is written imperatively via activeFillRef on
                    // timeupdate — no per-frame re-render (#18).
                    ? { animation: 'none' as const }
                    : { animationDuration: `${displaySecs(it)}s` }
                  // Explicit 0% clears any imperative width left on the
                  // previously active segment.
                  : { width: '0%' };
            return (
              <div
                key={it.uri}
                className={`story-progress-seg${idx < ii ? ' done' : idx === ii ? ' active' : ''}`}
                onClick={(e) => scrubTo(e, idx)}
              >
                <div
                  ref={idx === ii && isVideo ? activeFillRef : undefined}
                  className="story-progress-fill"
                  style={fill}
                />
              </div>
            );
          })}
        </div>

        <div className="story-viewer-header">
          <div
            className="story-viewer-author"
            role="button"
            style={{ cursor: 'pointer' }}
            onClick={(e) => {
              e.stopPropagation();
              window.dispatchEvent(new CustomEvent('bytescape:viewProfile', {
                detail: { handle: group.author.handle, source: 'bytescape' },
              }));
            }}
          >
            {group.author.avatar ? (
              <img src={group.author.avatar} alt="" className="story-viewer-avatar" />
            ) : (
              <span className="story-viewer-avatar story-viewer-avatar-fallback">
                {(authorName || group.author.handle)[1]?.toUpperCase() || '?'}
              </span>
            )}
            <div className="story-viewer-author-lines">
              {/* Suppressed when display name equals the handle — handle line
                  below already shows it (authorNameSlot, #10). */}
              {authorName && <span className="story-viewer-name">{authorName}</span>}
              {/* Metadata line: handle + network badge + age + provenance
                  chips — wraps onto more lines when content is long so the
                  header fits the story box at every width (owner round-11). */}
              <div className="story-viewer-meta">
                <span className="story-viewer-handle">{group.author.handle}</span>
                <span className="story-viewer-badge" title="Network">
                  {formatSourceBadgeLabel(item.post?.source ?? (item.author_did.startsWith('did:') ? 'bluesky' : 'bytescape'))}
                </span>
                <span className="story-viewer-age">{ageOf(item.created_at)}</span>
                {item.pinned && <span className="story-pin-badge" title="Pinned">📌</span>}
                {item.post && (item.post.matched_sources?.length ?? 0) > 0 && (
                  <PostChips
                    sources={item.post.matched_sources || []}
                    onOpenSource={(m) => {
                      window.dispatchEvent(new CustomEvent('bytescape:openSourceView', { detail: m }));
                    }}
                  />
                )}
              </div>
            </div>
          </div>
          <button className="btn story-viewer-close" onClick={onClose} title="Close (Esc)">×</button>
        </div>

        <div
          className="story-viewer-body"
          onClick={(e) => {
            // Click zones (Instagram-style): left third = prev, right third =
            // next, middle = play/pause. A swipe suppresses its synthesized
            // click so navigation can't double-fire.
            if (swipedRef.current) {
              swipedRef.current = false;
              return;
            }
            // Backstop between tap handlers (owner issue #23, round 3): an
            // anchor inside the body owns its tap (hashtag feed, link) —
            // never let it drive prev/next/tap-to-pause.
            const t = e.target as HTMLElement | null;
            if (t?.closest?.('a')) return;
            const rect = e.currentTarget.getBoundingClientRect();
            const x = e.clientX - rect.left;
            if (x < rect.width / 3) prev();
            else if (x > (rect.width * 2) / 3) next();
            else togglePlayPause();
          }}
          onTouchStart={(e) => {
            touchXRef.current = e.touches[0].clientX;
            swipedRef.current = false;
          }}
          onTouchEnd={(e) => {
            if (touchXRef.current === null) return;
            const dx = e.changedTouches[0].clientX - touchXRef.current;
            touchXRef.current = null;
            if (dx < -50) {
              swipedRef.current = true;
              next();
            } else if (dx > 50) {
              swipedRef.current = true;
              prev();
            }
          }}
        >
          {item.kind === 'status' ? (
            <StatusCardBody item={item} />
          ) : (
            item.media?.[0] && (
              <StoryMedia
                authorDid={item.author_did}
                media={item.media[0]}
                onEnded={() => {
                  // Small grace pause on video end before auto-advance —
                  // the last frame breathes; a manual skip cancels it. Never
                  // auto-advances while the right column is open (mid-read).
                  if (detailOpen) return;
                  if (advanceGraceRef.current !== null) window.clearTimeout(advanceGraceRef.current);
                  advanceGraceRef.current = window.setTimeout(next, 350);
                }}
                videoRef={mediaRef}
                onTimeUpdate={handleTime}
                onDims={handleMediaDims}
              />
            )
          )}
          {item.text && item.kind !== 'status' && (
            /* The clamp is measured, so the visible run is `text… more` as
               ONE inline line-flow at the text's end — the 'more' affordance
               is inline content inside the caption block (owner round-11
               follow-up), never a sibling that displaces or crushes the
               story box. Caption + mirror are absolutely positioned in the
               story body — never a flow sibling of the media (owner
               follow-up: a wrapper row used to squeeze vertical media left). */
            <>
              <div ref={captionRef} className="story-caption">
                {captionTrunc !== null ? (
                  <>
                    <SafeMarkdown text={`${captionTrunc}…`} />{' '}
                    <button
                      className="story-more-btn"
                      onClick={(e) => { e.stopPropagation(); openDetail(); }}
                      title="Read the full text"
                    >
                      more
                    </button>
                  </>
                ) : (
                  <SafeMarkdown text={item.text} />
                )}
              </div>
              {/* Measurement mirror: same class = same typography as the
                  caption, hidden and out of flow. */}
              <div ref={captionMirrorRef} className="story-caption story-caption-mirror" aria-hidden="true" />
            </>
          )}
        </div>

        {item.post ? (
          /* Native story interactions (owner round-11): the inline quick
             surface uses the post cards' heart + counts vocabulary and writes
             through to the underlying post; comments open the detail panel
             (the deep surface). 'View post' still opens the full card. */
          <div className="story-viewer-footer">
            <div className="story-inline-actions">
              <button
                className={`action-btn reaction-main${liked ? ' has-reaction' : ''}`}
                onClick={(e) => { e.stopPropagation(); toggleLike(); }}
                title={liked ? 'Unlike' : 'Like'}
              >
                ❤️
                <span className="action-count">{likeCount}</span>
              </button>
              <button
                className="action-btn"
                onClick={(e) => { e.stopPropagation(); setDetailOpen(true); }}
                title="Comments"
              >
                ↩ <span className="action-count">{item.post.replies_count}</span>
              </button>
            </div>
            <button
              className="btn story-view-post"
              onClick={(e) => {
                e.stopPropagation();
                setFullPost(item.post ?? null);
              }}
              title="Open the full post"
            >
              View post ↗
            </button>
          </div>
        ) : (
        <div className="story-viewer-footer">
          <div className="story-counts">
            {counts.like > 0 && <span>❤️ {counts.like}</span>}
            {counts.repost > 0 && <span>🔁 {counts.repost}</span>}
            {counts.reply > 0 && <span>💬 {counts.reply}</span>}
          </div>
          <div className="story-actions">
            <div className="story-reaction-row">
              {REACTIONS.map((e) => (
                <button
                  key={e}
                  className={`btn story-react-btn${ownReactions[item.uri] === e ? ' active' : ''}`}
                  onClick={() => react(e)}
                  disabled={!item.can_react}
                  title="React"
                >
                  {e}
                </button>
              ))}
            </div>
            <button className="btn" onClick={openDetail} disabled={!item.can_reply} title="Comments">
              💬
            </button>
            <button className="btn" onClick={reshare} title="Reshare">
              🔁
            </button>
          </div>
        </div>
        )}

      {detailOpen && (item.post || item.text) && (
        /* The deep surface (owner round-11): a lightbox-style right column
           inside the story box — full text + likes + comments. Post-backed
           items reuse the post cards' comment thread; story records their own
           comment stream. One right column for every story kind — never a
           page navigation, never the generic lightbox. */
        <div className="story-detail-panel" onClick={(e) => e.stopPropagation()}>
          <div className="story-detail-head">
            <strong>{item.post ? 'Post' : 'Story'}</strong>
            <button
              className="btn story-viewer-close"
              onClick={(e) => { e.stopPropagation(); setDetailOpen(false); }}
              title="Close (Esc)"
            >
              ×
            </button>
          </div>
          <div className="story-detail-text">{item.post ? <SafeMarkdown text={item.post.content} /> : item.text ? <SafeMarkdown text={item.text} /> : null}</div>
          <div className="story-detail-actions">
            {item.post ? (
              <>
                <button
                  className={`action-btn reaction-main${liked ? ' has-reaction' : ''}`}
                  onClick={(e) => { e.stopPropagation(); toggleLike(); }}
                  title={liked ? 'Unlike' : 'Like'}
                >
                  ❤️ <span className="action-count">{likeCount}</span>
                </button>
                <span className="action-btn" title="Comments">
                  ↩ <span className="action-count">{item.post.replies_count}</span>
                </span>
              </>
            ) : (
              <>
                <button
                  className={`action-btn reaction-main${ownReactions[item.uri] === '❤️' ? ' has-reaction' : ''}`}
                  onClick={(e) => { e.stopPropagation(); react('❤️'); }}
                  disabled={!item.can_react}
                  title="Like"
                >
                  ❤️ <span className="action-count">{counts.like}</span>
                </button>
                <span className="action-btn" title="Comments">
                  ↩ <span className="action-count">{counts.reply}</span>
                </span>
              </>
            )}
          </div>
          {item.post ? (
            <PostCommentThread post={item.post} />
          ) : (
            <>
              <div className="story-comments-list">
                {(comments || []).length === 0 && <div className="story-comments-empty">No comments yet.</div>}
                {flattenCommentRows(comments || []).map(({ comment: c, depth }) => (
                  <div key={c.id} className={`comment-item comment-depth-${depth}`}>
                    <span className="story-comment-author">{c.author_handle}</span> {c.content}
                    <CommentReactionBar
                      comment={c}
                      source="story"
                      onReply={id => setReplyTargetId(prev => {
                        if (prev === id) {
                          // Re-clicking the active target cancels the reply;
                          // drop the seeded mention only if it's still there.
                          if (prefillTarget === prev) {
                            const seeded = replyPrefillText(c.author_handle, prefillPrevTextRef.current, true);
                            if (seeded !== null && commentText === seeded) setCommentText(prefillPrevTextRef.current);
                            setPrefillTarget(null);
                          }
                          return null;
                        }
                        // Fresh open: prefill "@authorhandle " only when the
                        // composer is empty — never clobber typed text, never
                        // fabricate a missing handle.
                        if (commentText === '') {
                          const seeded = replyPrefillText(c.author_handle, commentText, true);
                          if (seeded !== null) {
                            prefillPrevTextRef.current = commentText;
                            setCommentText(seeded);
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
                  </div>
                ))}
              </div>
              <div className="story-comment-compose">
                <input
                  ref={replyInputRef}
                  className="story-comment-input"
                  value={commentText}
                  placeholder="Add a comment…"
                  onChange={(e) => setCommentText(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') sendComment();
                    e.stopPropagation();
                  }}
                />
                <button className="btn" onClick={sendComment}>Send</button>
              </div>
            </>
          )}
        </div>
      )}
      </div>
      {fullPost && (
        /* Above the story overlay — the full post view (comments + the
           exact card interaction row). */
        <div style={{ position: 'fixed', inset: 0, zIndex: 6000 }}>
          <MediaLightbox post={fullPost} startIndex={0} onClose={() => setFullPost(null)} />
        </div>
      )}
    </div>
  );
}

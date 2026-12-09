import { useCallback, useEffect, useRef, useState } from 'react';
import { profileApi, storiesApi } from '../../utils/api';
import type { FeedPost, StoryGroup } from '../../utils/api';
import { buildRailRings, storyPositionForPost, videoPostsToStoryGroups } from './storyItems';
import { authorNameSlot } from '../../utils/authorName';
import { BrandMark } from '../brand/BrandArt';

export default function StoriesRail({
  onOpenGroup,
  onOpenComposer,
  onExplore,
}: {
  onOpenGroup: (groups: StoryGroup[], index: number, item?: number) => void;
  onOpenComposer: () => void;
  onExplore: () => void;
}) {
  const [groups, setGroups] = useState<StoryGroup[] | null>(null);
  const [videos, setVideos] = useState<FeedPost[]>([]);
  // Viewed-story queue (owner round-11): seen items' rings drop their outline
  // and move to the end of the rail. Persisted through the server's seen
  // state (the existing stories-state pattern) and updated immediately on
  // view via the storyViewed event from the viewer.
  const [seenUris, setSeenUris] = useState<Set<string>>(new Set());
  const [ownGroup, setOwnGroup] = useState<StoryGroup | null>(null);
  const [failed, setFailed] = useState(false);
  const scrollerRef = useRef<HTMLDivElement>(null);

  const load = useCallback(() => {
    storiesApi
      .rail()
      .then((r) => {
        setGroups(r.groups);
        // Federated video moments (Loops/Pixelfed/Mastodon video posts in the
        // viewer's interest/hashtag scope) — the ring's population source.
        // Narrowed at the wire boundary (utils/api.ts's typed boundary is
        // another lane's file this pass).
        const raw: unknown = r;
        const vids: FeedPost[] =
          raw && typeof raw === 'object' && 'videos' in raw && Array.isArray(raw.videos)
            ? raw.videos
            : [];
        setVideos(vids);
        // Seed the queue from the server's seen state (persisted per user +
        // story id); fully-seen story groups count as seen rings.
        const seen: string[] =
          raw && typeof raw === 'object' && 'seen_video_uris' in raw && Array.isArray(raw.seen_video_uris)
            ? raw.seen_video_uris
            : [];
        setSeenUris((prev) => {
          const next = new Set(prev);
          for (const u of seen) next.add(u);
          for (const g of r.groups) {
            if (g.seen) for (const it of g.items) next.add(it.uri);
          }
          return next;
        });
      })
      .catch(() => setFailed(true));
    Promise.all([storiesApi.mine(), profileApi.me().catch(() => null)])
      .then(([r, prof]) => {
        const items = r.items.filter((i) => i.kind === 'story' || i.state !== 'archived');
        if (items.length > 0) {
          const me = items[0].author_did;
          setOwnGroup({
            author: {
              did: me,
              handle: prof?.username || 'You',
              display_name: prof?.display_name || 'Your story',
              avatar: prof?.avatar_url || null,
            },
            seen: true,
            items,
          });
        } else {
          setOwnGroup(null);
        }
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  // Remount via key refreshes after publishing; expose reload for parents.
  useEffect(() => {
    const refresh = () => load();
    window.addEventListener('bytescape:refreshStories', refresh);
    return () => window.removeEventListener('bytescape:refreshStories', refresh);
  }, [load]);

  // The viewer marks items seen as they play — the rail reorders immediately
  // (Instagram semantics: the viewed ring drops its outline and moves to the
  // end; nothing else shifts).
  useEffect(() => {
    const onViewed = (e: Event) => {
      if (!(e instanceof CustomEvent)) return;
      const uri: unknown = e.detail;
      if (typeof uri !== 'string' || !uri) return;
      setSeenUris((prev) => {
        const next = new Set(prev);
        next.add(uri);
        return next;
      });
    };
    window.addEventListener('bytescape:storyViewed', onViewed);
    return () => window.removeEventListener('bytescape:storyViewed', onViewed);
  }, []);

  const scrollBy = (dx: number) => scrollerRef.current?.scrollBy({ left: dx, behavior: 'smooth' });

  const all: StoryGroup[] = ownGroup ? [ownGroup, ...(groups || [])] : groups || [];
  // Loading renders a skeleton rail — never the empty-state "interstitial"
  // while the first fetch is still in flight (owner round-11).
  const loading = !failed && groups === null;
  // Skeleton rings: the bytescape logo pops into each placeholder circle one
  // by one and the cycle repeats until the first fetch resolves (issue #92).
  // Reduced-motion users get all rings up immediately, no cycling.
  // 5 rings: one more circle so the loading rail fills a normal phone width
  // (owner issue #92 round 2).
  const skeletonRings = [0, 1, 2, 3, 4];
  const [populated, setPopulated] = useState(0);
  useEffect(() => {
    if (!loading) return;
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      setPopulated(skeletonRings.length);
      return;
    }
    setPopulated(0);
    const id = setInterval(() => {
      setPopulated((p) => (p >= skeletonRings.length ? 1 : p + 1));
    }, 400);
    return () => clearInterval(id);
  }, [loading]);
  const empty = !failed && !loading && all.length === 0 && videos.length === 0;
  // Story-viewer session: story-record groups first, then the video groups in
  // rail order. A video ring opens its author's group at that post's item.
  const videoGroups = videoPostsToStoryGroups(videos);
  const viewerGroups = [...all, ...videoGroups];
  // The ring queue: unseen rings at the front (outline), seen rings at the
  // end (no outline) — recency-stable inside each cluster.
  const rings = buildRailRings(ownGroup ? all.slice(1) : all, ownGroup ? 1 : 0, videos, seenUris);

  // Scrolling activates only once real content overflows the available space.
  const [scrollable, setScrollable] = useState(false);
  useEffect(() => {
    const el = scrollerRef.current;
    if (!el || empty) return;
    const update = () => {
      setScrollable(el.scrollWidth > el.clientWidth + 2);
    };
    update();
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, [all.length, videos.length, ownGroup, empty]);

  return (
    <div className={`stories-rail${empty ? ' stories-rail-empty' : ''}`}>
      {empty && (
        <>
          <button className="btn stories-share-btn" onClick={onOpenComposer}>
            + Share a moment
          </button>
          <span className="stories-empty-hint">
            No stories or video moments in your interests yet — follow hashtags or people who
            post video, and this rail fills up.
          </span>
        </>
      )}
      {loading && (
        <div className="stories-rail-scroller" aria-hidden="true">
          {skeletonRings.map((k) => (
            <div key={k} className="story-ring">
              <span className="story-ring-avatar story-ring-avatar-fallback">
                <BrandMark
                  size={28}
                  className={k < populated ? 'story-ring-avatar-logo is-on' : 'story-ring-avatar-logo'}
                />
              </span>
              <span className="story-ring-name">…</span>
            </div>
          ))}
        </div>
      )}
      {!empty && !loading && (
        <>
          {scrollable && (
            <button className="stories-arrow stories-arrow-left" onClick={() => scrollBy(-320)} aria-label="Scroll stories left">
              ‹
            </button>
          )}
          <div className="stories-rail-scroller" ref={scrollerRef}>
            <button
              className="story-ring story-ring-explore"
              onClick={onExplore}
              title="Explore stories"
            >
              <span className="story-ring-avatar story-ring-avatar-fallback">✦</span>
              <span className="story-ring-name">Explore</span>
            </button>
            <div className="story-ring story-ring-own">
              <button
                className="story-ring-btn"
                onClick={() => (ownGroup ? onOpenGroup(all, 0) : onOpenComposer())}
                title={ownGroup ? 'View your story' : 'Share a moment'}
              >
                {ownGroup ? (
                  ownGroup.author.avatar ? (
                    <img src={ownGroup.author.avatar} alt="" className="story-ring-avatar" />
                  ) : (
                    <span className="story-ring-avatar story-ring-avatar-fallback">Y</span>
                  )
                ) : (
                  <span className="story-ring-avatar story-ring-add">+</span>
                )}
                <span className="story-ring-name">Your story</span>
              </button>
              <button className="story-ring-compose" onClick={onOpenComposer} title="Add to your story">
                +
              </button>
            </div>
            {rings.map((ring) => {
              // The queue (owner round-11): seen rings lose the outline and
              // sit at the end; unseen rings keep it at the front.
              if (ring.kind === 'story') {
                const g = ring.group;
                const name = authorNameSlot(g.author.display_name, g.author.handle) ?? g.author.handle;
                return (
                  <button
                    key={ring.key}
                    className={`story-ring${ring.seen ? ' story-ring-seen' : ''}`}
                    onClick={() => onOpenGroup(all, ring.groupIndex)}
                    title={name}
                  >
                    {g.author.avatar ? (
                      <img src={g.author.avatar} alt="" className="story-ring-avatar" />
                    ) : (
                      <span className="story-ring-avatar story-ring-avatar-fallback">
                        {name[1]?.toUpperCase() || '?'}
                      </span>
                    )}
                    <span className="story-ring-name">{name}</span>
                  </button>
                );
              }
              // Loops-style ring: circular video preview (muted loop), tap
              // enters the navigable story viewer (progress segments, next/
              // prev across authors).
              const p = ring.post;
              const name = authorNameSlot(p.author.display_name, p.author.handle) ?? p.author.handle;
              const vm = p.media.find((m) => (m.mime_type || '').startsWith('video'));
              const direct = !!vm && /\.(mp4|webm|mov|m4v)(\?|$)/i.test(vm.url);
              return (
                <button
                  key={ring.key}
                  className={`story-ring story-ring-video${ring.seen ? ' story-ring-seen' : ''}`}
                  onClick={() => {
                    const pos = storyPositionForPost(videoGroups, p.id);
                    if (pos) onOpenGroup(viewerGroups, all.length + pos.group, pos.item);
                  }}
                  title={name}
                >
                  {vm && direct ? (
                    <video
                      className="story-ring-avatar"
                      src={vm.url}
                      poster={vm.thumbnail_url || undefined}
                      autoPlay
                      muted
                      loop
                      playsInline
                      preload="metadata"
                      style={{ objectFit: 'cover' }}
                    />
                  ) : vm?.thumbnail_url ? (
                    <img
                      src={vm.thumbnail_url}
                      alt=""
                      className="story-ring-avatar"
                      style={{ objectFit: 'cover' }}
                    />
                  ) : p.author.avatar ? (
                    <img src={p.author.avatar} alt="" className="story-ring-avatar" />
                  ) : (
                    <span className="story-ring-avatar story-ring-avatar-fallback">
                      {name[1]?.toUpperCase() || '?'}
                    </span>
                  )}
                  <span className="story-ring-name">{name}</span>
                </button>
              );
            })}
          </div>
          {scrollable && (
            <button className="stories-arrow stories-arrow-right" onClick={() => scrollBy(320)} aria-label="Scroll stories right">
              ›
            </button>
          )}
        </>
      )}
    </div>
  );
}

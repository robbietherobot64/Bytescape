import { useCallback, useEffect, useRef, useState } from 'react';
import { storiesApi } from '../../utils/api';
import type { StoryGroup } from '../../utils/api';

export default function StoriesRail({
  onOpenGroup,
  onOpenComposer,
  onExplore,
}: {
  onOpenGroup: (groups: StoryGroup[], index: number) => void;
  onOpenComposer: () => void;
  onExplore: () => void;
}) {
  const [groups, setGroups] = useState<StoryGroup[] | null>(null);
  const [ownGroup, setOwnGroup] = useState<StoryGroup | null>(null);
  const [failed, setFailed] = useState(false);
  const scrollerRef = useRef<HTMLDivElement>(null);

  const load = useCallback(() => {
    storiesApi
      .rail()
      .then((r) => setGroups(r.groups))
      .catch(() => setFailed(true));
    storiesApi
      .mine()
      .then((r) => {
        const items = r.items.filter((i) => i.kind === 'story' || i.state !== 'archived');
        if (items.length > 0) {
          const me = items[0].author_did;
          setOwnGroup({
            author: { did: me, handle: 'You', display_name: 'Your story', avatar: null },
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

  const scrollBy = (dx: number) => scrollerRef.current?.scrollBy({ left: dx, behavior: 'smooth' });

  const all: StoryGroup[] = ownGroup ? [ownGroup, ...(groups || [])] : groups || [];
  const empty = !failed && all.length === 0;

  // Ghost tiles fill the rail's spare width; scrolling activates only once
  // real content overflows the available space.
  const [ghostCount, setGhostCount] = useState(0);
  const [scrollable, setScrollable] = useState(false);
  useEffect(() => {
    const el = scrollerRef.current;
    if (!el || empty) return;
    const TILE = 84; // 72px tile + 12px gap
    const update = () => {
      const real = el.querySelectorAll('.story-ring:not(.story-ring-ghost)');
      let used = 0;
      real.forEach((r) => { used += (r as HTMLElement).offsetWidth + 12; });
      setGhostCount(Math.max(0, Math.floor((el.clientWidth - used + 12) / TILE)));
      setScrollable(el.scrollWidth > el.clientWidth + 2);
    };
    update();
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, [all.length, ownGroup, empty]);

  return (
    <div className={`stories-rail${empty ? ' stories-rail-empty' : ''}`}>
      {empty && (
        <>
          <button className="btn stories-share-btn" onClick={onOpenComposer}>
            + Share a moment
          </button>
          <span className="stories-empty-hint">
            Be the first of your circle to post a story — or invite friends from your imports.
          </span>
        </>
      )}
      {!empty && (
        <>
          {scrollable && (
            <button className="stories-arrow stories-arrow-left" onClick={() => scrollBy(-320)} aria-label="Scroll stories left">
              ‹
            </button>
          )}
          <div className="stories-rail-scroller" ref={scrollerRef}>
            <div className="story-ring story-ring-own">
              <button
                className="story-ring-btn"
                onClick={() => (ownGroup ? onOpenGroup(all, 0) : onOpenComposer())}
                title={ownGroup ? 'View your story' : 'Share a moment'}
              >
                {ownGroup ? (
                  <span className="story-ring-avatar story-ring-avatar-fallback">Y</span>
                ) : (
                  <span className="story-ring-avatar story-ring-add">+</span>
                )}
                <span className="story-ring-name">Your story</span>
              </button>
              <button className="story-ring-compose" onClick={onOpenComposer} title="Add to your story">
                +
              </button>
            </div>
            <button
              className="story-ring story-ring-explore"
              onClick={onExplore}
              title="Explore stories"
            >
              <span className="story-ring-avatar story-ring-avatar-fallback">✦</span>
              <span className="story-ring-name">Explore</span>
            </button>
            {(ownGroup ? all.slice(1) : all).map((g, idx) => {
              const name = g.author.display_name || g.author.handle;
              const gi = ownGroup ? idx + 1 : idx;
              return (
                <button
                  key={g.author.did}
                  className={`story-ring${g.seen ? ' story-ring-seen' : ''}`}
                  onClick={() => onOpenGroup(all, gi)}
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
            })}
            {Array.from({ length: ghostCount }, (_, i) => (
              <div key={`ghost-${i}`} className="story-ring story-ring-ghost" aria-hidden="true">
                <span className="story-ring-avatar" />
                <span className="story-ring-ghost-line" />
              </div>
            ))}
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

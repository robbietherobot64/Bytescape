/**
 * ProfileFeed — the posts widget body (spec 4.3, FR-11).
 * Unified profile feed mixing app.bsky.feed.post (live) and
 * com.bytescape.archive.post (imported), chronological, filterable by
 * source/type. Cursor pagination (v1 load-more bug fixed).
 */
import { useCallback, useEffect, useRef, useState } from "react";
import type { ProfilePost } from "../../lib/profile-types";
import { fetchProfileFeed } from "../../lib/profile-api";
import { formatTime, avatarInitial, displayHandle } from "../../lib/format";

const SOURCES = [
  { id: "all", label: "All" },
  { id: "bluesky", label: "Bluesky" },
  { id: "facebook", label: "Facebook" },
  { id: "instagram", label: "Instagram" },
  { id: "threads", label: "Threads" },
];

const TYPES = [
  { id: "all", label: "All types" },
  { id: "image", label: "Image" },
  { id: "video", label: "Video" },
  { id: "event", label: "Event" },
  { id: "text", label: "Text" },
];

interface Props {
  username: string;
  isOwn: boolean;
  onOpenComposer: () => void;
  onOpenImport: () => void;
}

export function ProfileFeed({ username, isOwn, onOpenComposer, onOpenImport }: Props) {
  const [posts, setPosts] = useState<ProfilePost[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  const [hasMore, setHasMore] = useState(false);
  const [cursor, setCursor] = useState<string | null>(null);
  const [source, setSource] = useState("all");
  const [type, setType] = useState("all");
  const [menuOpen, setMenuOpen] = useState(false);
  const seenUris = useRef<Set<string>>(new Set());

  const load = useCallback(
    async (reset: boolean) => {
      if (reset) {
        setLoading(true);
        setError(null);
        seenUris.current = new Set();
      }
      try {
        const resp = await fetchProfileFeed(username, {
          cursor: reset ? undefined : cursor ?? undefined,
          source: source === "all" ? undefined : source,
          content_type: type === "all" ? undefined : type,
        });
        const fresh = resp.posts.filter((p) => !seenUris.current.has(p.uri));
        fresh.forEach((p) => seenUris.current.add(p.uri));
        setPosts((prev) => (reset ? fresh : [...prev, ...fresh]));
        setCursor(resp.cursor);
        setHasMore(Boolean(resp.cursor));
      } catch (err) {
        setError(err instanceof Error ? err.message : "Failed to load posts");
      } finally {
        setLoading(false);
        setLoadingMore(false);
      }
    },
    [username, cursor, source, type],
  );

  useEffect(() => {
    void load(true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [username, source, type]);

  // Refresh on the retained event bus (stack decision 2026-08-09).
  useEffect(() => {
    const handler = () => void load(true);
    document.addEventListener("bytescape:refreshFeed", handler);
    return () => document.removeEventListener("bytescape:refreshFeed", handler);
  }, [load]);

  const loadMore = () => {
    if (loadingMore || !hasMore) return;
    setLoadingMore(true);
    void load(false);
  };

  return (
    <div className="profile-feed">
      <div className="pf-toolbar">
        <span className="pf-title">📰 Posts</span>
        {isOwn && (
          <div className="pf-add-wrap">
            <button
              className="pf-add-btn"
              onClick={() => setMenuOpen((v) => !v)}
              data-tour="import-button"
              aria-label="Post or import"
            >
              +
            </button>
            {menuOpen && (
              <div className="pf-add-menu">
                <button
                  className="pf-add-item"
                  data-tour="post-option"
                  onClick={() => { setMenuOpen(false); onOpenComposer(); }}
                >
                  ✏️ Post
                </button>
                <button
                  className="pf-add-item"
                  data-tour="import-option"
                  onClick={() => { setMenuOpen(false); onOpenImport(); }}
                >
                  📦 Import
                </button>
              </div>
            )}
          </div>
        )}
      </div>

      <div className="pf-filters">
        <select value={source} onChange={(e) => setSource(e.target.value)} aria-label="Filter by source">
          {SOURCES.map((s) => (
            <option key={s.id} value={s.id}>{s.label}</option>
          ))}
        </select>
        <select value={type} onChange={(e) => setType(e.target.value)} aria-label="Filter by type">
          {TYPES.map((t) => (
            <option key={t.id} value={t.id}>{t.label}</option>
          ))}
        </select>
      </div>

      <div className="pf-stream">
        {loading && posts.length === 0 && (
          <div className="pf-skeletons">
            {[0, 1, 2].map((i) => (
              <div className="skeleton-card" key={i}>
                <div className="skel-header">
                  <div className="skeleton skel-avatar" />
                  <div>
                    <div className="skeleton skel-name" />
                    <div className="skeleton skel-handle" />
                  </div>
                </div>
                <div className="skeleton skel-text" />
                <div className="skeleton skel-text-short" />
              </div>
            ))}
          </div>
        )}

        {error && posts.length === 0 && (
          <div className="feed-empty">
            <div className="fe-icon">⚠️</div>
            <div className="fe-title">Couldn't load posts</div>
            <div className="fe-desc">{error}</div>
            <button className="fe-retry" onClick={() => void load(true)}>Retry</button>
          </div>
        )}

        {!loading && !error && posts.length === 0 && (
          <div className="feed-empty">
            <div className="fe-icon">📭</div>
            <div className="fe-title">
              {isOwn ? "No posts yet. Click + to make your first post." : "No posts yet."}
            </div>
          </div>
        )}

        {posts.map((p) => (
          <div className="pf-post" key={p.uri}>
            <div className="pf-post-header">
              <div className="pf-post-avatar">
                <span className="avatar-fallback">{avatarInitial(p.author_handle)}</span>
              </div>
              <div className="pf-post-author">
                <span className="pf-post-name">{p.author_handle}</span>
                <span className="pf-post-handle">{displayHandle(p.author_handle)}</span>
              </div>
              <span className="pf-post-time">{formatTime(p.created_at)}</span>
            </div>
            {p.source === "imported" && (
              <span className="pf-source-badge">📦 imported · {p.source_platform ?? "archive"}</span>
            )}
            <div className="pf-post-text">{p.text}</div>
          </div>
        ))}

        {hasMore && (
          <div className="feed-load-more-container">
            <button className="feed-load-more" onClick={loadMore} disabled={loadingMore}>
              {loadingMore ? "Loading..." : "Load more"}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

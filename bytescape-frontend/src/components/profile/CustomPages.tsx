/**
 * CustomPages — real page bodies for custom nav pages (spec 3.4, FR-9).
 * Rendered full-size by ProfileScreen when the matching nav item is active:
 *   - Blog: post list + composer entry (reuses the unified ProfileFeed).
 *   - Gallery: media grid mixing live-post images and imported archive media.
 *   - Custom Link: classic "you are being redirected" page with an inline
 *     URL editor for the owner (persists into the nav widget's saved data).
 * No placeholders — every page renders real content.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import type { NavItem, ProfilePost } from "../../lib/profile-types";
import { fetchProfileFeed } from "../../lib/profile-api";
import { blobUrl } from "../../lib/import-api";
import { isHttpUrl } from "../../lib/format";
import { ProfileFeed } from "./ProfileFeed";

/* ── Blog ────────────────────────────────────────────────────────────
 * Post list + composer entry. The unified feed IS the blog body — same
 * chronological mix of live + imported posts, same source/type filters. */

export function BlogPage({
  username,
  isOwn,
  onOpenComposer,
  onOpenImport,
}: {
  username: string;
  isOwn: boolean;
  onOpenComposer: () => void;
  onOpenImport: () => void;
}) {
  return (
    <div className="custom-page blog-page">
      <div className="widget-header">
        <span className="widget-title">📝 Blog</span>
      </div>
      <ProfileFeed
        username={username}
        isOwn={isOwn}
        onOpenComposer={onOpenComposer}
        onOpenImport={onOpenImport}
      />
    </div>
  );
}

/* ── Gallery ─────────────────────────────────────────────────────────
 * Media grid: images from live post embeds + imported archive media,
 * with a lightbox. Paginates the unified feed (100/page, up to 5 pages)
 * so the grid reflects the full timeline, not just the first page. */

export interface GalleryPhoto {
  src: string;
  alt: string;
  video: boolean;
}

/** Extract displayable media from one profile-feed post. */
function mediaFromPost(post: ProfilePost): GalleryPhoto[] {
  const out: GalleryPhoto[] = [];
  const embeds = post.embeds as
    | { images?: { thumb?: string; fullsize?: string; alt?: string }[]; video?: { thumbnail?: string } }
    | null
    | undefined;

  const pushImage = (url?: string, alt?: string) => {
    if (url) out.push({ src: url, alt: alt ?? "", video: false });
  };
  const pushVideo = (url?: string) => {
    if (url) out.push({ src: url, alt: "", video: true });
  };

  for (const img of embeds?.images ?? []) {
    pushImage(img.fullsize ?? img.thumb, img.alt);
  }
  pushVideo(embeds?.video?.thumbnail);

  // Imported archive posts carry media blob CIDs (or http URLs when indexed
  // by the firehose) in `media_urls` — resolve through the blob endpoint.
  // Some legacy rows stored the CIDs wrapped in literal quotes; strip those
  // so the blob endpoint gets a clean CID.
  for (const ref of post.media_urls ?? []) {
    const cleaned = ref.replace(/^"+|"+$/g, "").trim();
    if (!cleaned) continue;
    out.push({
      src: isHttpUrl(cleaned) ? cleaned : blobUrl(cleaned),
      alt: "",
      video: false,
    });
  }
  return out;
}

export function GalleryPage({ username }: { username: string }) {
  const [photos, setPhotos] = useState<GalleryPhoto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [lightbox, setLightbox] = useState<GalleryPhoto | null>(null);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    (async () => {
      try {
        const seen = new Set<string>();
        const collected: GalleryPhoto[] = [];
        let cursor: string | null = null;
        // Up to 5 pages of 100 — a full-timeline media sweep.
        for (let page = 0; page < 5; page += 1) {
          const resp = await fetchProfileFeed(username, {
            cursor: cursor ?? undefined,
            limit: 100,
          });
          for (const post of resp.posts) {
            for (const photo of mediaFromPost(post)) {
              if (seen.has(photo.src)) continue;
              seen.add(photo.src);
              collected.push(photo);
            }
          }
          if (!resp.cursor) break;
          cursor = resp.cursor;
        }
        if (!cancelled) setPhotos(collected);
      } catch (err) {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : "Failed to load gallery");
        }
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [username]);

  if (loading) {
    return (
      <div className="custom-page gallery-page">
        <div className="widget-header">
          <span className="widget-title">🖼️ Gallery</span>
        </div>
        <div className="gallery-page-grid">
          {Array.from({ length: 8 }, (_, i) => (
            <div className="skeleton gallery-page-skeleton" key={i} />
          ))}
        </div>
      </div>
    );
  }

  if (error && photos.length === 0) {
    return (
      <div className="custom-page gallery-page">
        <div className="widget-header">
          <span className="widget-title">🖼️ Gallery</span>
        </div>
        <div className="feed-empty">
          <div className="fe-icon">⚠️</div>
          <div className="fe-title">Couldn't load gallery</div>
          <div className="fe-desc">{error}</div>
        </div>
      </div>
    );
  }

  return (
    <div className="custom-page gallery-page">
      <div className="widget-header">
        <span className="widget-title">🖼️ Gallery</span>
        <span className="gallery-page-count">{photos.length} media</span>
      </div>
      {photos.length === 0 ? (
        <div className="feed-empty">
          <div className="fe-icon">🖼️</div>
          <div className="fe-title">No media yet</div>
          <div className="fe-desc">Photos from live posts and imported archives appear here.</div>
        </div>
      ) : (
        <div className="gallery-page-grid">
          {photos.map((p) => (
            <button
              className="gallery-page-item"
              key={p.src}
              onClick={() => setLightbox(p)}
              aria-label={p.alt || "Gallery media"}
            >
              <img src={p.src} alt={p.alt} loading="lazy" />
              {p.video && <span className="gallery-page-video-badge">▶</span>}
            </button>
          ))}
        </div>
      )}
      {lightbox && (
        <div className="gallery-page-lightbox" onClick={() => setLightbox(null)} role="presentation">
          <img src={lightbox.src} alt={lightbox.alt || "Gallery media"} />
          <button className="gallery-page-lightbox-close" aria-label="Close">✕</button>
        </div>
      )}
    </div>
  );
}

/* ── Custom Link ─────────────────────────────────────────────────────
 * External redirect (spec 3.4): a classic "redirecting…" page that opens
 * the saved URL after a short countdown. Owners in edit mode can set or
 * fix the URL inline; it persists into the nav widget's saved data. */

export function LinkPage({
  item,
  isOwn,
  editMode,
  onUpdateUrl,
}: {
  item: NavItem;
  isOwn: boolean;
  editMode: boolean;
  onUpdateUrl?: (url: string) => void;
}) {
  const [draft, setDraft] = useState(item.url ?? "");
  const [countdown, setCountdown] = useState(5);
  const redirected = useRef(false);
  const target = item.url?.trim() ?? "";

  useEffect(() => {
    redirected.current = false;
    setCountdown(5);
  }, [target]);

  const openNow = useCallback(() => {
    if (!target || redirected.current) return;
    redirected.current = true;
    window.location.href = target;
  }, [target]);

  useEffect(() => {
    if (!target) return;
    const timer = setInterval(() => {
      setCountdown((c) => {
        if (c <= 1) {
          clearInterval(timer);
          openNow();
          return 0;
        }
        return c - 1;
      });
    }, 1000);
    return () => clearInterval(timer);
  }, [target, openNow]);

  const save = () => {
    if (!draft.trim()) return;
    onUpdateUrl?.(draft.trim());
  };

  return (
    <div className="custom-page link-page">
      <div className="widget-header">
        <span className="widget-title">🔗 {item.label}</span>
      </div>
      {target ? (
        <>
          <div className="link-page-url">{target}</div>
          <button className="link-page-open" onClick={openNow} aria-label="Open link">
            Open {item.label} ↗
          </button>
          <div className="link-page-count">
            Redirecting in {countdown}s… if your browser doesn't, click above.
          </div>
        </>
      ) : (
        <div className="feed-empty">
          <div className="fe-icon">🔗</div>
          <div className="fe-title">No link set yet</div>
          <div className="fe-desc">
            {isOwn ? "Add a destination URL in edit mode to enable the redirect." : "This link has no destination yet."}
          </div>
        </div>
      )}
      {isOwn && editMode && (
        <div className="link-page-edit">
          <input
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            placeholder="https://…"
            aria-label="Link destination URL"
          />
          <button className="link-page-save" onClick={save} disabled={!draft.trim()} aria-label="Save link URL">
            Save
          </button>
        </div>
      )}
    </div>
  );
}

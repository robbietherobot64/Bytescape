import { useState, useRef, useEffect, useMemo } from "react";
import type { FeedPost, PostFacet } from "../../lib/types";
import { toggleLike, deletePost } from "../../lib/feed-api";
import { DeleteConfirmationPopup } from "../shared/DeleteConfirmationPopup";
import { showToast } from "../shared/Toast";

interface Props {
  post: FeedPost;
  onDelete?: (uri: string) => void;
}

/** Avatar fallback: strip @, take first char. */
function avatarInitial(handle: string): string {
  const clean = handle.replace(/^@/, "");
  return clean.charAt(0).toUpperCase() || "?";
}

/** Relative time string. */
function timeAgo(iso: string): string {
  const diff = Date.now() - new Date(iso).getTime();
  const mins = Math.floor(diff / 60000);
  if (mins < 1) return "now";
  if (mins < 60) return `${mins}m`;
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return `${hrs}h`;
  const days = Math.floor(hrs / 24);
  return `${days}d`;
}

/**
 * Map a UTF-8 byte offset (facet index contract) back to a JS string index
 * by binary-searching over UTF-8 prefix lengths.
 */
export function byteToCharIndex(text: string, byteOffset: number): number {
  const enc = new TextEncoder();
  let lo = 0;
  let hi = text.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (enc.encode(text.slice(0, mid)).length < byteOffset) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

/** Post text with @mention ranges highlighted (FR-13 facets). */
function PostText({ text, facets }: { text: string; facets?: PostFacet[] }) {
  const parts = useMemo(() => {
    if (!facets || facets.length === 0) return [{ text, mention: false }];
    const ranges = facets
      .filter((f) => f.index.byteEnd > f.index.byteStart)
      .map((f) => ({
        start: byteToCharIndex(text, f.index.byteStart),
        end: byteToCharIndex(text, f.index.byteEnd),
        handle: f.features.find((ft) => ft.$type.includes("mention"))?.handle,
      }))
      .filter((r) => r.start >= 0 && r.end > r.start && r.end <= text.length)
      .sort((a, b) => a.start - b.start);
    if (ranges.length === 0) return [{ text, mention: false }];
    const out: Array<{ text: string; mention: boolean }> = [];
    let cursor = 0;
    for (const r of ranges) {
      if (r.start > cursor) out.push({ text: text.slice(cursor, r.start), mention: false });
      out.push({
        text: text.slice(r.start, r.end),
        mention: true,
      });
      cursor = r.end;
    }
    if (cursor < text.length) out.push({ text: text.slice(cursor), mention: false });
    return out;
  }, [text, facets]);

  return (
    <div className="post-text">
      {parts.map((p, i) =>
        p.mention ? (
          <span key={i} className="post-mention">{p.text}</span>
        ) : (
          <span key={i}>{p.text}</span>
        ),
      )}
    </div>
  );
}

/** Mood prefix + location check-in + cross-post outcome (FR-13/FR-14). */
function PostMeta({ post }: { post: FeedPost }) {
  const meta = post.embeds?.bytescape;
  if (!meta) return null;
  return (
    <>
      {meta.mood && <div className="post-mood">{meta.mood}</div>}
      {meta.check_in && (
        <div className="post-checkin">
          {meta.check_in.url ? (
            <a href={meta.check_in.url} target="_blank" rel="noreferrer">📍 {meta.check_in.name}</a>
          ) : (
            <span>📍 {meta.check_in.name}</span>
          )}
        </div>
      )}
      {meta.crosspost && (
        <div className={`post-crosspost${meta.crosspost.ok ? " ok" : " fail"}`}>
          {meta.crosspost.ok ? "🦋 Cross-posted to Bluesky" : "🦋 Bluesky cross-post failed"}
        </div>
      )}
    </>
  );
}

/** Embed renderer for images with lightbox. */
function PostImages({ images }: { images: { thumb: string; alt?: string }[] }) {
  const [lightbox, setLightbox] = useState<string | null>(null);
  const count = Math.min(images.length, 4);

  return (
    <>
      <div className={`post-images count-${count}`}>
        {images.slice(0, 4).map((img, i) => (
          <div key={i} className="post-image-item" onClick={() => setLightbox(img.thumb)}>
            <img src={img.thumb} alt={img.alt ?? ""} loading="lazy" />
          </div>
        ))}
      </div>
      {lightbox && (
        <div className="delete-overlay" onClick={() => setLightbox(null)} style={{ cursor: "zoom-out" }}>
          <img src={lightbox} alt="" style={{ maxWidth: "95vw", maxHeight: "95vh", objectFit: "contain" }} />
        </div>
      )}
    </>
  );
}

/** External link / OG embed. */
function ExternalEmbed({ embed }: { embed: { uri: string; title?: string; description?: string; thumb?: string } }) {
  let host = "";
  try { host = new URL(embed.uri).hostname; } catch { /* ok */ }
  return (
    <a className="post-external-embed" href={embed.uri} target="_blank" rel="noopener noreferrer">
      {embed.thumb && <img className="ext-thumb" src={embed.thumb} alt="" loading="lazy" />}
      <div className="ext-info">
        <div className="ext-host">{host}</div>
        {embed.title && <div className="ext-title">{embed.title}</div>}
        {embed.description && <div className="ext-desc">{embed.description}</div>}
      </div>
    </a>
  );
}

/** Quote post embed. */
function QuoteEmbed({ record }: { record: { uri: string; post?: FeedPost } }) {
  const p = record.post;
  if (!p) {
    return (
      <div className="post-quote-embed">
        <div className="quote-text" style={{ color: "var(--text-muted)" }}>Quoted post</div>
      </div>
    );
  }
  return (
    <div className="post-quote-embed">
      <div className="quote-header">
        <div className="quote-avatar">
          {p.author_avatar_url ? <img src={p.author_avatar_url} alt="" /> : null}
        </div>
        <span className="quote-name">{p.author_display_name ?? p.author_handle}</span>
        <span className="quote-handle">@{p.author_handle}</span>
      </div>
      <div className="quote-text">{p.text}</div>
    </div>
  );
}

export function PostCard({ post, onDelete }: Props) {
  const [liked, setLiked] = useState(!!post.viewer_like);
  const [likeCount, setLikeCount] = useState(post.like_count);
  const [menuOpen, setMenuOpen] = useState(false);
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [deleted, setDeleted] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);

  // Close menu on outside click
  useEffect(() => {
    if (!menuOpen) return;
    const handler = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) setMenuOpen(false);
    };
    document.addEventListener("mousedown", handler);
    return () => document.removeEventListener("mousedown", handler);
  }, [menuOpen]);

  if (deleted) return null;

  const handleLike = async () => {
    try {
      const newUri = await toggleLike(post.uri, post.cid, liked);
      setLiked(!!newUri);
      setLikeCount((c) => liked ? Math.max(0, c - 1) : c + 1);
    } catch {
      showToast("Like failed", "error");
    }
  };

  const handleDelete = async () => {
    try {
      await deletePost(post.uri);
      setDeleted(true);
      onDelete?.(post.uri);
      showToast("Post deleted");
    } catch {
      showToast("Delete failed", "error");
    }
    setDeleteOpen(false);
  };

  const embeds = post.embeds;
  const isOwn = false; // TODO: compare with viewer DID when auth is wired

  return (
    <div className="post-card">
      {/* Repost banner */}
      {post.reposted_by && (
        <div className="post-repost-banner">
          <span>🔁</span>
          <span>Reposted by @{post.reposted_by.handle}</span>
        </div>
      )}

      <div className="post-header">
        <div className="post-avatar">
          {post.author_avatar_url ? (
            <img src={post.author_avatar_url} alt="" />
          ) : (
            <div className="avatar-fallback">{avatarInitial(post.author_handle)}</div>
          )}
        </div>
        <div className="post-author-info">
          <div className="post-author-row">
            <span className="post-author-name">{post.author_display_name ?? post.author_handle}</span>
            <span className="post-author-handle">@{post.author_handle}</span>
          </div>
          <span className="post-time">{timeAgo(post.created_at)}</span>
        </div>
        <div className="post-menu-container" ref={menuRef}>
          <button className="post-menu-btn" onClick={() => setMenuOpen(!menuOpen)} aria-label="Post menu">⋯</button>
          {menuOpen && (
            <div className="post-dropdown-menu">
              <button
                className="post-dropdown-item"
                onClick={() => {
                  navigator.clipboard.writeText(post.uri);
                  setMenuOpen(false);
                  showToast("URI copied");
                }}
              >
                <span className="pdi-icon">🔗</span> Copy link
              </button>
              {isOwn && (
                <button
                  className="post-dropdown-item danger"
                  onClick={() => {
                    setDeleteOpen(true);
                    setMenuOpen(false);
                  }}
                >
                  <span className="pdi-icon">🗑</span> Delete post
                </button>
              )}
            </div>
          )}
        </div>
      </div>

      {/* Post text — mentions highlighted (FR-13 facets) */}
      {post.text && <PostText text={post.text} facets={embeds?.bytescape?.facets} />}

      {/* Mood / check-in / cross-post badge (FR-13, FR-14) */}
      <PostMeta post={post} />

      {/* Embeds */}
      {embeds?.images && embeds.images.length > 0 && <PostImages images={embeds.images} />}
      {embeds?.external && <ExternalEmbed embed={embeds.external} />}
      {embeds?.record && <QuoteEmbed record={embeds.record} />}

      {/* Actions */}
      <div className="post-actions">
        <button className={`post-action${liked ? " liked" : ""}`} onClick={handleLike} aria-label="Like">
          {liked ? "❤️" : "🤍"} <span className="action-count">{likeCount || ""}</span>
        </button>
        <button className="post-action" aria-label="Repost">
          🔁 <span className="action-count">{post.repost_count || ""}</span>
        </button>
        <button className="post-action" aria-label="Reply">
          💬 <span className="action-count">{post.reply_count || ""}</span>
        </button>
        <button
          className="post-action"
          aria-label="Share"
          onClick={() => {
            navigator.clipboard.writeText(post.uri);
            showToast("Link copied");
          }}
        >
          ↗
        </button>
      </div>

      <DeleteConfirmationPopup
        open={deleteOpen}
        title="Delete this post?"
        itemName={post.text.slice(0, 80) || "(no text)"}
        onCancel={() => setDeleteOpen(false)}
        onConfirm={handleDelete}
      />
    </div>
  );
}

import { useState, useRef, useEffect, useMemo } from "react";
import type { FeedPost, PostFacet, ReactionSummary } from "../../lib/types";
import {
  toggleRepost,
  toggleReaction,
  createPost,
  deletePost,
} from "../../lib/feed-api";
import { muteAccount } from "../../lib/mutes-api";
import { DeleteConfirmationPopup } from "../shared/DeleteConfirmationPopup";
import { showToast } from "../shared/Toast";
import { PostComments } from "./PostComments";

interface Props {
  post: FeedPost;
  onDelete?: (uri: string) => void;
  /** Viewer's AT DID — enables own-post delete + own-comment affordances. */
  viewerDid?: string;
}

/** FR-15 reaction picker set. ❤️ is the canonical like; the rest are local. */
const REACTION_EMOJIS = ["❤️", "👍", "🔥", "😄", "😂", "😮", "😢", "😡", "👎"];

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

/** Default reaction summary when a post carries none. */
function defaultReactions(post: FeedPost): ReactionSummary {
  const counts: Record<string, number> = {};
  if (post.like_count > 0) counts["❤️"] = post.like_count;
  return { counts, viewer_emoji: null };
}

export function PostCard({ post, onDelete, viewerDid }: Props) {
  const [reactions, setReactions] = useState<ReactionSummary>(() => post.reactions ?? defaultReactions(post));
  const [reposted, setReposted] = useState(!!post.viewer_repost);
  const [repostCount, setRepostCount] = useState(post.repost_count);
  const [commentCount, setCommentCount] = useState(post.reply_count);
  const [menuOpen, setMenuOpen] = useState(false);
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [deleted, setDeleted] = useState(false);
  const [pickerOpen, setPickerOpen] = useState(false);
  const [shareOpen, setShareOpen] = useState(false);
  const [commentsOpen, setCommentsOpen] = useState(false);
  const [shareText, setShareText] = useState("");
  const [sharing, setSharing] = useState(false);
  const [shareDone, setShareDone] = useState(false);
  const [repostBusy, setRepostBusy] = useState(false);
  const [muteBusy, setMuteBusy] = useState(false);
  const [muted, setMuted] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);
  const pickerRef = useRef<HTMLDivElement>(null);

  const viewerEmoji = reactions.viewer_emoji ?? null;

  // Close menus/pickers on outside click
  useEffect(() => {
    if (!menuOpen && !pickerOpen) return;
    const handler = (e: MouseEvent) => {
      const t = e.target as Node;
      if (menuRef.current && !menuRef.current.contains(t)) setMenuOpen(false);
      if (pickerRef.current && !pickerRef.current.contains(t)) setPickerOpen(false);
    };
    document.addEventListener("mousedown", handler);
    return () => document.removeEventListener("mousedown", handler);
  }, [menuOpen, pickerOpen]);

  if (deleted || muted) return null;

  const isOwn = !!viewerDid && post.author_did === viewerDid;

  /**
   * Mute the author from the post card (FR-26 sibling entry point to the
   * Settings mute list). The post disappears immediately; the settings list
   * stays in sync via bytescape:muteListChanged.
   */
  const handleMute = async () => {
    if (muteBusy || !viewerDid || post.author_did === viewerDid) return;
    setMuteBusy(true);
    try {
      await muteAccount(post.author_did);
      setMuted(true);
      setMenuOpen(false);
      showToast(`Muted @${post.author_handle} — their posts won't appear in your feed`);
      document.dispatchEvent(new CustomEvent("bytescape:muteListChanged"));
    } catch (err) {
      setMuteBusy(false);
      showToast(err instanceof Error ? err.message : "Failed to mute — try again", "error");
    }
  };

  /** Optimistic repost toggle with rollback (FR-15, app.bsky.feed.repost). */
  const handleRepost = async () => {
    if (repostBusy) return;
    const prevReposted = reposted;
    const prevCount = repostCount;
    setReposted(!prevReposted);
    setRepostCount(Math.max(0, prevCount + (prevReposted ? -1 : 1)));
    setRepostBusy(true);
    try {
      const resp = await toggleRepost(post.uri, post.cid);
      setReposted(resp.reposted);
      setRepostCount(resp.repost_count);
      // Reposts change what the server computes (banners on others' feeds);
      // a refetch is the honest local effect for this card's attribution.
      document.dispatchEvent(new CustomEvent("bytescape:refreshFeed"));
    } catch {
      // Rollback on failure.
      setReposted(prevReposted);
      setRepostCount(prevCount);
      showToast("Repost failed", "error");
    } finally {
      setRepostBusy(false);
    }
  };

  /** Toggle an emoji reaction (FR-15): optimistic + rollback. */
  const handleReact = async (emoji: string) => {
    const prevReactions = reactions;
    // Optimistic: apply toggle locally.
    const next = { ...reactions, counts: { ...reactions.counts } };
    if (viewerEmoji === emoji) {
      // Toggle off.
      delete next.counts[emoji];
      next.viewer_emoji = null;
    } else {
      // Switch: remove the previous emoji, add the new one.
      if (viewerEmoji && next.counts[viewerEmoji]) {
        const prev = next.counts[viewerEmoji] - 1;
        if (prev <= 0) delete next.counts[viewerEmoji];
        else next.counts[viewerEmoji] = prev;
      }
      next.counts[emoji] = (next.counts[emoji] ?? 0) + 1;
      next.viewer_emoji = emoji;
    }
    setReactions(next);
    try {
      const resp = await toggleReaction(post.uri, post.cid, emoji);
      setReactions(resp.reactions);
    } catch {
      // Rollback on failure.
      setReactions(prevReactions);
      showToast("Reaction failed", "error");
    }
  };

  /** Share dialog: empty comment → repost; comment → quote post (FR-15). */
  const handleShare = async () => {
    if (sharing) return;
    const comment = shareText.trim();
    setSharing(true);
    if (!comment) {
      // Empty comment → repost.
      try {
        await handleRepost();
        setShareDone(true);
        setTimeout(() => {
          setShareOpen(false);
          setShareDone(false);
          setShareText("");
        }, 1200);
      } catch {
        showToast("Repost failed", "error");
      } finally {
        setSharing(false);
      }
      return;
    }
    // Comment present → quote post: new post embedding the original.
    try {
      const created = await createPost({
        text: comment,
        quote: { uri: post.uri, cid: post.cid },
      });
      // Read-after-write: prepend the quote post locally (spec §4.1).
      document.dispatchEvent(new CustomEvent("bytescape:postCreated", { detail: { post: created.post } }));
      setShareDone(true);
      setTimeout(() => {
        setShareOpen(false);
        setShareDone(false);
        setShareText("");
      }, 1200);
    } catch (e) {
      showToast(e instanceof Error ? e.message : "Quote failed", "error");
    } finally {
      setSharing(false);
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

  // Inline badges for emojis other than the viewer's, sorted by count desc.
  const otherBadges = useMemo(() => {
    const entries = Object.entries(reactions.counts)
      .filter(([e]) => e !== viewerEmoji && (reactions.counts[e] ?? 0) > 0)
      .sort((a, b) => b[1] - a[1]);
    return entries.slice(0, 3);
  }, [reactions.counts, viewerEmoji]);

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
              {!isOwn && (
                <button
                  className="post-dropdown-item"
                  onClick={handleMute}
                  disabled={muteBusy}
                >
                  <span className="pdi-icon">🔇</span> {muteBusy ? "Muting…" : `Mute @${post.author_handle}`}
                </button>
              )}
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
        <div className="reaction-zone" ref={pickerRef}>
          <button
            className={`post-action reaction-main${viewerEmoji ? " reacted" : ""}`}
            onClick={() => setPickerOpen(!pickerOpen)}
            aria-label="React"
            aria-expanded={pickerOpen}
            title={viewerEmoji ? `Your reaction: ${viewerEmoji}` : "React"}
          >
            <span className="reaction-main-emoji">{viewerEmoji ?? "❤️"}</span>
            <span className="action-count">
              {viewerEmoji
                ? (reactions.counts[viewerEmoji] ?? 0) || ""
                : (reactions.counts["❤️"] ?? 0) || ""}
            </span>
          </button>
          {otherBadges.map(([emoji, count]) => (
            <button
              key={emoji}
              className="post-action reaction-badge"
              onClick={() => handleReact(emoji)}
              title={`${emoji} ${count}`}
              aria-label={`React with ${emoji}`}
            >
              <span>{emoji}</span>
              <span className="action-count">{count}</span>
            </button>
          ))}
          {pickerOpen && (
            <div className="reaction-picker">
              {REACTION_EMOJIS.map((emoji) => (
                <button
                  key={emoji}
                  className={`reaction-option${viewerEmoji === emoji ? " active" : ""}`}
                  onClick={() => {
                    handleReact(emoji);
                    setPickerOpen(false);
                  }}
                  title={`${emoji} — ${reactions.counts[emoji] ?? 0}`}
                  aria-label={`${emoji} (${reactions.counts[emoji] ?? 0})`}
                >
                  <span className="reaction-option-emoji">{emoji}</span>
                  <span className="reaction-option-count">{reactions.counts[emoji] ?? 0}</span>
                </button>
              ))}
            </div>
          )}
        </div>
        <button
          className={`post-action${reposted ? " reposted" : ""}`}
          onClick={handleRepost}
          aria-label={reposted ? "Undo repost" : "Repost"}
          title={reposted ? "Undo repost" : "Repost"}
        >
          🔁 <span className="action-count">{repostCount || ""}</span>
        </button>
        <button
          className={`post-action${commentsOpen ? " active" : ""}`}
          onClick={() => setCommentsOpen(!commentsOpen)}
          aria-label="Comments"
          aria-expanded={commentsOpen}
        >
          💬 <span className="action-count">{commentCount || ""}</span>
        </button>
        <button className="post-action" aria-label="Share" onClick={() => setShareOpen(true)}>
          ↗
        </button>
      </div>

      {/* Comment thread (FR-15) */}
      {commentsOpen && (
        <PostComments
          postUri={post.uri}
          viewerDid={viewerDid}
          onCountChange={setCommentCount}
        />
      )}

      {/* Share / quote dialog (FR-15) */}
      {shareOpen && (
        <div className="share-overlay" onClick={() => !sharing && setShareOpen(false)}>
          <div className="share-dialog" onClick={(e) => e.stopPropagation()}>
            <div className="share-header">
              <span className="share-title">QUOTE POST</span>
              <button className="share-close" onClick={() => setShareOpen(false)} aria-label="Close">✕</button>
            </div>
            <div className="quote-preview">
              <div className="quote-preview-header">
                <span className="quote-preview-name">{post.author_display_name ?? post.author_handle}</span>
                <span className="quote-preview-handle">@{post.author_handle}</span>
              </div>
              <div className="quote-preview-text">{post.text || "(no text)"}</div>
            </div>
            <textarea
              className="share-textarea"
              value={shareText}
              onChange={(e) => setShareText(e.target.value)}
              placeholder="Add a comment… (leave empty to repost)"
              maxLength={300}
              autoFocus
            />
            <div className="share-footer">
              <span className="share-hint">
                {shareText.trim() ? "Comment → quote post" : "Empty → repost"}
              </span>
              <div className="share-actions">
                <button className="share-cancel" onClick={() => setShareOpen(false)} disabled={sharing}>
                  Cancel
                </button>
                <button className="share-submit" onClick={handleShare} disabled={sharing}>
                  {sharing ? "Sharing…" : shareDone ? "Shared! ✓" : "Share"}
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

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

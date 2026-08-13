import { useCallback, useEffect, useMemo, useRef, useState, type ReactElement } from "react";
import type { PostComment } from "../../lib/types";
import { fetchComments, createComment, deleteComment } from "../../lib/feed-api";
import { showToast } from "../shared/Toast";

interface Props {
  postUri: string;
  /** Viewer's AT DID — enables delete affordances on own comments. */
  viewerDid?: string;
  /** Report the live comment count up so the card's 💬 badge stays honest. */
  onCountChange?: (count: number) => void;
}

function timeAgo(iso: string): string {
  const diff = Date.now() - new Date(iso).getTime();
  const mins = Math.floor(diff / 60000);
  if (mins < 1) return "now";
  if (mins < 60) return `${mins}m`;
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return `${hrs}h`;
  return `${Math.floor(hrs / 24)}d`;
}

function avatarInitial(handle: string): string {
  const clean = handle.replace(/^@/, "");
  return clean.charAt(0).toUpperCase() || "?";
}

let tmpId = 0;

/**
 * Comment thread for one post (FR-15). Fetches all comments once on mount,
 * renders them threaded via `parent_id` (replies indent under their parent),
 * and provides a root composer plus per-comment reply composers.
 * Comment creation is optimistic with rollback on failure.
 */
export function PostComments({ postUri, viewerDid, onCountChange }: Props) {
  const [comments, setComments] = useState<PostComment[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [rootText, setRootText] = useState("");
  const [replyFor, setReplyFor] = useState<string | null>(null); // comment id being replied to
  const [replyText, setReplyText] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const rootInputRef = useRef<HTMLInputElement>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const list = await fetchComments(postUri);
      setComments(list);
      onCountChange?.(list.length);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Failed to load comments");
    } finally {
      setLoading(false);
    }
  }, [postUri, onCountChange]);

  useEffect(() => {
    load();
  }, [load]);

  // Group by parent id for threaded rendering (any depth; render indents).
  const byParent = useMemo(() => {
    const map = new Map<string | null, PostComment[]>();
    for (const c of comments) {
      const key = c.parent_id ?? null;
      const list = map.get(key) ?? [];
      list.push(c);
      map.set(key, list);
    }
    return map;
  }, [comments]);

  const submit = async (parentId: string | null, text: string) => {
    const body = text.trim();
    if (!body || submitting) return;
    setSubmitting(true);
    const temp: PostComment = {
      id: `tmp-${++tmpId}`,
      post_uri: postUri,
      parent_id: parentId,
      author_did: viewerDid ?? "",
      author_handle: "@you",
      author_display_name: null,
      author_avatar_url: null,
      text: body,
      created_at: new Date().toISOString(),
    };
    // Optimistic append, then replace with the server's record. Counts are
    // updated inside the state updater so they never go stale.
    setComments((prev) => {
      const next = [...prev, temp];
      onCountChange?.(next.length);
      return next;
    });
    try {
      const created = await createComment(postUri, body, parentId);
      setComments((prev) => {
        const next = prev.map((c) => (c.id === temp.id ? created : c));
        onCountChange?.(next.length);
        return next;
      });
    } catch (e) {
      // Rollback on failure (FR-15 optimistic contract).
      setComments((prev) => {
        const next = prev.filter((c) => c.id !== temp.id);
        onCountChange?.(next.length);
        return next;
      });
      showToast(e instanceof Error ? e.message : "Comment failed", "error");
    } finally {
      setSubmitting(false);
    }
  };

  const handleRootSubmit = async () => {
    const text = rootText;
    setRootText("");
    await submit(null, text);
    rootInputRef.current?.focus();
  };

  const handleReplySubmit = async (parentId: string) => {
    const text = replyText;
    setReplyText("");
    setReplyFor(null);
    await submit(parentId, text);
  };

  const handleDelete = async (comment: PostComment) => {
    setComments((prev) => {
      const next = prev.filter((c) => c.id !== comment.id);
      onCountChange?.(next.length);
      return next;
    });
    try {
      await deleteComment(comment.id);
      showToast("Comment deleted");
    } catch (e) {
      // Rollback on failure.
      setComments((prev) => {
        const next = [...prev, comment];
        onCountChange?.(next.length);
        return next;
      });
      showToast(e instanceof Error ? e.message : "Delete failed", "error");
    }
  };

  const renderComment = (comment: PostComment, depth: number): ReactElement => {
    const replies = byParent.get(comment.id) ?? [];
    const isOwn = !!viewerDid && comment.author_did === viewerDid;
    return (
      <div key={comment.id} className={`comment-item depth-${Math.min(depth, 3)}`}>
        <div className="comment-main">
          <div className="comment-avatar">
            {comment.author_avatar_url ? (
              <img src={comment.author_avatar_url} alt="" loading="lazy" />
            ) : (
              <div className="avatar-fallback">{avatarInitial(comment.author_handle ?? comment.author_did)}</div>
            )}
          </div>
          <div className="comment-body">
            <div className="comment-header">
              <span className="comment-author">
                {comment.author_display_name ?? comment.author_handle ?? comment.author_did}
              </span>
              {comment.author_handle && comment.author_handle !== "@you" && (
                <span className="comment-handle">@{comment.author_handle.replace(/^@/, "")}</span>
              )}
              <span className="comment-time">{timeAgo(comment.created_at)}</span>
              <span className="comment-spacer" />
              {isOwn && (
                <button
                  className="comment-del"
                  aria-label="Delete comment"
                  title="Delete comment"
                  onClick={() => handleDelete(comment)}
                >
                  🗑
                </button>
              )}
            </div>
            <div className="comment-text">{comment.text}</div>
            <button
              className="comment-reply-btn"
              onClick={() => {
                setReplyFor(replyFor === comment.id ? null : comment.id);
                setReplyText("");
              }}
            >
              ↩ Reply
            </button>
            {replyFor === comment.id && (
              <div className="comment-inline-composer">
                <input
                  autoFocus
                  value={replyText}
                  onChange={(e) => setReplyText(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && !e.shiftKey) {
                      e.preventDefault();
                      handleReplySubmit(comment.id);
                    }
                    if (e.key === "Escape") setReplyFor(null);
                  }}
                  placeholder={`Reply to ${comment.author_handle ?? "comment"}…`}
                  maxLength={300}
                />
                <button
                  className="comment-inline-post"
                  disabled={!replyText.trim() || submitting}
                  onClick={() => handleReplySubmit(comment.id)}
                >
                  Post
                </button>
              </div>
            )}
          </div>
        </div>
        {replies.length > 0 && (
          <div className="comment-replies">
            {replies.map((r) => renderComment(r, depth + 1))}
          </div>
        )}
      </div>
    );
  };

  const topLevel = byParent.get(null) ?? [];

  if (loading) {
    return (
      <div className="post-comments">
        <div className="comments-loading">{"> LOADING COMMENTS…"}</div>
      </div>
    );
  }

  return (
    <div className="post-comments">
      {error && (
        <div className="comments-error">
          <span>{error}</span>
          <button onClick={load}>{"> RETRY"}</button>
        </div>
      )}
      {!error && (
        <>
          {topLevel.length === 0 ? (
            <div className="comments-empty">No comments yet — start the thread.</div>
          ) : (
            <div className="comments-thread">{topLevel.map((c) => renderComment(c, 0))}</div>
          )}
          <div className="comment-composer">
            <input
              ref={rootInputRef}
              value={rootText}
              onChange={(e) => setRootText(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey) {
                  e.preventDefault();
                  handleRootSubmit();
                }
              }}
              placeholder="> WRITE A COMMENT…"
              maxLength={300}
            />
            <button
              className="comment-composer-post"
              disabled={!rootText.trim() || submitting}
              onClick={handleRootSubmit}
            >
              Post
            </button>
          </div>
        </>
      )}
    </div>
  );
}

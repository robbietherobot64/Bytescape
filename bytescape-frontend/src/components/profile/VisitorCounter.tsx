/**
 * VisitorCounter — old-school hit counter widget (spec 6.8, round-3 decision).
 * Counts every profile page load server-side (owner included). Retro odometer
 * digits (fixed width, leading zeros, layout never jumps). Decoupled 📝
 * comment button (login required) opening the comment popup; comments appear
 * in the widget's recent list; owner deletes; deletion never touches the count.
 */
import { useCallback, useEffect, useState } from "react";
import type { CommentEntry, Profile } from "../../lib/profile-types";
import { fetchComments, postComment, deleteComment } from "../../lib/profile-api";
import { formatTime, displayHandle } from "../../lib/format";
import { showToast } from "../shared/Toast";

interface Props {
  profile: Profile;
}

/** Pad the count to 6 digits for the odometer look. */
function odometerDigits(count: number): string[] {
  return String(Math.min(count, 999999)).padStart(6, "0").split("");
}

export function VisitorCounter({ profile }: Props) {
  const [comments, setComments] = useState<CommentEntry[]>([]);
  const [popupOpen, setPopupOpen] = useState(false);
  const [text, setText] = useState("");
  const [submitting, setSubmitting] = useState(false);

  const load = useCallback(() => {
    fetchComments(profile.username)
      .then(setComments)
      .catch(() => {});
  }, [profile.username]);

  useEffect(() => {
    load();
  }, [load]);

  const submit = async () => {
    if (!text.trim() || submitting) return;
    setSubmitting(true);
    try {
      const entry = await postComment(profile.username, text.trim());
      setComments((prev) => [entry, ...prev]);
      setText("");
      setPopupOpen(false);
      showToast("Comment posted");
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Failed to post comment", "error");
    } finally {
      setSubmitting(false);
    }
  };

  const remove = async (id: string) => {
    try {
      await deleteComment(profile.username, id);
      setComments((prev) => prev.filter((c) => c.id !== id));
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Failed to delete comment", "error");
    }
  };

  return (
    <div className="visitor-counter">
      <div className="widget-header">
        <span className="widget-title">👁 Visitor Counter</span>
      </div>
      <div className="widget-body">
        <div className="vc-digits" role="img" aria-label={`You are visitor number ${profile.visitor_count}`}>
          {odometerDigits(profile.visitor_count).map((d, i) => (
            <span className="vc-digit" key={i}>{d}</span>
          ))}
        </div>
        <div className="vc-caption">You are visitor № {profile.visitor_count.toLocaleString()}</div>

        <button className="vc-comment-btn" onClick={() => setPopupOpen(true)} aria-label="Leave a comment">
          📝 Leave a comment
        </button>

        {comments.length > 0 && (
          <div className="vc-comments">
            {comments.map((c) => (
              <div className="vc-comment" key={c.id}>
                <span className="vc-comment-author">{displayHandle(c.author_handle)}</span>
                <span className="vc-comment-text">— "{c.text}"</span>
                <span className="vc-comment-time">{formatTime(c.created_at)}</span>
                {c.deletable && (
                  <button className="vc-comment-del" onClick={() => remove(c.id)} aria-label="Delete comment">✕</button>
                )}
              </div>
            ))}
          </div>
        )}
      </div>

      {popupOpen && (
        <div className="comment-popup-overlay" onClick={(e) => { if (e.target === e.currentTarget) setPopupOpen(false); }}>
          <div className="comment-popup" role="dialog" aria-label="Leave a comment">
            <div className="cp-header">
              <span className="cp-title">💬 Leave a comment</span>
              <button className="cp-close" onClick={() => setPopupOpen(false)} aria-label="Close">✕</button>
            </div>
            <textarea
              className="cp-textarea"
              value={text}
              onChange={(e) => setText(e.target.value)}
              placeholder="Say something nice…"
              rows={3}
              aria-label="Comment text"
              autoFocus
            />
            <div className="cp-actions">
              <button className="cp-cancel" onClick={() => setPopupOpen(false)}>Cancel</button>
              <button className="cp-submit" onClick={submit} disabled={submitting || !text.trim()}>
                {submitting ? "Posting..." : "Post"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

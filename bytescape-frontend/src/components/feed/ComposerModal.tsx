import { useState, useRef, useEffect } from "react";
import { createPost, countGraphemes } from "../../lib/feed-api";
import type { FeedPost } from "../../lib/types";
import { showToast } from "../shared/Toast";

const MAX_GRAPHEMES = 300;

interface Props {
  open: boolean;
  onClose: () => void;
  onPost: (post: FeedPost) => void;
}

/**
 * ComposerModal — post creation. Grapheme-accurate counting (v2 defect #10 fix).
 * Bluesky cross-post toggle (FR-14). No visibility select (deferred FR-16).
 */
export function ComposerModal({ open, onClose, onPost }: Props) {
  const [text, setText] = useState("");
  const [crosspost, setCrosspost] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const textareaRef = useRef<HTMLTextAreaElement>(null);

  const graphemes = countGraphemes(text);
  const overLimit = graphemes > MAX_GRAPHEMES;

  useEffect(() => {
    if (open) {
      setText("");
      setError(null);
      setTimeout(() => textareaRef.current?.focus(), 100);
    }
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;

  const handleSubmit = async () => {
    if (!text.trim() || overLimit || submitting) return;
    setSubmitting(true);
    setError(null);
    try {
      const post = await createPost({ text: text.trim() });
      onPost(post);
      showToast("Post created!");
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create post");
    }
    setSubmitting(false);
  };

  return (
    <div className="composer-overlay" onClick={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="composer-modal" role="dialog" aria-modal="true" aria-label="Compose post">
        <div className="composer-header">
          <span className="ch-title">New Post</span>
          <button className="ch-close" onClick={onClose} aria-label="Close">✕</button>
        </div>
        <div className="composer-body">
          <textarea
            ref={textareaRef}
            className="composer-textarea"
            value={text}
            onChange={(e) => setText(e.target.value)}
            placeholder="What's on your mind?"
            rows={5}
          />
          {error && (
            <div style={{ color: "var(--danger)", fontSize: 11, marginTop: 8 }}>{error}</div>
          )}
        </div>
        <div className="composer-footer">
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <label className="composer-crosspost" style={{ display: "flex", alignItems: "center", gap: 4, fontSize: 11, color: "var(--text-muted)" }}>
              <input type="checkbox" checked={crosspost} onChange={(e) => setCrosspost(e.target.checked)} />
              🦋 Bluesky
            </label>
          </div>
          <div className="composer-right">
            <span className={`composer-char-count${overLimit ? " over" : ""}`}>
              {graphemes}/{MAX_GRAPHEMES}
            </span>
            <button
              className="composer-submit"
              disabled={!text.trim() || overLimit || submitting}
              onClick={handleSubmit}
            >
              {submitting ? "Posting..." : "Post"}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

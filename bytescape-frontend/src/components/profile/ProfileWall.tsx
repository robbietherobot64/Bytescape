/**
 * ProfileWall — the wall widget (FR-24, launch scope, spec 6.4).
 * v1 guestbook skin kept: "📖 Sign My Guestbook!", zebra entries.
 * App-DB storage, login-required posting, owner-delete, owner notification.
 */
import { useCallback, useEffect, useState } from "react";
import type { WallEntry } from "../../lib/profile-types";
import { fetchWall, postWall, deleteWall } from "../../lib/profile-api";
import { formatTime, displayHandle } from "../../lib/format";
import { showToast } from "../shared/Toast";

interface Props {
  username: string;
  isOwn: boolean;
}

export function ProfileWall({ username, isOwn }: Props) {
  const [entries, setEntries] = useState<WallEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [text, setText] = useState("");
  const [submitting, setSubmitting] = useState(false);

  const load = useCallback(() => {
    fetchWall(username)
      .then(setEntries)
      .catch(() => {})
      .finally(() => setLoading(false));
  }, [username]);

  useEffect(() => {
    load();
  }, [load]);

  const submit = async () => {
    if (!text.trim() || submitting) return;
    setSubmitting(true);
    try {
      const entry = await postWall(username, text.trim());
      setEntries((prev) => [entry, ...prev]);
      setText("");
      showToast("Wall entry posted");
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Failed to post", "error");
    } finally {
      setSubmitting(false);
    }
  };

  const remove = async (id: string) => {
    try {
      await deleteWall(username, id);
      setEntries((prev) => prev.filter((e) => e.id !== id));
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Failed to delete", "error");
    }
  };

  return (
    <div className="profile-wall">
      <div className="widget-header">
        <span className="widget-title">📖 Sign My Guestbook!</span>
      </div>
      <div className="widget-body">
        {!isOwn && (
          <div className="wall-form">
            <textarea
              value={text}
              onChange={(e) => setText(e.target.value)}
              placeholder="Leave a note for the owner…"
              rows={2}
              aria-label="Wall entry"
            />
            <button className="wall-submit" onClick={submit} disabled={submitting || !text.trim()}>
              {submitting ? "Posting..." : "Submit Entry"}
            </button>
          </div>
        )}

        {loading ? (
          <div className="widget-empty">Loading guestbook…</div>
        ) : entries.length === 0 ? (
          <div className="widget-empty">The guestbook is empty. Be the first to sign!</div>
        ) : (
          <div className="wall-entries">
            {entries.map((e, i) => (
              <div className={`wall-entry${i % 2 === 1 ? " zebra" : ""}`} key={e.id}>
                <div className="wall-entry-head">
                  <span className="wall-author">{displayHandle(e.author_handle)}</span>
                  <span className="wall-time">{formatTime(e.created_at)}</span>
                  {e.deletable && (
                    <button className="wall-del" onClick={() => remove(e.id)} aria-label="Delete entry">✕</button>
                  )}
                </div>
                <div className="wall-text">{e.text}</div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}

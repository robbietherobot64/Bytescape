import { useCallback, useEffect, useRef, useState } from "react";
import {
  createPost,
  countGraphemes,
  searchSources,
  uploadMedia,
} from "../../lib/feed-api";
import { fetchAccountInfo, startBlueskyAuth, type LinkedAccountInfo } from "../../lib/api";
import type { CrossPostResult, FeedPost, SearchResult } from "../../lib/types";
import { showToast } from "../shared/Toast";

const MAX_GRAPHEMES = 300;
const MAX_IMAGES = 4;

interface Props {
  open: boolean;
  onClose: () => void;
  onPost: (post: FeedPost) => void;
}

/** A pending media attachment: uploaded to /api/media/upload, referenced by CID. */
interface Attachment {
  cid: string;
  url: string;
  alt: string;
  mime_type: string;
  width?: number;
  height?: number;
  uploading: boolean;
}

/** An @mention facet with UTF-8 byte offsets into the post text. */
interface Mention {
  handle: string;
  did: string;
  start: number;
  end: number;
}

const MOODS = [
  { emoji: "😊", label: "feeling happy" },
  { emoji: "🔥", label: "on fire" },
  { emoji: "🤔", label: "thinking" },
  { emoji: "🤩", label: "amazed" },
  { emoji: "🎉", label: "celebrating" },
  { emoji: "💪", label: "motivated" },
  { emoji: "😴", label: "sleepy" },
  { emoji: "😢", label: "feeling down" },
] as const;

/** UTF-8 byte length of a string (facet index contract). */
export function utf8ByteLength(s: string): number {
  return new TextEncoder().encode(s).length;
}

/**
 * Re-derive mention facet byte offsets by locating `@handle` tokens in the
 * current text. Survives edits before/after mentions; a mention whose text
 * was edited away is dropped (its `did` is only valid while the token exists).
 */
export function rebuildMentions(text: string, mentions: Mention[]): Mention[] {
  const out: Mention[] = [];
  const taken = new Set<number>();
  for (const m of mentions) {
    const needle = `@${m.handle.replace(/^@/, "")}`;
    let searchFrom = 0;
    let found = -1;
    while (true) {
      const idx = text.indexOf(needle, searchFrom);
      if (idx === -1) break;
      if (!taken.has(idx)) {
        found = idx;
        break;
      }
      searchFrom = idx + 1;
    }
    if (found === -1) continue;
    taken.add(found);
    out.push({
      handle: m.handle,
      did: m.did,
      start: utf8ByteLength(text.slice(0, found)),
      end: utf8ByteLength(text.slice(0, found + needle.length)),
    });
  }
  return out;
}

/** Match an in-progress `@query` token ending at the cursor. */
export function matchMentionToken(text: string, cursor: number): { start: number; end: number; query: string } | null {
  const before = text.slice(0, cursor);
  const m = before.match(/(?:^|\s)@([A-Za-z0-9._-]*)$/);
  if (!m) return null;
  return { start: cursor - m[0].length, end: cursor, query: m[1] ?? "" };
}

/**
 * ComposerModal — post creation (FR-13) + Bluesky cross-post toggle (FR-14).
 * Rich text, media attachments, mentions, check-ins, mood prefixes, link
 * attachments; empty posts are rejected; cross-post failures never block the
 * Bytescape post and surface as per-platform results.
 */
export function ComposerModal({ open, onClose, onPost }: Props) {
  const [text, setText] = useState("");
  const [crosspost, setCrosspost] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [attachments, setAttachments] = useState<Attachment[]>([]);
  const [mentions, setMentions] = useState<Mention[]>([]);
  const [mood, setMood] = useState<string | null>(null);
  const [checkIn, setCheckIn] = useState<{ name: string; lat?: number; lon?: number } | null>(null);
  const [link, setLink] = useState<string | null>(null);
  const [results, setResults] = useState<CrossPostResult[] | null>(null);

  // Mention autocomplete
  const [mentionMenu, setMentionMenu] = useState<{ start: number; end: number } | null>(null);
  const [mentionResults, setMentionResults] = useState<SearchResult[]>([]);
  const [mentionSearching, setMentionSearching] = useState(false);

  // Check-in / link inline editors
  const [editingCheckIn, setEditingCheckIn] = useState(false);
  const [checkInDraft, setCheckInDraft] = useState("");
  const [editingLink, setEditingLink] = useState(false);
  const [linkDraft, setLinkDraft] = useState("");
  const [moodOpen, setMoodOpen] = useState(false);

  // Cross-post availability (FR-14): needs a linked Bluesky OAuth account.
  const [blueskyLinked, setBlueskyLinked] = useState(false);
  const [linkingBluesky, setLinkingBluesky] = useState(false);

  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);

  const graphemes = countGraphemes(text);
  const overLimit = graphemes > MAX_GRAPHEMES;
  const hasContent = text.trim().length > 0 || attachments.length > 0 || !!link;

  const refreshBlueskyLink = useCallback(async () => {
    try {
      const info = await fetchAccountInfo();
      const linked = info.linked_accounts.some(
        (a: LinkedAccountInfo) => a.provider === "bluesky" && a.can_crosspost,
      );
      setBlueskyLinked(linked);
    } catch {
      setBlueskyLinked(false);
    }
  }, []);

  useEffect(() => {
    if (open) {
      setText("");
      setError(null);
      setCrosspost(false);
      setAttachments([]);
      setMentions([]);
      setMood(null);
      setCheckIn(null);
      setLink(null);
      setResults(null);
      setMentionMenu(null);
      setEditingCheckIn(false);
      setEditingLink(false);
      setMoodOpen(false);
      void refreshBlueskyLink();
      setTimeout(() => textareaRef.current?.focus(), 100);
    }
  }, [open, refreshBlueskyLink]);

  // Re-check cross-post availability when an account gets linked.
  useEffect(() => {
    const handler = () => void refreshBlueskyLink();
    document.addEventListener("bytescape:accountLinked", handler);
    return () => document.removeEventListener("bytescape:accountLinked", handler);
  }, [refreshBlueskyLink]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (mentionMenu) {
          setMentionMenu(null);
          return;
        }
        onClose();
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [open, onClose, mentionMenu]);

  // Mention autocomplete: watch the token ending at the caret.
  const handleTextChange = (value: string) => {
    setText(value);
    setMentions((prev) => rebuildMentions(value, prev));
    const sel = textareaRef.current;
    const cursor = sel?.selectionStart ?? value.length;
    const tok = matchMentionToken(value, cursor);
    if (tok && (tok.query.length > 0 || value.slice(0, cursor).endsWith("@"))) {
      if (tok.query.length === 0) {
        setMentionResults([]);
        setMentionMenu({ start: tok.start, end: tok.end });
        return;
      }
      setMentionMenu({ start: tok.start, end: tok.end });
      setMentionSearching(true);
      searchSources(tok.query, "people")
        .then((r) => setMentionResults(r.slice(0, 6)))
        .catch(() => setMentionResults([]))
        .finally(() => setMentionSearching(false));
    } else {
      setMentionMenu(null);
    }
  };

  const pickMention = (s: SearchResult) => {
    if (!mentionMenu) return;
    const handle = s.handle.replace(/^@/, "");
    const mentionText = `@${handle}`;
    const replacement = `${mentionText} `;
    const newText = text.slice(0, mentionMenu.start) + replacement + text.slice(mentionMenu.end);
    setText(newText);
    setMentions((prev) => {
      const merged = rebuildMentions(newText, [
        ...prev,
        { handle, did: s.did, start: 0, end: 0 },
      ]);
      return merged;
    });
    setMentionMenu(null);
    requestAnimationFrame(() => {
      const el = textareaRef.current;
      if (el) {
        const pos = mentionMenu.start + replacement.length;
        el.focus();
        el.setSelectionRange(pos, pos);
      }
    });
  };

  // Media attachments: upload immediately, keep the CID for the post.
  const handleFiles = async (files: FileList | null) => {
    if (!files || files.length === 0) return;
    const room = MAX_IMAGES - attachments.length;
    const picked = Array.from(files).slice(0, Math.max(room, 0));
    for (const file of picked) {
      const localUrl = URL.createObjectURL(file);
      setAttachments((prev) => [
        ...prev,
        { cid: "", url: localUrl, alt: "", mime_type: file.type, uploading: true },
      ]);
      try {
        const up = await uploadMedia(file);
        // Resolve dimensions for the aspect-ratio hint (embeds render).
        let width: number | undefined;
        let height: number | undefined;
        try {
          const img = new Image();
          img.src = up.url;
          await img.decode();
          width = img.naturalWidth || undefined;
          height = img.naturalHeight || undefined;
        } catch { /* non-decodable preview — leave ratio unset */ }
        setAttachments((prev) =>
          prev.map((a) =>
            a.url === localUrl
              ? {
                  cid: up.cid,
                  url: up.url,
                  alt: a.alt,
                  mime_type: up.mime_type,
                  width,
                  height,
                  uploading: false,
                }
              : a,
          ),
        );
      } catch (err) {
        setAttachments((prev) => prev.filter((a) => a.url !== localUrl));
        showToast(err instanceof Error ? err.message : "Media upload failed", "error");
      }
    }
    if (fileInputRef.current) fileInputRef.current.value = "";
  };

  const removeAttachment = (url: string) => {
    setAttachments((prev) => prev.filter((a) => a.url !== url));
  };

  const setAttachmentAlt = (url: string, alt: string) => {
    setAttachments((prev) => prev.map((a) => (a.url === url ? { ...a, alt } : a)));
  };

  // Check-in: free-text place name (+ browser location when permitted).
  const applyCheckIn = () => {
    const name = checkInDraft.trim();
    if (name) setCheckIn((prev) => ({ name, lat: prev?.lat, lon: prev?.lon }));
    setEditingCheckIn(false);
    setCheckInDraft("");
  };

  const geolocateCheckIn = () => {
    if (!("geolocation" in navigator)) {
      showToast("Geolocation is not available", "error");
      return;
    }
    navigator.geolocation.getCurrentPosition(
      (pos) => {
        const name = checkInDraft.trim() || "My location";
        setCheckIn({ name, lat: pos.coords.latitude, lon: pos.coords.longitude });
        setEditingCheckIn(false);
        setCheckInDraft("");
      },
      () => showToast("Could not determine your location", "error"),
      { timeout: 8000 },
    );
  };

  const applyLink = () => {
    const raw = linkDraft.trim();
    try {
      const u = new URL(raw.startsWith("http") ? raw : `https://${raw}`);
      setLink(u.href);
      setEditingLink(false);
      setLinkDraft("");
    } catch {
      showToast("Enter a valid URL", "error");
    }
  };

  const connectBluesky = async () => {
    setLinkingBluesky(true);
    try {
      const { authorization_url } = await startBlueskyAuth();
      window.location.href = authorization_url;
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Could not start Bluesky linking", "error");
      setLinkingBluesky(false);
    }
  };

  if (!open) return null;

  const handleSubmit = async () => {
    if (!hasContent || overLimit || submitting) return;
    setSubmitting(true);
    setError(null);
    setResults(null);
    try {
      const res = await createPost({
        text: text.trim(),
        mentions: rebuildMentions(text, mentions),
        check_in: checkIn ?? undefined,
        mood: mood ?? undefined,
        link: link ?? undefined,
        images: attachments
          .filter((a) => !a.uploading && a.cid)
          .map((a) => ({
            cid: a.cid,
            alt: a.alt,
            mime_type: a.mime_type,
            width: a.width,
            height: a.height,
          })),
        crosspost,
      });

      const resultsArr = res.crosspost_results ?? [];
      setResults(resultsArr);
      onPost(res.post);
      document.dispatchEvent(
        new CustomEvent("bytescape:postCreated", { detail: { post: res.post } }),
      );

      const bsky = resultsArr.find((r) => r.platform === "bluesky");
      const bskyOk = !crosspost || (bsky ? bsky.ok : true);
      if (bskyOk && resultsArr.every((r) => r.ok)) {
        showToast("Post created!");
        onClose();
      } else if (bskyOk) {
        showToast("Post created!");
        onClose();
      } else {
        showToast("Posted to Bytescape — Bluesky cross-post failed", "error");
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create post");
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="composer-overlay" onClick={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="composer-modal" role="dialog" aria-modal="true" aria-label="Compose post">
        <div className="composer-header">
          <span className="ch-title">New Post</span>
          <button className="ch-close" onClick={onClose} aria-label="Close">✕</button>
        </div>

        <div className="composer-body">
          <div className="composer-textarea-wrap">
            <textarea
              ref={textareaRef}
              className="composer-textarea"
              value={text}
              onChange={(e) => handleTextChange(e.target.value)}
              onKeyDown={(e) => {
                if (mentionMenu && e.key === "Enter" && mentionResults.length > 0) {
                  const first = mentionResults[0];
                  if (first) {
                    e.preventDefault();
                    pickMention(first);
                  }
                }
                if (mentionMenu && e.key === "ArrowDown") e.preventDefault();
              }}
              placeholder="What's on your mind?"
              rows={5}
            />
            {mentionMenu && (
              <div className="composer-mention-menu" ref={menuRef}>
                {mentionSearching && <div className="composer-mention-empty">Searching…</div>}
                {!mentionSearching && mentionResults.length === 0 && (
                  <div className="composer-mention-empty">No matching people</div>
                )}
                {mentionResults.map((s) => (
                  <button
                    key={s.did}
                    className="composer-mention-item"
                    onClick={() => pickMention(s)}
                  >
                    <span className="cm-avatar">
                      {s.avatar_url ? (
                        <img src={s.avatar_url} alt="" />
                      ) : (
                        <span className="avatar-fallback">
                          {(s.handle.replace(/^@/, "").charAt(0) || "?").toUpperCase()}
                        </span>
                      )}
                    </span>
                    <span className="cm-meta">
                      <span className="cm-name">{s.display_name ?? s.handle}</span>
                      <span className="cm-handle">@{s.handle}</span>
                    </span>
                    <span className="cm-add">+</span>
                  </button>
                ))}
              </div>
            )}
          </div>

          {attachments.length > 0 && (
            <div className="composer-media-grid">
              {attachments.map((a) => (
                <div className="composer-media-item" key={a.url}>
                  <img src={a.url} alt={a.alt || "attachment"} />
                  {a.uploading && <div className="cm-uploading">↑</div>}
                  <button
                    className="cm-remove"
                    onClick={() => removeAttachment(a.url)}
                    aria-label="Remove attachment"
                  >✕</button>
                  {!a.uploading && (
                    <input
                      className="cm-alt"
                      type="text"
                      value={a.alt}
                      onChange={(e) => setAttachmentAlt(a.url, e.target.value)}
                      placeholder="Alt text…"
                    />
                  )}
                </div>
              ))}
            </div>
          )}

          {checkIn && (
            <div className="composer-inline-row">
              <span>📍 {checkIn.name}</span>
              {typeof checkIn.lat === "number" && typeof checkIn.lon === "number" && (
                <span className="composer-inline-sub">
                  {checkIn.lat.toFixed(4)}, {checkIn.lon.toFixed(4)}
                </span>
              )}
              <button onClick={() => setCheckIn(null)} aria-label="Remove check-in">✕</button>
            </div>
          )}

          {editingCheckIn && (
            <div className="composer-inline-edit">
              <input
                autoFocus
                type="text"
                value={checkInDraft}
                onChange={(e) => setCheckInDraft(e.target.value)}
                onKeyDown={(e) => { if (e.key === "Enter") applyCheckIn(); }}
                placeholder="Where are you? (e.g. San Francisco)"
              />
              <button onClick={applyCheckIn}>Add</button>
              <button onClick={geolocateCheckIn} title="Use my location">📍 Use location</button>
              <button onClick={() => { setEditingCheckIn(false); setCheckInDraft(""); }}>Cancel</button>
            </div>
          )}

          {link && (
            <div className="composer-inline-row">
              <span>🔗 {link}</span>
              <button onClick={() => setLink(null)} aria-label="Remove link">✕</button>
            </div>
          )}

          {editingLink && (
            <div className="composer-inline-edit">
              <input
                autoFocus
                type="text"
                value={linkDraft}
                onChange={(e) => setLinkDraft(e.target.value)}
                onKeyDown={(e) => { if (e.key === "Enter") applyLink(); }}
                placeholder="https://example.com"
              />
              <button onClick={applyLink}>Add</button>
              <button onClick={() => { setEditingLink(false); setLinkDraft(""); }}>Cancel</button>
            </div>
          )}

          {moodOpen && (
            <div className="composer-mood-row">
              {MOODS.map((m) => (
                <button
                  key={m.label}
                  className={`composer-mood-chip${mood === `${m.emoji} ${m.label}` ? " active" : ""}`}
                  onClick={() => {
                    setMood(mood === `${m.emoji} ${m.label}` ? null : `${m.emoji} ${m.label}`);
                    setMoodOpen(false);
                  }}
                  title={m.label}
                >
                  {m.emoji}
                </button>
              ))}
            </div>
          )}

          {mood && !moodOpen && (
            <div className="composer-inline-row">
              <span>{mood}</span>
              <button onClick={() => setMood(null)} aria-label="Remove mood">✕</button>
            </div>
          )}

          {error && (
            <div style={{ color: "var(--danger)", fontSize: 11, marginTop: 8 }}>{error}</div>
          )}

          {results && results.length > 0 && (
            <div className="composer-results">
              <div className="cr-title">Cross-post results</div>
              {results.map((r) => (
                <div key={r.platform} className={`cr-row${r.ok ? " ok" : " fail"}`}>
                  <span className="cr-icon">{r.ok ? "✓" : "✗"}</span>
                  <span className="cr-platform">
                    {r.platform === "bluesky" ? "🦋 Bluesky" : r.platform}
                  </span>
                  <span className="cr-detail">
                    {r.ok ? (r.uri ?? "posted") : (r.error ?? "failed")}
                  </span>
                </div>
              ))}
              <div className="cr-bytescape">
                ✓ Your post is live on Bytescape
              </div>
              <button className="cr-done" onClick={onClose}>Done</button>
            </div>
          )}
        </div>

        <div className="composer-footer">
          <div className="composer-tools">
            <input
              ref={fileInputRef}
              type="file"
              accept="image/*"
              multiple
              hidden
              onChange={(e) => void handleFiles(e.target.files)}
            />
            <button
              className="composer-tool"
              onClick={() => fileInputRef.current?.click()}
              disabled={attachments.length >= MAX_IMAGES || submitting}
              title="Attach media"
            >📷</button>
            <button
              className="composer-tool"
              onClick={() => textareaRef.current?.focus()}
              title="Mention someone (type @)"
            >@</button>
            <button
              className="composer-tool"
              onClick={() => { setEditingCheckIn((v) => !v); setEditingLink(false); setMoodOpen(false); }}
              title="Check in"
            >📍</button>
            <button
              className="composer-tool"
              onClick={() => { setMoodOpen((v) => !v); setEditingLink(false); setEditingCheckIn(false); }}
              title="Mood"
            >😊</button>
            <button
              className="composer-tool"
              onClick={() => { setEditingLink((v) => !v); setEditingCheckIn(false); setMoodOpen(false); }}
              title="Attach link"
            >🔗</button>
          </div>
          <div className="composer-crosspost">
            {blueskyLinked ? (
              <label style={{ display: "flex", alignItems: "center", gap: 4, fontSize: 11, color: "var(--text-muted)" }}>
                <input
                  type="checkbox"
                  checked={crosspost}
                  onChange={(e) => setCrosspost(e.target.checked)}
                  disabled={submitting}
                />
                🦋 Cross-post to Bluesky
              </label>
            ) : (
              <button
                className="composer-link-bluesky"
                onClick={() => void connectBluesky()}
                disabled={linkingBluesky}
                title="Link your Bluesky account to cross-post (FR-14)"
              >
                {linkingBluesky ? "Connecting…" : "🦋 Connect Bluesky to cross-post"}
              </button>
            )}
          </div>
          <div className="composer-right">
            <span className={`composer-char-count${overLimit ? " over" : ""}`}>
              {graphemes}/{MAX_GRAPHEMES}
            </span>
            <button
              className="composer-submit"
              disabled={!hasContent || overLimit || submitting || attachments.some((a) => a.uploading)}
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

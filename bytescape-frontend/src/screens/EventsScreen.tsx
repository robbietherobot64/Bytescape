/**
 * EventsScreen — discover, create, and RSVP to events (FR-17, BYTES-62).
 *
 * Community lexicons `community.lexicon.calendar.event` + `.rsvp` (AD-01c) —
 * interoperable with atmo.rsvp and Smoke Signal. Browse upcoming events with
 * search / location / sort filters, grid or list view, create events, RSVP
 * going / maybe / not going, and engage with comments + emoji reactions
 * (shared feed engagement records, subject = event URI).
 *
 * Screen spec: wiki/design/screens/events.md. Stack: React 19 + Vite + TS,
 * localStorage prefs (`bytescape_events_view`, `bytescape_events_sort`), and
 * the custom DOM event bus (`bytescape:toast`, `bytescape:viewProfile`).
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { TabBar } from "../components/feed/TabBar";
import { MobileNav } from "../components/feed/MobileNav";
import { displayHandle, formatTime } from "../lib/format";
import {
  listEvents,
  getEvent,
  createEvent,
  setRsvp,
  clearRsvp,
  uploadEventImage,
  getEventView,
  setEventView,
  getEventSort,
  setEventSort,
  type EventEntry,
  type EventSortMode,
  type RsvpStatus,
} from "../lib/events-api";
import {
  fetchComments,
  createComment,
  toggleReaction,
  toggleLike,
} from "../lib/feed-api";
import type { PostComment, ReactionSummary } from "../lib/types";

// ── Helpers ─────────────────────────────────────────────────────────

const REACTION_EMOJIS = ["❤️", "👍", "🔥", "😄", "😂", "😮", "😢", "😡", "👎"];

function showToast(text: string, type: "success" | "error" = "success") {
  document.dispatchEvent(new CustomEvent("bytescape:toast", { detail: { text, type } }));
}

/** Deterministic seeded hue from a string (spec §5.4 gradient placeholder). */
function hueFromTitle(title: string): number {
  let h = 0;
  for (let i = 0; i < title.length; i++) h = (h * 31 + title.charCodeAt(i)) % 360;
  return h;
}

/** `AUG 15` style date badge. */
function dateBadge(iso: string): { month: string; day: string } {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return { month: "", day: "" };
  return {
    month: d.toLocaleDateString(undefined, { month: "short" }).toUpperCase(),
    day: String(d.getDate()),
  };
}

/** `Saturday, August 15, 2026 · 7:00 PM – 10:00 PM` */
function formatEventDate(start: string, end?: string | null): string {
  const s = new Date(start);
  if (Number.isNaN(s.getTime())) return start;
  const day = s.toLocaleDateString(undefined, {
    weekday: "long",
    month: "long",
    day: "numeric",
    year: "numeric",
  });
  const startTime = s.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
  if (!end) return `${day} · ${startTime}`;
  const e = new Date(end);
  if (Number.isNaN(e.getTime())) return `${day} · ${startTime}`;
  return `${day} · ${startTime} – ${e.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })}`;
}

/** Compact date for list rows: `AUG 15 · 7:00 PM`. */
function compactEventDate(start: string, end?: string | null): string {
  const s = new Date(start);
  if (Number.isNaN(s.getTime())) return start;
  const day = s.toLocaleDateString(undefined, { month: "short", day: "numeric" }).toUpperCase();
  const startTime = s.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
  if (!end) return `${day} · ${startTime}`;
  const e = new Date(end);
  return `${day} · ${startTime} – ${e.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })}`;
}

/** Location display: `📍 name, address`, `🌐 Online` for virtual venues. */
function locationLabel(location: EventEntry["location"]): string | null {
  if (!location) return null;
  const name = (location.name ?? "").trim();
  const address = (location.address ?? "").trim();
  if (/online|virtual|zoom|discord|meet/i.test(name)) return "🌐 Online";
  if (!name && !address) return null;
  return `📍 ${address ? `${name ? `${name}, ` : ""}${address}` : name}`;
}

function isPast(event: EventEntry): boolean {
  return new Date(event.start_time).getTime() < Date.now();
}

/** Most populated RSVP status for the card summary line. */
function dominantRsvp(event: EventEntry): { status: RsvpStatus; count: number } | null {
  const entries: Array<[RsvpStatus, number]> = [
    ["going", event.going_count],
    ["interested", event.interested_count],
    ["not_going", event.not_going_count],
  ];
  entries.sort((a, b) => b[1] - a[1]);
  return entries[0]![1] > 0 ? { status: entries[0]![0], count: entries[0]![1] } : null;
}

const RSVP_LABEL: Record<RsvpStatus, string> = {
  going: "Going",
  interested: "Maybe",
  not_going: "Not Going",
};

const RSVP_ICON: Record<RsvpStatus, string> = {
  going: "✅",
  interested: "🤔",
  not_going: "❌",
};

// ── Event image / monogram ──────────────────────────────────────────

/** Shared image-or-placeholder renderer for cards and the detail banner. */
function EventVisual({ event, className }: { event: EventEntry; className: string }) {
  if (event.image_url) {
    return <img className={className} src={event.image_url} alt="" loading="lazy" />;
  }
  const hue = hueFromTitle(event.title);
  return (
    <div
      className={`${className} event-visual-fallback`}
      style={{ background: `linear-gradient(135deg, hsl(${hue} 55% 22%), hsl(${(hue + 40) % 360} 55% 12%))` }}
      aria-hidden="true"
    >
      <span>{event.title.replace(/^@/, "").charAt(0).toUpperCase() || "?"}</span>
    </div>
  );
}

// ── RSVP buttons ────────────────────────────────────────────────────

function RsvpButtons({
  event,
  onRsvpChange,
  disabled,
}: {
  event: EventEntry;
  onRsvpChange: (status: RsvpStatus | null) => void;
  disabled?: boolean;
}) {
  const [pending, setPending] = useState<RsvpStatus | "clear" | null>(null);
  const current = event.viewer_rsvp ?? null;

  const apply = async (status: RsvpStatus | null) => {
    if (pending || disabled) return;
    setPending(status ?? "clear");
    try {
      if (status) {
        await setRsvp(event.uri, status);
      } else {
        await clearRsvp(event.uri);
      }
      onRsvpChange(status);
    } catch (e) {
      showToast((e as Error).message || "Failed to update RSVP. Please try again.", "error");
    } finally {
      setPending(null);
    }
  };

  const statuses: RsvpStatus[] = ["going", "interested", "not_going"];

  return (
    <div className="rsvp-controls">
      <div className="rsvp-row" role="radiogroup" aria-label="RSVP status">
        {statuses.map((s) => (
          <button
            key={s}
            role="radio"
            aria-checked={current === s}
            className={`rsvp-btn rsvp-${s}${current === s ? " active" : ""}`}
            onClick={() => {
              if (current === s) return; // already set — no-op
              void apply(s);
            }}
            disabled={pending !== null || disabled}
          >
            {RSVP_ICON[s]} {RSVP_LABEL[s]}
          </button>
        ))}
      </div>
      {current && (
        <button
          className="rsvp-clear"
          onClick={() => void apply(null)}
          disabled={pending !== null}
        >
          ✕ Clear RSVP
        </button>
      )}
    </div>
  );
}

// ── Event card ──────────────────────────────────────────────────────

function EventCard({
  event,
  viewMode,
  onSelect,
}: {
  event: EventEntry;
  viewMode: "grid" | "list";
  onSelect: (event: EventEntry) => void;
}) {
  const badge = dateBadge(event.start_time);
  const loc = locationLabel(event.location);
  const dom = dominantRsvp(event);
  const past = isPast(event);

  const select = () => onSelect(event);

  return (
    <article
      className={`event-card event-card-${viewMode}${past ? " event-ended" : ""}`}
      role="article"
      aria-label={`${event.title}, ${formatEventDate(event.start_time, event.end_time)}, ${loc ?? "no location"}`}
      tabIndex={0}
      onClick={select}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          select();
        }
      }}
    >
      {viewMode === "grid" ? (
        <>
          <div className="event-card-image">
            <EventVisual event={event} className="event-card-img" />
            {badge.month && (
              <span className="event-date-badge">
                {badge.month} {badge.day}
              </span>
            )}
            {past && <span className="event-ended-badge">ENDED</span>}
          </div>
          <div className="event-card-body">
            <h3 className="event-card-title">{event.title}</h3>
            {loc && <p className="event-card-loc">{loc}</p>}
            <p className="event-card-author">
              {displayHandle(event.author_handle)}
            </p>
            {dom && (
              <p className="event-card-rsvp" aria-live="polite">
                {RSVP_ICON[dom.status]} {dom.count}{" "}
                {dom.status === "going" ? "going" : dom.status === "interested" ? "maybe" : "not going"}
              </p>
            )}
          </div>
        </>
      ) : (
        <div className="event-card-list-row">
          <div className="event-card-thumb">
            <EventVisual event={event} className="event-card-thumb-img" />
            {past && <span className="event-ended-badge">ENDED</span>}
          </div>
          <div className="event-card-list-main">
            <p className="event-card-list-date">{compactEventDate(event.start_time, event.end_time)}</p>
            <h3 className="event-card-title">{event.title}</h3>
            <p className="event-card-list-meta">
              {loc ? `${loc} · ` : ""}
              {displayHandle(event.author_handle)} · {formatTime(event.created_at)}
            </p>
          </div>
          <div className="event-card-list-rsvp">
            <p className="event-card-rsvp" aria-live="polite">
              {event.going_count > 0 && `✅ ${event.going_count}`}
              {event.going_count > 0 && event.interested_count > 0 && " · "}
              {event.interested_count > 0 && `🤔 ${event.interested_count}`}
            </p>
            <span className="event-card-list-open">Details →</span>
          </div>
        </div>
      )}
    </article>
  );
}

// ── Reactions (reuses feed engagement records; subject = event URI) ─

function EventReactions({ event }: { event: EventEntry }) {
  const [reactions, setReactions] = useState<ReactionSummary>({ counts: {} });
  const [pickerOpen, setPickerOpen] = useState(false);
  const pickerRef = useRef<HTMLDivElement>(null);
  const viewerEmoji = reactions.viewer_emoji ?? null;

  useEffect(() => {
    // Initial summary from the viewer's like / any stored reaction.
    setReactions({ counts: {} });
  }, [event.uri]);

  useEffect(() => {
    if (!pickerOpen) return;
    const close = (e: MouseEvent) => {
      if (pickerRef.current && !pickerRef.current.contains(e.target as Node)) setPickerOpen(false);
    };
    document.addEventListener("mousedown", close);
    return () => document.removeEventListener("mousedown", close);
  }, [pickerOpen]);

  const react = async (emoji: string) => {
    const prev = reactions;
    // Optimistic toggle.
    const next = { ...prev, counts: { ...prev.counts } };
    if (viewerEmoji === emoji) {
      delete next.counts[emoji];
      next.viewer_emoji = undefined;
    } else {
      next.viewer_emoji = emoji;
      next.counts[emoji] = (next.counts[emoji] ?? 0) + (viewerEmoji ? 0 : 1);
      if (viewerEmoji && viewerEmoji !== emoji) {
        next.counts[viewerEmoji] = Math.max(0, (next.counts[viewerEmoji] ?? 0) - 1);
      }
    }
    setReactions(next);
    setPickerOpen(false);
    try {
      const resp =
        emoji === "❤️"
          ? await toggleLike(event.uri, event.cid, viewerEmoji === "❤️")
          : await toggleReaction(event.uri, event.cid, emoji);
      setReactions(resp.reactions);
    } catch {
      setReactions(prev);
      showToast("Failed to update reaction. Please try again.", "error");
    }
  };

  const ordered = REACTION_EMOJIS.filter((e) => (reactions.counts[e] ?? 0) > 0);

  return (
    <div className="event-reactions">
      {ordered.map((emoji) => (
        <button
          key={emoji}
          className={`event-reaction${viewerEmoji === emoji ? " active" : ""}`}
          onClick={() => void react(emoji)}
          aria-label={`${emoji} (${reactions.counts[emoji]})`}
          aria-pressed={viewerEmoji === emoji}
        >
          {emoji} {reactions.counts[emoji]}
        </button>
      ))}
      <div className="event-reaction-picker-wrap" ref={pickerRef}>
        <button
          className="event-reaction-add"
          onClick={() => setPickerOpen((v) => !v)}
          aria-label="Add a reaction"
        >
          😀 +
        </button>
        {pickerOpen && (
          <div className="event-reaction-picker">
            {REACTION_EMOJIS.map((emoji) => (
              <button
                key={emoji}
                className={`event-reaction-option${viewerEmoji === emoji ? " active" : ""}`}
                onClick={() => void react(emoji)}
                aria-label={`${emoji} (${reactions.counts[emoji] ?? 0})`}
              >
                {emoji}
              </button>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}

// ── Comments (app.bsky.feed.post replies to the event URI) ─────────

function EventComments({ event }: { event: EventEntry }) {
  const [comments, setComments] = useState<PostComment[]>([]);
  const [loading, setLoading] = useState(true);
  const [input, setInput] = useState("");
  const [posting, setPosting] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      setComments(await fetchComments(event.uri));
    } catch {
      setComments([]);
    } finally {
      setLoading(false);
    }
  }, [event.uri]);

  useEffect(() => {
    void load();
  }, [load]);

  const submit = async () => {
    const text = input.trim();
    if (!text || posting) return;
    setPosting(true);
    try {
      const created = await createComment(event.uri, text);
      setComments((prev) => [created, ...prev]);
      setInput("");
    } catch (e) {
      showToast((e as Error).message || "Failed to post comment.", "error");
    } finally {
      setPosting(false);
    }
  };

  return (
    <div className="event-comments" aria-label="Event comments">
      <h4 className="event-section-title">Comments</h4>
      {loading ? (
        <p className="event-comments-empty">Loading comments…</p>
      ) : comments.length === 0 ? (
        <p className="event-comments-empty">No comments yet — be the first!</p>
      ) : (
        <ul className="event-comments-list">
          {comments.map((c) => (
            <li key={c.id} className="event-comment">
              <span className="event-comment-avatar">
                {c.author_avatar_url ? (
                  <img src={c.author_avatar_url} alt="" />
                ) : (
                  <span className="avatar-fallback">
                    {(c.author_display_name ?? c.author_handle ?? c.author_did)
                      .replace(/^@/, "")
                      .charAt(0)
                      .toUpperCase() || "?"}
                  </span>
                )}
              </span>
              <div className="event-comment-body">
                <p className="event-comment-meta">
                  <span className="event-comment-author">
                    {c.author_display_name ?? displayHandle(c.author_handle ?? c.author_did)}
                  </span>
                  <span className="event-comment-time">{formatTime(c.created_at)}</span>
                </p>
                <p className="event-comment-text">{c.text}</p>
              </div>
            </li>
          ))}
        </ul>
      )}
      <div className="event-comment-input-row">
        <input
          className="event-comment-input"
          value={input}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void submit();
          }}
          placeholder="> Add a comment…"
          aria-label="Add a comment"
          maxLength={300}
        />
        <button className="event-comment-post" onClick={() => void submit()} disabled={posting || !input.trim()}>
          Post
        </button>
      </div>
    </div>
  );
}

// ── Event detail modal ──────────────────────────────────────────────

function EventDetailModal({
  event,
  viewerDid,
  onClose,
  onRsvpChange,
}: {
  event: EventEntry;
  viewerDid?: string | null;
  onClose: () => void;
  onRsvpChange: (status: RsvpStatus | null) => void;
}) {
  const loc = locationLabel(event.location);
  const locObj = event.location;
  const hasCoords =
    typeof locObj?.lat === "number" && typeof locObj?.lng === "number";
  const rsvpCounts =
    event.going_count + event.interested_count + event.not_going_count > 0;

  // Escape closes; body scroll locks while open.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    document.addEventListener("keydown", onKey);
    document.body.style.overflow = "hidden";
    return () => {
      document.removeEventListener("keydown", onKey);
      document.body.style.overflow = "";
    };
  }, [onClose]);

  const share = async () => {
    const link = `${window.location.origin}/events/${encodeURIComponent(event.uri)}`;
    try {
      await navigator.clipboard.writeText(link);
      showToast("Link copied to clipboard!");
    } catch {
      showToast(`Event link: ${link}`);
    }
  };

  return (
    <div className="event-modal-backdrop" onClick={onClose} role="presentation">
      <div
        className="event-modal"
        role="dialog"
        aria-modal="true"
        aria-label={`Event: ${event.title}`}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="event-modal-banner">
          <EventVisual event={event} className="event-modal-img" />
          <button className="event-modal-close" onClick={onClose} aria-label="Close">✕</button>
        </div>

        <div className="event-modal-body">
          <div className="event-modal-head">
            <h2 className="event-modal-title">{event.title}</h2>
            <button className="event-share" onClick={() => void share()} aria-label="Share event">↗</button>
          </div>
          <p className="event-modal-date">📅 {formatEventDate(event.start_time, event.end_time)}</p>
          {loc && <p className="event-modal-loc">{loc}</p>}
          {hasCoords && (
            <a
              className="event-modal-map"
              href={`https://www.openstreetmap.org/?mlat=${locObj!.lat}&mlon=${locObj!.lng}#map=15/${locObj!.lat}/${locObj!.lng}`}
              target="_blank"
              rel="noreferrer"
            >
              View on map ↗
            </a>
          )}
          {event.description && (
            <p className="event-modal-desc">{event.description}</p>
          )}
          <p className="event-modal-author">
            Created by{" "}
            <button
              className="event-modal-author-link"
              onClick={() =>
                document.dispatchEvent(
                  new CustomEvent("bytescape:viewProfile", {
                    detail: { did: event.author_did, handle: event.author_handle },
                  }),
                )
              }
            >
              {event.author_avatar_url ? (
                <img className="event-modal-author-avatar" src={event.author_avatar_url} alt="" />
              ) : null}
              {displayHandle(event.author_handle)}
            </button>{" "}
            · {formatTime(event.created_at)}
          </p>

          <RsvpButtons event={event} onRsvpChange={onRsvpChange} disabled={!viewerDid} />
          {rsvpCounts && (
            <p className="event-modal-counts" aria-live="polite">
              {event.going_count > 0 && `✅ ${event.going_count} Going`}
              {event.going_count > 0 && event.interested_count > 0 && " · "}
              {event.interested_count > 0 && `🤔 ${event.interested_count} Maybe`}
              {(event.going_count > 0 || event.interested_count > 0) && event.not_going_count > 0 && " · "}
              {event.not_going_count > 0 && `❌ ${event.not_going_count} Not Going`}
            </p>
          )}

          <EventReactions event={event} />
          <EventComments event={event} />
        </div>
      </div>
    </div>
  );
}

// ── Create event form ───────────────────────────────────────────────

function EventCreateForm({
  onClose,
  onCreated,
}: {
  onClose: () => void;
  onCreated: (event: EventEntry) => void;
}) {
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [startDate, setStartDate] = useState("");
  const [startTime, setStartTime] = useState("");
  const [endDate, setEndDate] = useState("");
  const [endTime, setEndTime] = useState("");
  const [locationName, setLocationName] = useState("");
  const [locationAddress, setLocationAddress] = useState("");
  const [imageFile, setImageFile] = useState<File | null>(null);
  const [imagePreview, setImagePreview] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [errors, setErrors] = useState<Record<string, string>>({});

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    document.addEventListener("keydown", onKey);
    document.body.style.overflow = "hidden";
    return () => {
      document.removeEventListener("keydown", onKey);
      document.body.style.overflow = "";
    };
  }, [onClose]);

  const pickImage = (file: File | undefined) => {
    if (!file) return;
    if (!/^image\/(jpeg|png|webp)$/.test(file.type)) {
      setErrors((prev) => ({ ...prev, image: "Use a JPEG, PNG, or WebP image." }));
      return;
    }
    if (file.size > 5 * 1024 * 1024) {
      setErrors((prev) => ({ ...prev, image: "Image must be under 5 MB." }));
      return;
    }
    setErrors((prev) => ({ ...prev, image: "" }));
    setImageFile(file);
    setImagePreview(URL.createObjectURL(file));
  };

  const submit = async () => {
    const errs: Record<string, string> = {};
    const t = title.trim();
    if (!t) errs.title = "Event name is required.";
    if (t.length > 300) errs.title = "Event name is limited to 300 characters.";
    if (!startDate || !startTime) {
      errs.start = "Start date and time are required.";
    } else {
      const start = new Date(`${startDate}T${startTime}`);
      if (Number.isNaN(start.getTime())) errs.start = "Invalid start time.";
      else if (endDate && endTime) {
        const end = new Date(`${endDate}T${endTime}`);
        if (end <= start) errs.end = "End time must be after start time.";
      }
    }
    if (description.length > 3000) errs.description = "Description is limited to 3000 characters.";
    setErrors(errs);
    if (Object.values(errs).some(Boolean)) return;

    setSubmitting(true);
    try {
      let imageUrl: string | undefined;
      if (imageFile) {
        const up = await uploadEventImage(imageFile);
        imageUrl = up.url;
      }
      const start = new Date(`${startDate}T${startTime}`);
      const end = endDate && endTime ? new Date(`${endDate}T${endTime}`) : undefined;
      const created = await createEvent({
        title: t,
        description: description.trim() || undefined,
        start_time: start.toISOString(),
        end_time: end?.toISOString(),
        location:
          locationName.trim() || locationAddress.trim()
            ? { name: locationName.trim() || undefined, address: locationAddress.trim() || undefined }
            : undefined,
        image_url: imageUrl,
      });
      showToast("Event created!");
      onCreated(created);
      onClose();
    } catch (e) {
      showToast((e as Error).message || "Failed to create event. Please try again.", "error");
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="event-modal-backdrop" onClick={onClose} role="presentation">
      <div
        className="event-modal event-create-modal"
        role="dialog"
        aria-modal="true"
        aria-label="Create new event"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="event-create-head">
          <h2 className="event-modal-title">New Event</h2>
          <button className="event-modal-close" onClick={onClose} aria-label="Close">✕</button>
        </div>
        <div className="event-create-body">
          <label className="event-field">
            <span>Title</span>
            <input
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              placeholder="> Event name"
              aria-label="Event name"
              aria-describedby={errors.title ? "event-err-title" : undefined}
              maxLength={300}
            />
            {errors.title && <em id="event-err-title" className="event-field-error">{errors.title}</em>}
          </label>

          <label className="event-field">
            <span>Description</span>
            <textarea
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder="What's this event about?"
              aria-label="Event description"
              rows={4}
              maxLength={3000}
            />
            <span className="event-field-count">{description.length}/3000</span>
          </label>

          <div className="event-field-row">
            <label className="event-field">
              <span>Start date</span>
              <input type="date" value={startDate} onChange={(e) => setStartDate(e.target.value)} aria-label="Event start date" />
            </label>
            <label className="event-field">
              <span>Start time</span>
              <input type="time" value={startTime} onChange={(e) => setStartTime(e.target.value)} aria-label="Event start time" />
            </label>
          </div>
          {errors.start && <em className="event-field-error">{errors.start}</em>}

          <div className="event-field-row">
            <label className="event-field">
              <span>End date</span>
              <input type="date" value={endDate} onChange={(e) => setEndDate(e.target.value)} aria-label="Event end date" />
            </label>
            <label className="event-field">
              <span>End time</span>
              <input type="time" value={endTime} onChange={(e) => setEndTime(e.target.value)} aria-label="Event end time" />
            </label>
          </div>
          {errors.end && <em className="event-field-error">{errors.end}</em>}

          <div className="event-field-row">
            <label className="event-field">
              <span>Venue name</span>
              <input value={locationName} onChange={(e) => setLocationName(e.target.value)} placeholder="> Venue name" aria-label="Venue name" />
            </label>
            <label className="event-field">
              <span>Address</span>
              <input value={locationAddress} onChange={(e) => setLocationAddress(e.target.value)} placeholder="> Address" aria-label="Venue address" />
            </label>
          </div>

          <label className="event-field">
            <span>Image</span>
            <div className="event-image-drop">
              {imagePreview ? (
                <img src={imagePreview} alt="Event image preview" className="event-image-preview" />
              ) : (
                <span className="event-image-placeholder">Click to choose an image (JPEG, PNG, WebP, ≤5 MB)</span>
              )}
              <input
                type="file"
                accept="image/jpeg,image/png,image/webp"
                onChange={(e) => pickImage(e.target.files?.[0] ?? undefined)}
                aria-label="Event image"
              />
            </div>
            {errors.image && <em className="event-field-error">{errors.image}</em>}
          </label>

          <button className="event-create-submit" onClick={() => void submit()} disabled={submitting}>
            {submitting ? "Creating…" : "> CREATE EVENT"}
          </button>
        </div>
      </div>
    </div>
  );
}

// ── Screen shell ────────────────────────────────────────────────────

export function EventsScreen({ userHandle, viewerDid, initialUri }: { userHandle?: string; viewerDid?: string | null; initialUri?: string }) {
  const navigate = useNavigate();
  const [events, setEvents] = useState<EventEntry[]>([]);
  const [status, setStatus] = useState<"loading" | "error" | "ready">("loading");
  const [cursor, setCursor] = useState<string | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  const [sortMode, setSortMode] = useState<EventSortMode>(getEventSort);
  const [searchQuery, setSearchQuery] = useState("");
  const [locationFilter, setLocationFilter] = useState("");
  const [viewMode, setViewMode] = useState<"grid" | "list">(getEventView);
  const [selectedEvent, setSelectedEvent] = useState<EventEntry | null>(null);
  const [showCreateForm, setShowCreateForm] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const debounceRef = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  const load = useCallback(
    async (c?: string | null) => {
      if (c) {
        setLoadingMore(true);
      } else {
        setStatus("loading");
        setError(null);
      }
      try {
        const res = await listEvents({
          sort: sortMode,
          search: searchQuery || undefined,
          location: locationFilter || undefined,
          cursor: c ?? undefined,
          limit: 30,
        });
        setEvents((prev) => (c ? [...prev, ...res.events] : res.events));
        setCursor(res.cursor ?? null);
        setStatus("ready");
      } catch (e) {
        if (!c) {
          setStatus("error");
          setError((e as Error).message || "Could not load events.");
        }
      } finally {
        setLoadingMore(false);
      }
    },
    [sortMode, searchQuery, locationFilter],
  );

  // Reload on filter/sort change (debounced search).
  useEffect(() => {
    if (debounceRef.current) clearTimeout(debounceRef.current);
    debounceRef.current = setTimeout(() => void load(), searchQuery || locationFilter ? 300 : 0);
    return () => {
      if (debounceRef.current) clearTimeout(debounceRef.current);
    };
  }, [load]);

  // Deep link (`/events/{encodedUri}` shared via the share button): fetch the
  // event and open the detail modal on mount.
  useEffect(() => {
    if (!initialUri) return;
    let cancelled = false;
    getEvent(initialUri)
      .then((ev) => {
        if (!cancelled) setSelectedEvent(ev);
      })
      .catch(() => {
        if (!cancelled) showToast("Event not found.", "error");
      });
    return () => {
      cancelled = true;
    };
  }, [initialUri]);

  const changeSort = (s: EventSortMode) => {
    setSortMode(s);
    setEventSort(s);
  };

  const updateEventRsvp = (uri: string, status: RsvpStatus | null) => {
    setEvents((prev) =>
      prev.map((e) => {
        if (e.uri !== uri) return e;
        const going = status === "going" ? 1 : 0;
        const interested = status === "interested" ? 1 : 0;
        const notGoing = status === "not_going" ? 1 : 0;
        return { ...e, viewer_rsvp: status, going_count: going, interested_count: interested, not_going_count: notGoing };
      }),
    );
    setSelectedEvent((prev) => (prev && prev.uri === uri ? { ...prev, viewer_rsvp: status } : prev));
  };

  const handleCreated = (created: EventEntry) => {
    if (sortMode === "upcoming" || sortMode === "all") {
      setEvents((prev) => [created, ...prev]);
    }
    void load();
  };

  const hasFilters = searchQuery.trim() !== "" || locationFilter.trim() !== "" || sortMode !== "upcoming";

  return (
    <div className="events-screen">
      <TabBar activeTab="events" onTabChange={() => {}} userHandle={userHandle} />

      <div className="events-shell">
        <header className="events-header">
          <div>
            <h1>📅 Events</h1>
            <p className="events-sub">
              Discover and create events from across the AT Protocol network —
              community.lexicon.calendar.event records, interoperable with
              atmo.rsvp and Smoke Signal.
            </p>
          </div>
          <div className="events-header-actions">
            <button className="events-view-toggle" role="group" aria-label="View mode">
              <button
                className={`events-view-btn${viewMode === "grid" ? " active" : ""}`}
                aria-pressed={viewMode === "grid"}
                onClick={() => {
                  setViewMode("grid");
                  setEventView("grid");
                }}
              >
                ▦ Grid
              </button>
              <button
                className={`events-view-btn${viewMode === "list" ? " active" : ""}`}
                aria-pressed={viewMode === "list"}
                onClick={() => {
                  setViewMode("list");
                  setEventView("list");
                }}
              >
                ☰ List
              </button>
            </button>
            {viewerDid ? (
              <button className="import-cta primary" onClick={() => setShowCreateForm(true)}>
                {"> CREATE EVENT"}
              </button>
            ) : (
              <button className="import-cta" onClick={() => navigate("/login")}>
                Log in to create an event
              </button>
            )}
          </div>
        </header>

        {/* Search / filter bar */}
        <div className="events-filter-bar">
          <input
            className="events-search"
            type="search"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder="> Search events…"
            aria-label="Search events"
          />
          <select
            className="events-sort"
            value={sortMode}
            onChange={(e) => changeSort(e.target.value as EventSortMode)}
            aria-label="Event time filter"
          >
            <option value="upcoming">📅 Upcoming</option>
            <option value="past">📅 Past</option>
            <option value="all">📅 All</option>
          </select>
          <input
            className="events-location"
            value={locationFilter}
            onChange={(e) => setLocationFilter(e.target.value)}
            placeholder="📍 Location…"
            aria-label="Filter by location"
          />
          {hasFilters && (
            <button
              className="events-clear-filters"
              onClick={() => {
                setSearchQuery("");
                setLocationFilter("");
                setSortMode("upcoming");
                setEventSort("upcoming");
              }}
            >
              ✕ Clear filters
            </button>
          )}
        </div>

        {error && status === "error" && (
          <div className="events-empty">
            <p>⚠ Something went wrong</p>
            <p className="events-empty-sub">{error}</p>
            <button className="import-cta primary" onClick={() => void load()}>
              {"> RETRY"}
            </button>
          </div>
        )}

        {status === "ready" && events.length === 0 && (
          <div className="events-empty">
            <p>📅 {hasFilters ? "No events found" : "No events yet"}</p>
            <p className="events-empty-sub">
              {hasFilters
                ? "Try a different search or filter."
                : "Be the first to create one!"}
            </p>
            {hasFilters ? (
              <button
                className="import-cta"
                onClick={() => {
                  setSearchQuery("");
                  setLocationFilter("");
                  setSortMode("upcoming");
                  setEventSort("upcoming");
                }}
              >
                {"> CLEAR FILTERS"}
              </button>
            ) : viewerDid ? (
              <button className="import-cta primary" onClick={() => setShowCreateForm(true)}>
                {"> CREATE EVENT"}
              </button>
            ) : (
              <button className="import-cta" onClick={() => navigate("/login")}>
                Log in to create an event
              </button>
            )}
          </div>
        )}

        {status === "ready" && events.length > 0 && (
          <div className={`events-grid events-grid-${viewMode}`}>
            {events.map((e) => (
              <EventCard
                key={e.uri}
                event={e}
                viewMode={viewMode}
                onSelect={(ev) => {
                  // Refresh the detail (fresh RSVP counts) then open.
                  setSelectedEvent(ev);
                }}
              />
            ))}
          </div>
        )}

        {status === "loading" && (
          <div className={`events-grid events-grid-${viewMode}`}>
            {Array.from({ length: 6 }, (_, i) => (
              <div key={i} className={`skeleton ${viewMode === "grid" ? "event-skeleton-card" : "event-skeleton-row"}`} />
            ))}
          </div>
        )}

        {cursor && status === "ready" && (
          <button className="vault-load-more" onClick={() => void load(cursor)} disabled={loadingMore}>
            {loadingMore ? "⟳ Loading..." : "> LOAD MORE EVENTS"}
          </button>
        )}
      </div>

      <MobileNav />

      {selectedEvent && (
        <EventDetailModal
          event={selectedEvent}
          viewerDid={viewerDid}
          onClose={() => setSelectedEvent(null)}
          onRsvpChange={(status) => updateEventRsvp(selectedEvent.uri, status)}
        />
      )}
      {showCreateForm && (
        <EventCreateForm onClose={() => setShowCreateForm(false)} onCreated={handleCreated} />
      )}
    </div>
  );
}

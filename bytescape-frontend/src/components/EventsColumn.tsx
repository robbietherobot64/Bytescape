import { useState, useEffect, useCallback } from 'react';
import { eventsApi, type EventEntry } from '../utils/api';

const API = window.location.hostname === 'localhost' ? 'http://localhost:8080' : '';

function formatEventDate(startTime: string, endTime?: string, isUpcoming?: boolean): string {
  const start = new Date(startTime);
  const end = endTime ? new Date(endTime) : undefined;

  const fmtDateWithYear = (d: Date) => {
    const now = new Date();
    const opts: Intl.DateTimeFormatOptions = { weekday: 'short', month: 'short', day: 'numeric' };
    if (d.getFullYear() !== now.getFullYear()) opts.year = 'numeric';
    return d.toLocaleDateString(undefined, opts);
  };
  const fmtTime = (d: Date) =>
    d.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' });

  if (!isUpcoming) {
    return `Happened on ${fmtDateWithYear(start)}`;
  }
  if (end && start.toDateString() === end.toDateString()) {
    return `${fmtDateWithYear(start)} \u00b7 ${fmtTime(start)} \u2013 ${fmtTime(end)}`;
  }
  if (end) {
    return `${fmtDateWithYear(start)} \u2013 ${fmtDateWithYear(end)}`;
  }
  return `${fmtDateWithYear(start)} \u00b7 ${fmtTime(start)}`;
}

interface EventCardProps {
  event: EventEntry;
  onRsvpChange: () => void;
}

function EventPostCard({ event: initial, onRsvpChange }: EventCardProps) {
  const isLoggedIn = !!localStorage.getItem('bytescape_token');
  const [event, setEvent] = useState(initial);
  const [rsvping, setRsvping] = useState(false);
  const [localRsvp, setLocalRsvp] = useState<string | null>(initial.viewer_rsvp);
  const [commentsOpen, setCommentsOpen] = useState(false);
  const [commentsLoading, setCommentsLoading] = useState(false);
  const [comments, setComments] = useState<{ id: string; author_handle: string; author_display_name: string | null; text: string; created_at: string }[] | null>(null);
  const [newComment, setNewComment] = useState('');

  const isUpcoming = new Date(event.start_time).getTime() > Date.now();

  const handleRsvp = async (status: string, e: React.MouseEvent) => {
    e.stopPropagation();
    if (rsvping) return;
    setRsvping(true);
    try {
      if (localRsvp === status) {
        await eventsApi.deleteRsvp(event.uri);
        setLocalRsvp(null);
      } else {
        const res = await eventsApi.rsvp(event.uri, status);
        setLocalRsvp(res.viewer_rsvp);
      }
      onRsvpChange();
    } catch {} finally {
      setRsvping(false);
    }
  };

  const handleReact = useCallback(async (emoji: string) => {
    try {
      const res = await eventsApi.addReaction(event.uri, emoji);
      setEvent(prev => ({ ...prev, viewer_rsvp: prev.viewer_rsvp }));
    } catch {
      console.error('Failed to react');
    }
  }, [event.uri]);

  const handleRemoveReaction = useCallback(async () => {
    try {
      await eventsApi.removeReaction(event.uri);
    } catch {
      console.error('Failed to remove reaction');
    }
  }, [event.uri]);

  const loadComments = useCallback(async () => {
    if (comments !== null) { setCommentsOpen(o => !o); return; }
    setCommentsLoading(true);
    try {
      const res = await eventsApi.listComments(event.uri);
      setComments(res);
      setCommentsOpen(true);
    } catch {
      console.error('Failed to load comments');
    } finally {
      setCommentsLoading(false);
    }
  }, [event.uri, comments]);

  const handlePostComment = useCallback(async () => {
    if (!newComment.trim()) return;
    try {
      const c = await eventsApi.postComment(event.uri, newComment.trim());
      setComments(prev => (prev ? [...prev, c] : [c]));
      setNewComment('');
    } catch {
      console.error('Failed to post comment');
    }
  }, [event.uri, newComment]);

  const totalGoing = event.going_count + event.interested_count;

  return (
    <article className="post-card">
      {event.image_url && (
        <div className="event-card-banner-wrapper">
          <img className="event-card-banner-img" src={event.image_url} alt={event.title} loading="lazy"
            onClick={e => { e.stopPropagation(); window.open(event.image_url!, '_blank'); }}
            onError={e => {
              const t = e.target as HTMLImageElement;
              t.style.display = 'none';
              t.parentElement!.style.display = 'none';
            }}
          />
        </div>
      )}

      <div className="post-header">
        <div className="post-author-info">
          <span className="post-author-name">{event.title}</span>
          <span className="post-source-badge">by {event.author_display_name || event.author_handle}</span>
        </div>
      </div>

      <div className="post-event-info">
        <span className="event-date">
          {formatEventDate(event.start_time, event.end_time || undefined, isUpcoming)}
        </span>
        {event.location && typeof event.location === 'object' && 'name' in event.location && event.location.name && (
          <span className="event-location">{event.location.name}</span>
        )}
      </div>

      {event.description ? (
        <div className="post-content">{event.description}</div>
      ) : null}

      <div className="post-event-rsvp">
        <button className={`rsvp-btn ${localRsvp === 'going' ? 'rsvp-active' : ''}`}
          onClick={e => handleRsvp('going', e)} disabled={rsvping}>
          {localRsvp === 'going' ? '✓ Going' : 'Going'} ({event.going_count})
        </button>
        <button className={`rsvp-btn rsvp-maybe ${localRsvp === 'interested' ? 'rsvp-active' : ''}`}
          onClick={e => handleRsvp('interested', e)} disabled={rsvping}>
          {localRsvp === 'interested' ? '✓ Interested' : 'Interested'} ({event.interested_count})
        </button>
      </div>

      <div className="post-actions" onClick={e => e.stopPropagation()}>
        <span className="action-btn" title="Going + interested">
          👥 <span className="action-count">{totalGoing}</span>
        </span>
        {isLoggedIn ? (
          <button className="action-btn" onClick={loadComments}>
            ↩ <span className="action-count">{comments?.length ?? 0}</span>
          </button>
        ) : (
          <span className="action-btn action-btn-disabled" title="Login required">↩ <span className="action-count">0</span></span>
        )}
      </div>

      {commentsOpen && (
        <div className="post-comments" onClick={e => e.stopPropagation()}>
          <h4 className="comments-title">Comments ({comments?.length ?? 0})</h4>
          {commentsLoading ? (
            <p className="comments-loading">Loading...</p>
          ) : comments && comments.length > 0 ? (
            comments.map((c) => (
              <div key={c.id} className="comment-item">
                <div className="comment-header">
                  <strong>{c.author_display_name || c.author_handle || 'unknown'}</strong>
                  <span className="comment-time">{c.created_at ? new Date(c.created_at).toLocaleDateString() : ''}</span>
                </div>
                <div className="comment-body">{c.text}</div>
              </div>
            ))
          ) : (
            <p className="comments-empty">No comments yet.</p>
          )}
          {isLoggedIn && (
            <div style={{ display: 'flex', gap: 8, marginTop: 10 }}>
              <input className="input-field" style={{ flex: 1, fontSize: 13 }} placeholder="Write a comment..."
                value={newComment} onChange={e => setNewComment(e.target.value)}
                onKeyDown={e => { if (e.key === 'Enter') handlePostComment(); }}
              />
              <button className="btn" style={{ padding: '8px 16px', fontSize: 13 }} onClick={handlePostComment}>Post</button>
            </div>
          )}
        </div>
      )}
    </article>
  );
}

interface Props {
  subTab: 'all' | 'upcoming' | 'past';
  onSubTabChange: (tab: 'all' | 'upcoming' | 'past') => void;
  onRsvpChange: () => void;
}

export default function EventsColumn({ subTab, onSubTabChange, onRsvpChange }: Props) {
  const [events, setEvents] = useState<EventEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [cursor, setCursor] = useState<string | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);

  // Create event form state
  const [showCreate, setShowCreate] = useState(false);
  const [newEvent, setNewEvent] = useState({ title: '', description: '', start_time: '', end_time: '', location: '', image_url: '' });
  const [creating, setCreating] = useState(false);
  const [uploading, setUploading] = useState(false);

  const handleImageUpload = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    setUploading(true);
    try {
      const fd = new FormData();
      fd.append('file', file);
      const res = await fetch(`${API}/api/media/upload`, {
        method: 'POST',
        headers: { Authorization: `Bearer ${localStorage.getItem('bytescape_token')}` },
        body: fd,
      });
      if (!res.ok) throw new Error(await res.text());
      const data = await res.json();
      setNewEvent(p => ({ ...p, image_url: data.url }));
    } catch (err: unknown) {
      console.error('Upload failed', err);
      setError(err instanceof Error ? err.message : 'Upload failed');
    } finally {
      setUploading(false);
    }
  };

  const handleCreate = async () => {
    if (!newEvent.title || !newEvent.start_time) return;
    setCreating(true);
    try {
      const body: Record<string, unknown> = {
        title: newEvent.title,
        start_time: newEvent.start_time ? new Date(newEvent.start_time).toISOString() : '',
      };
      if (newEvent.description) body.description = newEvent.description;
      if (newEvent.end_time) body.end_time = new Date(newEvent.end_time).toISOString();
      if (newEvent.location) body.location = { name: newEvent.location };
      if (newEvent.image_url) body.image_url = newEvent.image_url;

      const res = await fetch(`${API}/api/events`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${localStorage.getItem('bytescape_token')}` },
        body: JSON.stringify(body),
      });
      if (!res.ok) throw new Error(await res.text());
      const created = await res.json();

      setEvents(prev => [created as EventEntry, ...prev]);
      setShowCreate(false);
      setNewEvent({ title: '', description: '', start_time: '', end_time: '', location: '', image_url: '' });
    } catch (err: unknown) {
      console.error('Failed to create event', err);
      setError(err instanceof Error ? err.message : 'Failed to create event');
    } finally {
      setCreating(false);
    }
  };

  const fetchEvents = async (tab: string, currentCursor: string | null, append: boolean) => {
    if (!append) setLoading(true);
    else setLoadingMore(true);
    setError(null);
    try {
      const res = await eventsApi.list(tab as 'upcoming' | 'past', 20);
      if (append) {
        setEvents(prev => [...prev, ...res.items]);
      } else {
        setEvents(res.items);
      }
      setCursor(res.cursor);
    } catch (err: unknown) {
      setError(err instanceof Error ? err.message : 'Failed to load events');
    } finally {
      setLoading(false);
      setLoadingMore(false);
    }
  };

  useEffect(() => {
    setCursor(null);
    setEvents([]);
    fetchEvents(subTab, null, false);
  }, [subTab]);

  const handleLoadMore = () => {
    fetchEvents(subTab, cursor, true);
  };

  return (
    <div className="feed-column">
      <div className="feed-column-header">
        <button className="btn" onClick={() => setShowCreate(s => !s)} style={{ margin: '8px 0' }}>
          {showCreate ? 'Cancel' : '+ Create Event'}
        </button>
        {showCreate && (
          <div className="event-create-form" style={{ display: 'flex', flexDirection: 'column', gap: 8, padding: '8px 0' }}>
            <input className="input-field" placeholder="Event title *" value={newEvent.title} onChange={e => setNewEvent(p => ({ ...p, title: e.target.value }))} />
            <textarea className="input-field" placeholder="Description" value={newEvent.description} onChange={e => setNewEvent(p => ({ ...p, description: e.target.value }))} rows={3} />
            <div style={{ display: 'flex', gap: 8 }}>
              <input className="input-field" type="datetime-local" placeholder="Start *" value={newEvent.start_time} onChange={e => setNewEvent(p => ({ ...p, start_time: e.target.value }))} style={{ flex: 1 }} />
              <input className="input-field" type="datetime-local" placeholder="End" value={newEvent.end_time} onChange={e => setNewEvent(p => ({ ...p, end_time: e.target.value }))} style={{ flex: 1 }} />
            </div>
            <input className="input-field" placeholder="Location" value={newEvent.location} onChange={e => setNewEvent(p => ({ ...p, location: e.target.value }))} />
            <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
              <input type="file" accept="image/*" onChange={handleImageUpload} disabled={uploading} style={{ flex: 1, fontSize: 12 }} />
              {uploading && <span style={{ fontSize: 12, color: 'var(--text-muted)' }}>Uploading...</span>}
            </div>
            {newEvent.image_url && (
              <div style={{ position: 'relative', maxHeight: 120, overflow: 'hidden', borderRadius: 4 }}>
                <img src={newEvent.image_url} alt="Preview" style={{ width: '100%', objectFit: 'cover' }} />
                <button onClick={() => setNewEvent(p => ({ ...p, image_url: '' }))} style={{ position: 'absolute', top: 4, right: 4, background: 'rgba(0,0,0,0.6)', color: '#fff', border: 'none', borderRadius: 3, cursor: 'pointer', fontSize: 12 }}>✕</button>
              </div>
            )}
            <button className="btn" onClick={handleCreate} disabled={creating}>{creating ? 'Creating...' : 'Publish Event'}</button>
          </div>
        )}
      </div>
      <div className="events-sub-tabs">
        <button className={`events-sub-tab ${subTab === 'all' ? 'active' : ''}`} onClick={() => onSubTabChange('all')}>All</button>
        <button className={`events-sub-tab ${subTab === 'upcoming' ? 'active' : ''}`} onClick={() => onSubTabChange('upcoming')}>Upcoming</button>
        <button className={`events-sub-tab ${subTab === 'past' ? 'active' : ''}`} onClick={() => onSubTabChange('past')}>Past</button>
      </div>

      <div className="feed-column-scroll">
        {loading && !loadingMore && <div className="events-loading">Loading events...</div>}
        {error && <div className="events-empty">{error}</div>}
        {!loading && !error && events.length === 0 && (
          <div className="events-empty">
            {subTab === 'all' ? 'No events found. Discovered events will appear here.'
              : subTab === 'upcoming' ? 'No upcoming events.' : 'No past events.'}
          </div>
        )}
        <div className="post-list">
          {events.map(event => <EventPostCard key={event.uri} event={event} onRsvpChange={onRsvpChange} />)}
        </div>
        {cursor && (
          <div className="events-load-more">
            <button className="btn" onClick={handleLoadMore} disabled={loadingMore}>
              {loadingMore ? 'Loading...' : 'Load more'}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

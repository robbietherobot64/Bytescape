import { useState, useEffect, useCallback } from 'react';
import { eventsApi, type EventData } from '../utils/api';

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
  event: EventData;
  onRsvpChange: () => void;
}

function EventPostCard({ event: initial, onRsvpChange }: EventCardProps) {
  const isLoggedIn = !!localStorage.getItem('bytescape_token');
  const [event, setEvent] = useState(initial);
  const [rsvping, setRsvping] = useState(false);
  const [localRsvp, setLocalRsvp] = useState<string | null>(null);
  const [commentsOpen, setCommentsOpen] = useState(false);
  const [commentsLoading, setCommentsLoading] = useState(false);
  const [comments, setComments] = useState<any[] | null>(null);
  const [newComment, setNewComment] = useState('');

  const handleRsvp = async (status: string, e: React.MouseEvent) => {
    e.stopPropagation();
    if (rsvping) return;
    setRsvping(true);
    try {
      if (localRsvp === status) {
        await eventsApi.deleteRsvp(event.id);
        setLocalRsvp(null);
      } else {
        await eventsApi.rsvp(event.id, status);
        setLocalRsvp(status);
      }
      onRsvpChange();
    } catch {} finally {
      setRsvping(false);
    }
  };

  const handleReact = useCallback(async (emoji: string) => {
    try {
      const res = await eventsApi.addReaction(event.id, emoji);
      setEvent(prev => ({ ...prev, reaction_counts: res.reaction_counts, user_reaction: res.user_reaction }));
    } catch {
      console.error('Failed to react');
    }
  }, [event.id]);

  const handleRemoveReaction = useCallback(async () => {
    try {
      await eventsApi.removeReaction(event.id);
      setEvent(prev => ({ ...prev, reaction_counts: undefined, user_reaction: undefined }));
    } catch {
      console.error('Failed to remove reaction');
    }
  }, [event.id]);

  const loadComments = useCallback(async () => {
    if (comments !== null) { setCommentsOpen(o => !o); return; }
    setCommentsLoading(true);
    try {
      const res = await eventsApi.listComments(event.id);
      setComments(res);
      setCommentsOpen(true);
    } catch {
      console.error('Failed to load comments');
    } finally {
      setCommentsLoading(false);
    }
  }, [event.id, comments]);

  const handlePostComment = useCallback(async () => {
    if (!newComment.trim()) return;
    try {
      const c = await eventsApi.postComment(event.id, newComment.trim());
      setComments(prev => (prev ? [...prev, c] : [c]));
      setNewComment('');
      setEvent(prev => ({ ...prev, replies_count: prev.replies_count + 1 }));
    } catch {
      console.error('Failed to post comment');
    }
  }, [event.id, newComment]);

  const totalReactions = event.reaction_counts
    ? Object.values(event.reaction_counts).reduce((a, b) => a + b, 0)
    : 0;

  return (
    <article
      className="post-card"
      onClick={() => { if (event.source_url) window.open(event.source_url, '_blank'); }}
      style={{ cursor: event.source_url ? 'pointer' : 'default' }}
    >
      {event.picture_url && (
        <div className="event-card-banner-wrapper">
          <img className="event-card-banner-img" src={event.picture_url} alt={event.name} loading="lazy"
            onClick={e => { e.stopPropagation(); window.open(event.picture_url!, '_blank'); }}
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
          <span className="post-author-name">{event.name}</span>
          <span className="post-source-badge">{event.source}</span>
        </div>
      </div>

      <div className="post-event-info">
        <span className="event-date">
          {formatEventDate(event.start_time, event.end_time, event.is_upcoming)}
        </span>
        {event.location?.name && (
          <span className="event-location">{event.location.name}</span>
        )}
      </div>

      {event.content_html ? (
        <div className="post-content" dangerouslySetInnerHTML={{ __html: event.content_html }} />
      ) : event.content ? (
        <div className="post-content">{event.content}</div>
      ) : null}

      <div className="post-event-rsvp">
        <button className={`rsvp-btn ${localRsvp === 'going' ? 'rsvp-active' : ''}`}
          onClick={e => handleRsvp('going', e)} disabled={rsvping}>
          {localRsvp === 'going' ? '✓ Going' : 'Going'}
        </button>
        <button className={`rsvp-btn rsvp-maybe ${localRsvp === 'maybe' ? 'rsvp-active' : ''}`}
          onClick={e => handleRsvp('maybe', e)} disabled={rsvping}>
          {localRsvp === 'maybe' ? '✓ Maybe' : 'Maybe'}
        </button>
      </div>

      <div className="post-actions" onClick={e => e.stopPropagation()}>
        {isLoggedIn ? (
          <button
            className={`action-btn ${event.user_reaction ? 'action-like' : ''}`}
            onClick={() => event.user_reaction ? handleRemoveReaction() : handleReact('❤️')}
            title={event.user_reaction ? 'Remove reaction' : 'Like'}
          >
            {event.user_reaction || '♡'} <span className="action-count">{totalReactions}</span>
          </button>
        ) : (
          <span className="action-btn action-btn-disabled" title="Login required">♡ <span className="action-count">{totalReactions}</span></span>
        )}
        <span className="action-btn">↻ <span className="action-count">{event.shares_count}</span></span>
        {isLoggedIn ? (
          <button className="action-btn" onClick={loadComments}>
            ↩ <span className="action-count">{event.replies_count}</span>
          </button>
        ) : (
          <span className="action-btn action-btn-disabled" title="Login required">↩ <span className="action-count">{event.replies_count}</span></span>
        )}
        {event.source_url && (
          <a href={event.source_url} target="_blank" rel="noopener noreferrer" className="post-event-link">
            View on instance
          </a>
        )}
      </div>

      {commentsOpen && (
        <div className="post-comments" onClick={e => e.stopPropagation()}>
          <h4 className="comments-title">Comments ({event.replies_count})</h4>
          {commentsLoading ? (
            <p className="comments-loading">Loading...</p>
          ) : comments && comments.length > 0 ? (
            comments.map((c: any) => (
              <div key={c.id} className="comment-item">
                <div className="comment-header">
                  <strong>{c.author?.handle || 'unknown'}</strong>
                  <span className="comment-time">{c.created_at ? new Date(c.created_at).toLocaleDateString() : ''}</span>
                </div>
                <div className="comment-body">{c.content}</div>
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
  const [events, setEvents] = useState<EventData[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [hasMore, setHasMore] = useState(false);
  const [offset, setOffset] = useState(0);
  const [loadingMore, setLoadingMore] = useState(false);

  // Create event form state
  const [showCreate, setShowCreate] = useState(false);
  const [showMore, setShowMore] = useState(false);
  const [newEvent, setNewEvent] = useState({ name: '', content: '', start_time: '', end_time: '', location: '', picture_url: '', links: '', visibility: 'public' });
  const [creating, setCreating] = useState(false);
  const [uploading, setUploading] = useState(false);

  const handleImageUpload = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    setUploading(true);
    try {
      const fd = new FormData();
      fd.append('file', file);
      const res = await fetch(`${API}/api/events/upload-image`, {
        method: 'POST',
        headers: { Authorization: `Bearer ${localStorage.getItem('bytescape_token')}` },
        body: fd,
      });
      if (!res.ok) throw new Error(await res.text());
      const data = await res.json();
      setNewEvent(p => ({ ...p, picture_url: data.url }));
    } catch (err: any) {
      console.error('Upload failed', err);
      setError(err.message || 'Upload failed');
    } finally {
      setUploading(false);
    }
  };

  const handleCreate = async () => {
    if (!newEvent.name || !newEvent.start_time) return;
    setCreating(true);
    try {
      const body: any = {
        name: newEvent.name,
        start_time: newEvent.start_time ? newEvent.start_time + ':00Z' : '',
      };
      if (newEvent.content) body.content = newEvent.content;
      if (newEvent.end_time) body.end_time = newEvent.end_time + ':00Z';
      if (newEvent.location) body.location = newEvent.location;
      if (newEvent.picture_url) body.picture_url = newEvent.picture_url;
      if (newEvent.links) body.links = newEvent.links;
      if (newEvent.visibility) body.visibility = newEvent.visibility;

      const res = await fetch(`${API}/api/events`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${localStorage.getItem('bytescape_token')}` },
        body: JSON.stringify(body),
      });
      if (!res.ok) throw new Error(await res.text());
      const created = await res.json();

      setEvents(prev => [created as EventData, ...prev]);
      setShowCreate(false);
      setShowMore(false);
      setNewEvent({ name: '', content: '', start_time: '', end_time: '', location: '', picture_url: '', links: '', visibility: 'public' });
    } catch (err: any) {
      console.error('Failed to create event', err);
      setError(err.message || 'Failed to create event');
    } finally {
      setCreating(false);
    }
  };

  const fetchEvents = async (tab: string, currentOffset: number, append: boolean) => {
    if (!append) setLoading(true);
    else setLoadingMore(true);
    setError(null);
    try {
      const res = tab === 'all'
        ? await eventsApi.discover(20, currentOffset)
        : await eventsApi.list(tab as 'upcoming' | 'past', 20, currentOffset);
      if (append) {
        setEvents(prev => [...prev, ...res.items]);
        setOffset(currentOffset + res.items.length);
      } else {
        setEvents(res.items);
        setOffset(res.items.length);
      }
      setHasMore(res.has_more);
    } catch (err: any) {
      setError(err.message || 'Failed to load events');
    } finally {
      setLoading(false);
      setLoadingMore(false);
    }
  };

  useEffect(() => {
    setOffset(0);
    setEvents([]);
    fetchEvents(subTab, 0, false);
  }, [subTab]);

  const handleLoadMore = () => {
    fetchEvents(subTab, offset, true);
  };

  return (
    <div className="feed-column">
      <div className="feed-column-header">
        <button className="btn" onClick={() => setShowCreate(s => !s)} style={{ margin: '8px 0' }}>
          {showCreate ? 'Cancel' : '+ Create Event'}
        </button>
        {showCreate && (
          <div className="event-create-form" style={{ display: 'flex', flexDirection: 'column', gap: 8, padding: '8px 0' }}>
            <input className="input-field" placeholder="Event name *" value={newEvent.name} onChange={e => setNewEvent(p => ({ ...p, name: e.target.value }))} />
            <textarea className="input-field" placeholder="Description (HTML ok)" value={newEvent.content} onChange={e => setNewEvent(p => ({ ...p, content: e.target.value }))} rows={3} />
            <div style={{ display: 'flex', gap: 8 }}>
              <input className="input-field" type="datetime-local" placeholder="Start *" value={newEvent.start_time} onChange={e => setNewEvent(p => ({ ...p, start_time: e.target.value }))} style={{ flex: 1 }} />
              <input className="input-field" type="datetime-local" placeholder="End" value={newEvent.end_time} onChange={e => setNewEvent(p => ({ ...p, end_time: e.target.value }))} style={{ flex: 1 }} />
            </div>
            <input className="input-field" placeholder="Location" value={newEvent.location} onChange={e => setNewEvent(p => ({ ...p, location: e.target.value }))} />
            <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
              <input type="file" accept="image/*" onChange={handleImageUpload} disabled={uploading} style={{ flex: 1, fontSize: 12 }} />
              {uploading && <span style={{ fontSize: 12, color: 'var(--text-muted)' }}>Uploading...</span>}
            </div>
            {newEvent.picture_url && (
              <div style={{ position: 'relative', maxHeight: 120, overflow: 'hidden', borderRadius: 4 }}>
                <img src={newEvent.picture_url} alt="Preview" style={{ width: '100%', objectFit: 'cover' }} />
                <button onClick={() => setNewEvent(p => ({ ...p, picture_url: '' }))} style={{ position: 'absolute', top: 4, right: 4, background: 'rgba(0,0,0,0.6)', color: '#fff', border: 'none', borderRadius: 3, cursor: 'pointer', fontSize: 12 }}>✕</button>
              </div>
            )}
            <button className="btn" onClick={() => setShowMore(s => !s)} style={{ textAlign: 'left', fontSize: 12, background: 'var(--bg-tertiary)' }}>
              {showMore ? '▾ Less options' : '▸ More options'}
            </button>
            {showMore && (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                <input className="input-field" placeholder="Links (comma-separated URLs)" value={newEvent.links} onChange={e => setNewEvent(p => ({ ...p, links: e.target.value }))} />
                <select className="input-field" value={newEvent.visibility} onChange={e => setNewEvent(p => ({ ...p, visibility: e.target.value }))}>
                  <option value="public">Public</option>
                  <option value="followers">Followers only</option>
                  <option value="private">Private</option>
                </select>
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
          {events.map(event => <EventPostCard key={event.id} event={event} onRsvpChange={onRsvpChange} />)}
        </div>
        {hasMore && (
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

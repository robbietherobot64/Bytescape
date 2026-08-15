import React, { useEffect, useState, useCallback } from 'react';
import { eventsApi, EventData } from '../utils/api';

function formatEventDate(startTime: string, endTime?: string, isUpcoming?: boolean): string {
  const start = new Date(startTime);
  const end = endTime ? new Date(endTime) : undefined;

  const fmtDateWithYear = (d: Date) => {
    const now = new Date();
    const opts: Intl.DateTimeFormatOptions = { weekday: 'short', month: 'short', day: 'numeric' };
    if (d.getFullYear() !== now.getFullYear()) {
      opts.year = 'numeric';
    }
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

function EventCard({ event: initial }: { event: EventData }) {
  const isLoggedIn = !!localStorage.getItem('bytescape_token');
  const [event, setEvent] = useState(initial);
  const [commentsOpen, setCommentsOpen] = useState(false);
  const [commentsLoading, setCommentsLoading] = useState(false);
  const [comments, setComments] = useState<any[] | null>(null);
  const [newComment, setNewComment] = useState('');

  const handleReact = useCallback(async (emoji: string) => {
    try {
      const res = await eventsApi.addReaction(event.id, emoji);
      setEvent(prev => ({
        ...prev,
        reaction_counts: res.reaction_counts,
        user_reaction: res.user_reaction,
      }));
    } catch (e) {
      console.error('Failed to react', e);
    }
  }, [event.id]);

  const handleRemoveReaction = useCallback(async () => {
    try {
      await eventsApi.removeReaction(event.id);
      setEvent(prev => ({
        ...prev,
        reaction_counts: undefined,
        user_reaction: undefined,
      }));
    } catch (e) {
      console.error('Failed to remove reaction', e);
    }
  }, [event.id]);

  const loadComments = useCallback(async () => {
    if (comments !== null) { setCommentsOpen(o => !o); return; }
    setCommentsLoading(true);
    try {
      const res = await eventsApi.listComments(event.id);
      setComments(res);
      setCommentsOpen(true);
    } catch (e) {
      console.error('Failed to load comments', e);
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
    } catch (e) {
      console.error('Failed to post comment', e);
    }
  }, [event.id, newComment]);

  const totalReactions = event.reaction_counts
    ? Object.values(event.reaction_counts).reduce((a, b) => a + b, 0)
    : 0;

  return (
    <div
      className="event-card"
      onClick={() => {
        if (event.source_url) window.open(event.source_url, '_blank');
      }}
      style={{ cursor: event.source_url ? 'pointer' : 'default' }}
    >
      {event.picture_url && (
        <div className="event-card-banner-wrapper">
          <img
            className="event-card-banner-img"
            src={event.picture_url}
            alt={event.name}
            loading="lazy"
            onError={e => {
              const target = e.target as HTMLImageElement;
              target.style.display = 'none';
              target.parentElement!.style.display = 'none';
            }}
          />
        </div>
      )}
      <div className="event-card-body" onClick={e => e.stopPropagation()}>
        <div className="event-card-source">
          {event.attributed_to ? new URL(event.attributed_to).hostname : event.source}
        </div>
        <div className="event-card-date">
          {formatEventDate(event.start_time, event.end_time, event.is_upcoming)}
        </div>
        <h3 className="event-card-name">{event.name}</h3>
        {event.location?.name && (
          <div className="event-card-location">{event.location.name}</div>
        )}
        {event.content_html ? (
          <div className="event-card-content" dangerouslySetInnerHTML={{ __html: event.content_html }} />
        ) : event.content ? (
          <div className="event-card-content">{event.content}</div>
        ) : null}
        <div className="event-card-actions">
          {isLoggedIn ? (
            <button
              className={`action-btn ${event.user_reaction ? 'action-like' : ''}`}
              onClick={e => {
                e.stopPropagation();
                if (event.user_reaction) handleRemoveReaction();
                else handleReact('❤️');
              }}
              title={event.user_reaction ? 'Remove reaction' : 'Like'}
            >
              {event.user_reaction ? event.user_reaction : '♡'} {' '}
              <span className="action-count">{totalReactions}</span>
            </button>
          ) : (
            <span className="action-btn action-btn-disabled" title="Login required">
              ♡ <span className="action-count">{totalReactions}</span>
            </span>
          )}
          <button className="action-btn" onClick={e => e.stopPropagation()}>
            ↻ <span className="action-count">{event.shares_count}</span>
          </button>
          {isLoggedIn ? (
            <button className="action-btn" onClick={e => { e.stopPropagation(); loadComments(); }}>
              ↩ <span className="action-count">{event.replies_count}</span>
            </button>
          ) : (
            <span className="action-btn action-btn-disabled" title="Login required">
              ↩ <span className="action-count">{event.replies_count}</span>
            </span>
          )}
          {event.source_url && (
            <span className="event-card-link">Click to view on instance</span>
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
                    <strong>{c.author_handle || c.author?.handle || 'unknown'}</strong>
                    <span className="comment-time">
                      {c.created_at ? new Date(c.created_at).toLocaleDateString() : ''}
                    </span>
                  </div>
                  <div className="comment-body">{c.content}</div>
                </div>
              ))
            ) : (
              <p className="comments-empty">No comments yet.</p>
            )}
            <div style={{ display: 'flex', gap: 8, marginTop: 10 }}>
              <input
                className="input-field"
                style={{ flex: 1, fontSize: 13 }}
                placeholder="Write a comment..."
                value={newComment}
                onChange={e => setNewComment(e.target.value)}
                onKeyDown={e => { if (e.key === 'Enter') handlePostComment(); }}
              />
              <button className="btn" style={{ padding: '8px 16px', fontSize: 13 }} onClick={handlePostComment}>
                Post
              </button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}

export default function EventsScreen() {
  const [events, setEvents] = useState<EventData[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [activeTab, setActiveTab] = useState<'all' | 'upcoming' | 'past'>('all');
  const [hasMore, setHasMore] = useState(false);
  const [offset, setOffset] = useState(0);
  const [loadingMore, setLoadingMore] = useState(false);

  const fetchEvents = async (tab: 'all' | 'upcoming' | 'past', append = false) => {
    const currentOffset = append ? offset : 0;
    if (!append) setLoading(true);
    else setLoadingMore(true);
    setError(null);

    try {
      const status = tab === 'all' ? 'all' : tab;
      const res = tab === 'all'
        ? await eventsApi.discover(20, currentOffset)
        : await eventsApi.list(status, 20, currentOffset);
      if (append) {
        setEvents(prev => [...prev, ...res.items]);
      } else {
        setEvents(res.items);
      }
      setHasMore(res.has_more);
      if (append) setOffset(prev => prev + res.items.length);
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
    fetchEvents(activeTab, false);
  }, [activeTab]);

  const handleLoadMore = () => {
    fetchEvents(activeTab, true);
  };

  return (
    <div className="events-screen">
      <div className="events-sub-tabs">
        <button
          className={`events-sub-tab ${activeTab === 'all' ? 'active' : ''}`}
          onClick={() => setActiveTab('all')}
        >
          All
        </button>
        <button
          className={`events-sub-tab ${activeTab === 'upcoming' ? 'active' : ''}`}
          onClick={() => setActiveTab('upcoming')}
        >
          Upcoming
        </button>
        <button
          className={`events-sub-tab ${activeTab === 'past' ? 'active' : ''}`}
          onClick={() => setActiveTab('past')}
        >
          Past
        </button>
      </div>

      <div className="events-list">
        {loading && !loadingMore && (
          <div className="events-loading">Loading events...</div>
        )}

        {error && (
          <div className="events-empty">{error}</div>
        )}

        {!loading && !error && events.length === 0 && (
          <div className="events-empty">
            {activeTab === 'all'
              ? 'No events found. Discovered events will appear here.'
              : activeTab === 'upcoming'
              ? 'No upcoming events. Follow event-posting accounts to see their events here.'
              : 'No past events.'}
          </div>
        )}

        {events.map(event => (
          <EventCard event={event} key={event.id} />
        ))}

        {hasMore && (
          <div className="events-load-more">
            <button
              className="btn"
              onClick={handleLoadMore}
              disabled={loadingMore}
            >
              {loadingMore ? 'Loading...' : 'Load more'}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

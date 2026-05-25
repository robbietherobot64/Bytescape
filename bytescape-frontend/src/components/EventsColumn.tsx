import { useState, useEffect, useCallback } from 'react';
import { eventsApi, type EventData } from '../utils/api';

function formatEventDate(startTime: string, endTime?: string, isUpcoming?: boolean): string {
  const start = new Date(startTime);
  const end = endTime ? new Date(endTime) : undefined;

  const dayNames = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
  const monthNames = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

  const formatDay = (d: Date) => dayNames[d.getUTCDay()];
  const formatMonthDate = (d: Date) => `${monthNames[d.getUTCMonth()]} ${d.getUTCDate()}`;
  const formatTime = (d: Date) => {
    let hours = d.getUTCHours();
    const ampm = hours >= 12 ? 'PM' : 'AM';
    hours = hours % 12 || 12;
    const mins = d.getUTCMinutes().toString().padStart(2, '0');
    return `${hours}:${mins} ${ampm}`;
  };

  if (!isUpcoming) {
    return `Happened on ${formatDay(start)}, ${formatMonthDate(start)}, ${start.getUTCFullYear()}`;
  }

  if (end && start.getUTCFullYear() === end.getUTCFullYear() &&
      start.getUTCMonth() === end.getUTCMonth() &&
      start.getUTCDate() === end.getUTCDate()) {
    return `${formatDay(start)}, ${formatMonthDate(start)} \u00b7 ${formatTime(start)} \u2013 ${formatTime(end)}`;
  }

  if (end) {
    return `${formatMonthDate(start)} \u2013 ${formatMonthDate(end)}, ${end.getUTCFullYear()}`;
  }

  return `${formatDay(start)}, ${formatMonthDate(start)} \u00b7 ${formatTime(start)}`;
}

interface EventCardProps {
  event: EventData;
  onRsvpChange: () => void;
}

function EventPostCard({ event, onRsvpChange }: EventCardProps) {
  const [rsvping, setRsvping] = useState(false);

  const handleRsvp = async (status: string, e: React.MouseEvent) => {
    e.stopPropagation();
    if (rsvping) return;
    setRsvping(true);
    try {
      await eventsApi.rsvp(event.id, status);
      onRsvpChange();
    } catch {} finally {
      setRsvping(false);
    }
  };

  return (
    <article
      className="post-card"
      onClick={() => {
        if (event.source_url) window.open(event.source_url, '_blank');
      }}
      style={{ cursor: event.source_url ? 'pointer' : 'default' }}
    >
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
      <div className="post-event-rsvp">
        <button className="rsvp-btn" onClick={e => handleRsvp('going', e)} disabled={rsvping}>
          Going
        </button>
        <button className="rsvp-btn rsvp-maybe" onClick={e => handleRsvp('maybe', e)} disabled={rsvping}>
          Maybe
        </button>
      </div>
      {event.source_url && (
        <div className="post-event-link">
          <a href={event.source_url} target="_blank" rel="noopener noreferrer" onClick={e => e.stopPropagation()}>
            View on instance
          </a>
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

  const fetchEvents = useCallback(async (tab: string, currentOffset: number, append: boolean) => {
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
  }, []);

  useEffect(() => {
    setOffset(0);
    setEvents([]);
    fetchEvents(subTab, 0, false);
  }, [subTab, fetchEvents]);

  const handleLoadMore = () => {
    fetchEvents(subTab, offset, true);
  };

  return (
    <div className="feed-column">
      <div className="events-sub-tabs">
        <button
          className={`events-sub-tab ${subTab === 'all' ? 'active' : ''}`}
          onClick={() => onSubTabChange('all')}
        >
          All
        </button>
        <button
          className={`events-sub-tab ${subTab === 'upcoming' ? 'active' : ''}`}
          onClick={() => onSubTabChange('upcoming')}
        >
          Upcoming
        </button>
        <button
          className={`events-sub-tab ${subTab === 'past' ? 'active' : ''}`}
          onClick={() => onSubTabChange('past')}
        >
          Past
        </button>
      </div>

      <div className="feed-column-scroll">
        {loading && !loadingMore && (
          <div className="events-loading">Loading events...</div>
        )}

        {error && (
          <div className="events-empty">{error}</div>
        )}

        {!loading && !error && events.length === 0 && (
          <div className="events-empty">
            {subTab === 'all'
              ? 'No events found. Discovered events will appear here.'
              : subTab === 'upcoming'
              ? 'No upcoming events.'
              : 'No past events.'}
          </div>
        )}

        <div className="post-list">
          {events.map(event => (
            <EventPostCard key={event.id} event={event} onRsvpChange={onRsvpChange} />
          ))}
        </div>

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

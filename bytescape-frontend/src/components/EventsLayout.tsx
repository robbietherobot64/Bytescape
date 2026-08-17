import { useState, useEffect, useCallback } from 'react';
import EventsSidebar, { type EventsFilters } from './EventsSidebar';
import EventsColumn from './EventsColumn';
import EventsRightPanel from './EventsRightPanel';
import { eventsApi, type EventEntry } from '../utils/api';

export default function EventsLayout() {
  const [subTab, setSubTab] = useState<'all' | 'upcoming' | 'past'>('all');
  const [filters, setFilters] = useState<EventsFilters>({
    dateFrom: '',
    dateTo: '',
    location: '',
    query: '',
  });
  const [rsvps, setRsvps] = useState<EventEntry[]>([]);

  const loadRsvps = useCallback(async () => {
    try {
      const res = await eventsApi.list('all', 100);
      setRsvps((res.items || []).filter(e => e.viewer_rsvp));
    } catch {
      setRsvps([]);
    }
  }, []);

  useEffect(() => {
    loadRsvps();
  }, [loadRsvps]);

  const handleRsvpChange = useCallback(() => {
    loadRsvps();
  }, [loadRsvps]);

  return (
    <div className="feed-layout">
      <EventsSidebar
        filters={filters}
        onChange={setFilters}
        onApply={() => {}}
      />
      <EventsColumn
        subTab={subTab}
        onSubTabChange={setSubTab}
        onRsvpChange={handleRsvpChange}
      />
      <EventsRightPanel rsvps={rsvps} />
    </div>
  );
}

import { useState } from 'react';
import type { EventData } from '../utils/api';

interface Props {
  rsvps: EventData[];
}

export default function EventsRightPanel({ rsvps }: Props) {
  const [activeTab, setActiveTab] = useState<'going' | 'maybe'>('going');

  const filtered = rsvps.filter(r => r.rsvp_status === activeTab);

  return (
    <div className="social-column">
      <div className="social-tabs">
        <button
          className={`social-tab ${activeTab === 'going' ? 'active' : ''}`}
          onClick={() => setActiveTab('going')}
        >
          Going
        </button>
        <button
          className={`social-tab ${activeTab === 'maybe' ? 'active' : ''}`}
          onClick={() => setActiveTab('maybe')}
        >
          Maybe
        </button>
      </div>
      <div className="social-content friends-list">
        {filtered.length === 0 ? (
          <div className="friend-item">
            <span className="friend-handle" style={{ color: 'var(--text-muted)', fontStyle: 'italic' }}>
              {activeTab === 'going' ? 'No events you\'re going to' : 'No events you might attend'}
            </span>
          </div>
        ) : (
          filtered.map(rsvp => (
            <div
              key={rsvp.id}
              className="friend-item"
              onClick={() => {
                if (rsvp.source_url) window.open(rsvp.source_url, '_blank');
              }}
              style={{
                cursor: rsvp.source_url ? 'pointer' : 'default',
                flexDirection: 'column',
                alignItems: 'flex-start',
                gap: '2px',
              }}
            >
              <span style={{ fontSize: 13, color: 'var(--text-primary)' }}>{rsvp.name}</span>
              <span style={{ fontSize: 11, color: 'var(--text-muted)' }}>
                {new Date(rsvp.start_time).toLocaleDateString()}
              </span>
            </div>
          ))
        )}
      </div>
    </div>
  );
}

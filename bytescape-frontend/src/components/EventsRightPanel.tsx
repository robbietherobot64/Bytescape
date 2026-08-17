import { useState } from 'react';
import type { EventEntry } from '../utils/api';

interface Props {
  rsvps: EventEntry[];
}

export default function EventsRightPanel({ rsvps }: Props) {
  const [activeTab, setActiveTab] = useState<'going' | 'maybe'>('going');

  const filtered = rsvps.filter(r => r.viewer_rsvp === activeTab);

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
              key={rsvp.uri}
              className="friend-item"
              style={{
                cursor: 'default',
                flexDirection: 'column',
                alignItems: 'flex-start',
                gap: '2px',
              }}
            >
              <span style={{ fontSize: 13, color: 'var(--text-primary)' }}>{rsvp.title}</span>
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

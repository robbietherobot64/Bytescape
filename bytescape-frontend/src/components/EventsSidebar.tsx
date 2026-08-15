import React from 'react';

export interface EventsFilters {
  dateFrom: string;
  dateTo: string;
  location: string;
  query: string;
}

interface Props {
  filters: EventsFilters;
  onChange: (filters: EventsFilters) => void;
  onApply: (filters: EventsFilters) => void;
}

export default function EventsSidebar({ filters, onChange, onApply }: Props) {
  const update = (patch: Partial<EventsFilters>) => {
    onChange({ ...filters, ...patch });
  };

  return (
    <div className="sidebar-column">
      <div className="sidebar-header">
        <span className="sidebar-title">EVENTS</span>
      </div>

      <div className="sidebar-categories" style={{ padding: '10px 12px' }}>
        <div className="form-group" style={{ gap: '10px' }}>
          <label>Date From</label>
          <input
            className="input-field"
            type="date"
            value={filters.dateFrom}
            onChange={e => update({ dateFrom: e.target.value })}
          />
          <label>Date To</label>
          <input
            className="input-field"
            type="date"
            value={filters.dateTo}
            onChange={e => update({ dateTo: e.target.value })}
          />
          <label>Location</label>
          <input
            className="input-field"
            type="text"
            placeholder="> CITY, VENUE..."
            value={filters.location}
            onChange={e => update({ location: e.target.value })}
          />
          <label>Search</label>
          <input
            className="input-field"
            type="text"
            placeholder="> EVENT NAME..."
            value={filters.query}
            onChange={e => update({ query: e.target.value })}
          />
          <div style={{ display: 'flex', gap: '8px', marginTop: '8px' }}>
            <button className="btn btn-block" onClick={() => onApply({ ...filters })}>
              Apply Filters
            </button>
            <button
              className="btn btn-block"
              onClick={() => {
                const cleared = { dateFrom: '', dateTo: '', location: '', query: '' };
                onChange(cleared);
                onApply(cleared);
              }}
              style={{ borderColor: 'var(--border-dim)', color: 'var(--text-muted)' }}
            >
              Clear
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

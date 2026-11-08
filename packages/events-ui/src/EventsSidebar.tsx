import { useState } from "react";

export interface EventFilters {
  q: string;
  date_from: string;
  date_to: string;
  location: string;
}

interface Props {
  filters: EventFilters;
  onApply: (filters: EventFilters) => void;
}

/** Filter rail: edits stay local until Apply, so each keystroke is not a
 * request (the old sidebar's Apply button was a no-op — here it commits). */
export default function EventsSidebar({ filters, onApply }: Props) {
  const [draft, setDraft] = useState<EventFilters>(filters);

  const field = (key: keyof EventFilters) => (e: React.ChangeEvent<HTMLInputElement>) =>
    setDraft((d) => ({ ...d, [key]: e.target.value }));

  return (
    <aside className="ev-sidebar">
      <h3 className="ev-sidebar-title">&gt; FILTERS</h3>
      <label className="ev-field">
        <span>Search</span>
        <input
          type="search"
          placeholder="name or description…"
          value={draft.q}
          onChange={field("q")}
        />
      </label>
      <label className="ev-field">
        <span>From</span>
        <input type="date" value={draft.date_from} onChange={field("date_from")} />
      </label>
      <label className="ev-field">
        <span>To</span>
        <input type="date" value={draft.date_to} onChange={field("date_to")} />
      </label>
      <label className="ev-field">
        <span>Location</span>
        <input
          type="text"
          placeholder="city, venue…"
          value={draft.location}
          onChange={field("location")}
        />
      </label>
      <div className="ev-sidebar-actions">
        <button
          type="button"
          className="ev-btn"
          onClick={() => {
            setDraft(filters);
            onApply({ q: "", date_from: "", date_to: "", location: "" });
          }}
        >
          &gt; CLEAR
        </button>
        <button
          type="button"
          className="ev-btn ev-btn-primary"
          onClick={() => onApply(draft)}
        >
          &gt; APPLY
        </button>
      </div>
    </aside>
  );
}

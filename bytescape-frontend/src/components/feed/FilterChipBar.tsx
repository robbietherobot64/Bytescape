import type { FeedFilter } from "../../lib/types";

interface Props {
  filters: FeedFilter[];
  onRemove: (id: string) => void;
  onClearAll: () => void;
}

/**
 * FilterChipBar — visible only when activeFilters.size > 0.
 * Each chip is individually removable (fixes v1 bug #2).
 */
export function FilterChipBar({ filters, onRemove, onClearAll }: Props) {
  if (filters.length === 0) return null;

  return (
    <div className="filter-chip-bar" role="group" aria-label="Active filters" aria-live="polite">
      {filters.map((f) => (
        <button
          key={f.id}
          className="filter-chip"
          onClick={() => onRemove(f.id)}
          onKeyDown={(e) => { if (e.key === "Backspace") onRemove(f.id); }}
          aria-label={`Remove filter: ${f.label}`}
        >
          {f.icon} {f.label} <span className="fc-close">✕</span>
        </button>
      ))}
      {filters.length >= 2 && (
        <button className="filter-clear-all" onClick={onClearAll}>Clear all</button>
      )}
    </div>
  );
}

import {
  INTEREST_CATEGORIES,
  INTEREST_SUGGESTIONS,
  getInterestLabel,
} from '../utils/interests';

interface Props {
  /** User's selected interest ids. */
  interests: string[];
  /** The expanded picker category these suggestions belong under. */
  categoryId: string;
  /** Toggle a suggestion (id = suggestion text), like any custom interest. */
  onToggle: (id: string) => void;
}

/**
 * Renders inside an expanded category when one of its selected interests has
 * "more specific" suggestions: real-world entities beyond the fixed picker
 * vocabulary (e.g. selecting Books & Literature surfaces authors/series).
 * Returns null when the category has no selected suggestion-bearing interest.
 */
export default function InterestSuggestions({ interests, categoryId, onToggle }: Props) {
  const cat = INTEREST_CATEGORIES.find((c) => c.id === categoryId);
  if (!cat) return null;

  const selected = new Set(interests.map((i) => i.toLowerCase()));
  const host = cat.interests.find(
    (i) => selected.has(i.id.toLowerCase()) && (INTEREST_SUGGESTIONS[i.id]?.length ?? 0) > 0,
  );
  if (!host) return null;

  const suggestions = INTEREST_SUGGESTIONS[host.id];

  return (
    <div
      role="group"
      aria-label="Suggested interests"
      style={{ flexBasis: '100%', marginTop: 6, display: 'flex', flexDirection: 'column', gap: 6 }}
    >
      <span style={{ fontSize: 11, color: 'var(--text-muted)' }}>
        More specific for {getInterestLabel(host.id)}:
      </span>
      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
        {suggestions.map((s) => (
          <button
            key={s}
            type="button"
            className={`chip${selected.has(s.toLowerCase()) ? ' selected' : ''}`}
            aria-pressed={selected.has(s.toLowerCase())}
            onClick={() => onToggle(s)}
          >
            {s}
          </button>
        ))}
      </div>
    </div>
  );
}

// Map/list toggle primitive and the coordinate-exclusion disclosure note (D7),
// shared by the Events and Exchange surfaces.

export interface MapListToggleProps {
  value: "map" | "list";
  onChange: (value: "map" | "list") => void;
}

/** Two-button map/list toggle for a screen toolbar. */
export function MapListToggle({ value, onChange }: MapListToggleProps) {
  return (
    <div className="mapui-toggle" role="group" aria-label="View mode">
      <button
        type="button"
        className={value === "list" ? "mapui-toggle-btn active" : "mapui-toggle-btn"}
        aria-pressed={value === "list"}
        onClick={() => onChange("list")}
      >
        ☰ List
      </button>
      <button
        type="button"
        className={value === "map" ? "mapui-toggle-btn active" : "mapui-toggle-btn"}
        aria-pressed={value === "map"}
        onClick={() => onChange("map")}
      >
        🗺 Map
      </button>
    </div>
  );
}

export interface MapExclusionNoteProps {
  /** How many result-set items lack coordinates (map-excluded). */
  hidden?: number;
  /** True when the bounded map fetch truncated the result set. */
  truncated?: boolean;
}

/** The map view's mandatory disclosure: items without coordinates are
 *  excluded from the map only — the list view is unchanged. */
export function MapExclusionNote({ hidden, truncated }: MapExclusionNoteProps) {
  const exclusion =
    hidden === undefined
      ? "Items without coordinates are not shown on the map."
      : hidden === 0
        ? "All items in this view have coordinates."
        : `${hidden} ${hidden === 1 ? "item" : "items"} without coordinates ${
            hidden === 1 ? "is" : "are"
          } not shown on the map — see the list view for ${hidden === 1 ? "it" : "them"}.`;
  return (
    <p className="mapui-note">
      {exclusion}
      {truncated
        ? " Only the first results are shown — narrow your filters to see the rest."
        : null}
    </p>
  );
}

/**
 * InterestWidget — interests as tags (spec 4.4).
 * Gear opens the picker modal: static category list (v1 INTEREST_CATEGORIES)
 * + manual entry, max 20. Selection returns via callback (v1 localStorage
 * round-trip fixed). Read-only for visitors.
 */
import { useState } from "react";
import { INTEREST_CATEGORIES, MAX_INTERESTS, interestIcon, interestLabel } from "./widgetRegistry";
import { InterestTags } from "./widgets";

interface Props {
  interests: string[];
  isOwn: boolean;
  onInterestsChange: (interests: string[]) => void;
}

export function InterestWidget({ interests, isOwn, onInterestsChange }: Props) {
  const [pickerOpen, setPickerOpen] = useState(false);

  return (
    <div className="interest-widget" data-tour="interests">
      <div className="widget-header">
        <span className="widget-title">⭐ Interests</span>
        {isOwn && (
          <button className="widget-ctl" onClick={() => setPickerOpen(true)} aria-label="Edit interests">
            ⚙
          </button>
        )}
      </div>
      <div className="widget-body">
        {interests.length === 0 ? (
          <div className="widget-empty">
            {isOwn ? "No interests yet. Click ⚙ to add some." : "No interests selected."}
          </div>
        ) : (
          <InterestTags interests={interests} />
        )}
      </div>
      {pickerOpen && (
        <InterestPicker
          selected={interests}
          onClose={() => setPickerOpen(false)}
          onSave={(next) => {
            onInterestsChange(next);
            setPickerOpen(false);
          }}
        />
      )}
    </div>
  );
}

function InterestPicker({
  selected,
  onClose,
  onSave,
}: {
  selected: string[];
  onClose: () => void;
  onSave: (interests: string[]) => void;
}) {
  const [sel, setSel] = useState<string[]>(selected);
  const [manual, setManual] = useState("");

  const toggle = (id: string) => {
    setSel((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : prev.length >= MAX_INTERESTS ? prev : [...prev, id],
    );
  };

  const addManual = () => {
    const value = manual.trim();
    if (!value) return;
    if (sel.includes(value)) {
      setManual("");
      return;
    }
    if (sel.length >= MAX_INTERESTS) return;
    setSel((prev) => [...prev, value]);
    setManual("");
  };

  return (
    <div className="interest-picker-overlay" onClick={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="interest-picker" role="dialog" aria-label="Pick your interests">
        <div className="ip-header">
          <span className="ip-title">Pick your interests</span>
          <button className="ip-close" onClick={onClose} aria-label="Close">✕</button>
        </div>

        <div className="ip-manual">
          <input
            value={manual}
            onChange={(e) => setManual(e.target.value)}
            onKeyDown={(e) => { if (e.key === "Enter") { e.preventDefault(); addManual(); } }}
            placeholder="type your own…"
            aria-label="Add a custom interest"
          />
          <button className="ip-add" onClick={addManual} aria-label="Add interest">Add</button>
        </div>

        <div className="ip-categories">
          {INTEREST_CATEGORIES.map((cat) => (
            <div className="ip-category" key={cat.id}>
              <div className="ip-cat-label">{cat.icon} {cat.label}</div>
              <div className="ip-cat-tags">
                {cat.interests.map((it) => (
                  <button
                    key={it.id}
                    className={`ip-tag${sel.includes(it.id) ? " selected" : ""}`}
                    onClick={() => toggle(it.id)}
                    aria-pressed={sel.includes(it.id)}
                  >
                    {it.label}
                  </button>
                ))}
              </div>
            </div>
          ))}
        </div>

        <div className="ip-selected">
          <span className="ip-selected-label">Selected ({sel.length}/{MAX_INTERESTS}):</span>
          {sel.length === 0 ? (
            <span className="ip-selected-empty">none yet</span>
          ) : (
            <div className="ip-selected-tags">
              {sel.map((id) => (
                <button key={id} className="ip-selected-tag" onClick={() => toggle(id)} aria-label={`Remove ${interestLabel(id)}`}>
                  {interestIcon(id)} {interestLabel(id)} ×
                </button>
              ))}
            </div>
          )}
        </div>

        <div className="ip-actions">
          <button className="ip-cancel" onClick={onClose}>Cancel</button>
          <button className="ip-save" onClick={() => onSave(sel)} disabled={sel.length > MAX_INTERESTS}>
            Save
          </button>
        </div>
      </div>
    </div>
  );
}

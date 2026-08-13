/**
 * WidgetThemeEditor — per-widget bg/border/radius/text/font/padding/shadow
 * editor (spec 4.5, v1 KEEP verdict). Live preview of the target widget while
 * editing; "apply to all widgets" action; preset swatches per active theme.
 */
import { useState } from "react";
import type { WidgetTheme } from "../../lib/profile-types";
import { FONT_OPTIONS, THEME_PRESETS } from "./widgetRegistry";

interface Props {
  theme: WidgetTheme;
  onSave: (theme: WidgetTheme) => void;
  onApplyToAll: (theme: WidgetTheme) => void;
  onClose: () => void;
}

export function WidgetThemeEditor({ theme, onSave, onApplyToAll, onClose }: Props) {
  const [draft, setDraft] = useState<WidgetTheme>({ ...theme });

  const set = <K extends keyof WidgetTheme>(key: K, value: WidgetTheme[K]) => {
    setDraft((prev) => ({ ...prev, [key]: value }));
  };

  const previewStyle: Record<string, string> = {
    background: draft.background,
    borderColor: draft.border_color,
    borderRadius: `${draft.border_radius}px`,
    color: draft.text_color,
    fontFamily: draft.font_family,
    padding: `${draft.padding}px`,
    boxShadow: draft.shadow,
  };

  return (
    <div className="theme-editor-overlay" onClick={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="theme-editor" role="dialog" aria-label="Widget theme editor">
        <div className="te-header">
          <span className="te-title">🎨 Widget Theme</span>
          <button className="te-close" onClick={onClose} aria-label="Close">✕</button>
        </div>

        <div className="te-preview" style={previewStyle}>
          <span className="te-preview-text">Live preview</span>
        </div>

        <div className="te-field">
          <label htmlFor="te-name">Theme name</label>
          <input id="te-name" value={draft.name} onChange={(e) => set("name", e.target.value)} />
        </div>

        <div className="te-field">
          <label htmlFor="te-bg">Background</label>
          <div className="te-color-row">
            <input id="te-bg" type="color" value={draft.background} onChange={(e) => set("background", e.target.value)} />
            <input value={draft.background} onChange={(e) => set("background", e.target.value)} aria-label="Background hex" />
          </div>
        </div>

        <div className="te-field">
          <label htmlFor="te-border">Border color</label>
          <div className="te-color-row">
            <input id="te-border" type="color" value={draft.border_color} onChange={(e) => set("border_color", e.target.value)} />
            <input value={draft.border_color} onChange={(e) => set("border_color", e.target.value)} aria-label="Border hex" />
          </div>
        </div>

        <div className="te-field">
          <label htmlFor="te-radius">Border radius: {draft.border_radius}px</label>
          <input id="te-radius" type="range" min={0} max={24} value={draft.border_radius} onChange={(e) => set("border_radius", Number(e.target.value))} />
        </div>

        <div className="te-field">
          <label htmlFor="te-text">Text color</label>
          <div className="te-color-row">
            <input id="te-text" type="color" value={draft.text_color} onChange={(e) => set("text_color", e.target.value)} />
            <input value={draft.text_color} onChange={(e) => set("text_color", e.target.value)} aria-label="Text hex" />
          </div>
        </div>

        <div className="te-field">
          <label htmlFor="te-font">Font family</label>
          <select id="te-font" value={draft.font_family} onChange={(e) => set("font_family", e.target.value)}>
            {FONT_OPTIONS.map((f) => (
              <option key={f} value={f}>{f}</option>
            ))}
          </select>
        </div>

        <div className="te-field">
          <label htmlFor="te-padding">Padding: {draft.padding}px</label>
          <input id="te-padding" type="range" min={0} max={40} value={draft.padding} onChange={(e) => set("padding", Number(e.target.value))} />
        </div>

        <div className="te-field">
          <label htmlFor="te-shadow">Shadow</label>
          <select id="te-shadow" value={draft.shadow} onChange={(e) => set("shadow", e.target.value)}>
            <option value="none">None</option>
            <option value="0 4px 12px rgba(0,0,0,0.4)">Soft</option>
            <option value="0 8px 24px rgba(0,0,0,0.6)">Deep</option>
          </select>
        </div>

        <div className="te-presets">
          <span className="te-presets-label">Presets:</span>
          {THEME_PRESETS.map((p) => (
            <button
              key={p.id}
              className="te-preset"
              style={{ background: p.swatch }}
              title={p.name}
              onClick={() => {
                setDraft((prev) => ({
                  ...prev,
                  background: p.css["--theme-surface"] ?? prev.background,
                  border_color: p.css["--theme-border"] ?? prev.border_color,
                  text_color: p.css["--theme-text"] ?? prev.text_color,
                }));
              }}
              aria-label={`Apply ${p.name} preset`}
            />
          ))}
        </div>

        <div className="te-actions">
          <button className="te-apply-all" onClick={() => onApplyToAll(draft)}>Apply to all widgets</button>
          <div className="te-right">
            <button className="te-cancel" onClick={onClose}>Cancel</button>
            <button className="te-save" onClick={() => onSave(draft)}>Save</button>
          </div>
        </div>
      </div>
    </div>
  );
}

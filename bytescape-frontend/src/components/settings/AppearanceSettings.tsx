/**
 * AppearanceSettings — theme selection, app-wide toggle, and the sanitized
 * custom CSS editor (settings spec 4.3, BYTES-54). Selection is staged
 * locally and saved with one button; the live preview panel re-renders the
 * selected theme + sanitized CSS without touching the rest of the app.
 */
import { useMemo, useState } from "react";
import type { UserSettings, AppearanceInput } from "../../lib/settings-api";
import type { WidgetTheme } from "../../lib/profile-types";
import { THEME_PRESETS, themePreset } from "../profile/widgetRegistry";
import { sanitizeCustomCss } from "../../lib/theme";

interface Props {
  settings: UserSettings;
  onSave: (input: AppearanceInput) => Promise<void>;
}

/** Roughly count top-level rules for the sanitizer feedback line. */
function countRules(css: string): number {
  if (!css.trim()) return 0;
  let depth = 0;
  let rules = 0;
  for (let i = 0; i < css.length; i++) {
    const c = css[i];
    if (c === "{") {
      if (depth === 0) rules++;
      depth++;
    } else if (c === "}") {
      depth = Math.max(0, depth - 1);
    }
  }
  return rules;
}

/** Constructs the sanitizer always strips — shown as a live warning. */
const STRIPPED_HINT = [
  { re: /!important/i, label: "!important" },
  { re: /position\s*:/i, label: "position" },
  { re: /url\s*\(/i, label: "url(...)" },
  { re: /@import/i, label: "@import" },
  { re: /#/, label: "id selectors" },
  { re: /body|html|:root/, label: "body/html selectors" },
];

function WidgetThemeList({ themes }: { themes: WidgetTheme[] | null }) {
  if (!themes || themes.length === 0) {
    return <div className="wt-empty">No per-widget themes saved yet — edit a widget's ⚙ on your profile.</div>;
  }
  return (
    <ul className="wt-list">
      {themes.map((t) => (
        <li key={t.id} className="wt-item">
          <span className="wt-swatch" style={{ background: t.background, borderColor: t.border_color }} />
          <span className="wt-name">{t.name}</span>
          <span className="wt-meta">{t.font_family} · {t.padding}px pad · r{t.border_radius}</span>
        </li>
      ))}
    </ul>
  );
}

export function AppearanceSettings({ settings, onSave }: Props) {
  const initialThemeId = useMemo(() => {
    const name = settings.theme && typeof settings.theme.name === "string" ? settings.theme.name : null;
    return themePreset(name)?.id ?? "terminal";
  }, [settings]);

  const [selectedThemeId, setSelectedThemeId] = useState(initialThemeId);
  const [appWide, setAppWide] = useState(settings.theme_app_wide);
  const [cssDraft, setCssDraft] = useState(settings.custom_css ?? "");
  const [saving, setSaving] = useState(false);
  const [savedFlash, setSavedFlash] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const preset = themePreset(selectedThemeId) ?? THEME_PRESETS[0]!;
  const previewCss = useMemo(() => sanitizeCustomCss(cssDraft, ".appearance-preview"), [cssDraft]);
  const strippedHints = useMemo(
    () => STRIPPED_HINT.filter((h) => h.re.test(cssDraft)).map((h) => h.label),
    [cssDraft],
  );
  const draftRules = countRules(cssDraft);
  const appliedRules = countRules(previewCss);

  const handleSave = async () => {
    setSaving(true);
    setError(null);
    try {
      await onSave({
        theme: { name: preset.id, ...preset.css },
        theme_app_wide: appWide,
        custom_css: cssDraft.trim() ? cssDraft : null,
      });
      setSavedFlash(true);
      window.setTimeout(() => setSavedFlash(false), 3000);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to save");
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="appearance-settings">
      <div className="as-card">
        <h3 className="as-card-title">🎨 Theme</h3>
        <p className="as-card-desc">
          Your selected theme applies across the whole app by default. Uncheck
          the toggle below to keep it profile-only.
        </p>
        <div className="as-themes">
          {THEME_PRESETS.map((t) => (
            <button
              key={t.id}
              className={`as-theme${selectedThemeId === t.id ? " selected" : ""}`}
              onClick={() => setSelectedThemeId(t.id)}
              aria-pressed={selectedThemeId === t.id}
            >
              <span className="as-theme-swatch" style={{ background: t.swatch }} />
              <span className="as-theme-name">{t.name}</span>
              {selectedThemeId === t.id && <span className="as-theme-check">✓</span>}
            </button>
          ))}
        </div>

        <label className="as-checkbox">
          <input
            type="checkbox"
            checked={appWide}
            onChange={(e) => setAppWide(e.target.checked)}
          />
          Apply theme across the app
        </label>
        <p className="as-checkbox-hint">
          {appWide
            ? "Theme (and custom CSS) apply to the whole app — feed, vault, navigation."
            : "Theme applies only to your profile page; the rest of the app keeps the default Bytescape theme."}
        </p>
      </div>

      <div className="as-card">
        <h3 className="as-card-title">✍️ Custom CSS</h3>
        <p className="as-card-desc">
          Power-user styling, sanitized to a safe subset: allowlisted properties
          only (colors, fonts, spacing, borders, shadows, radius — no
          <code> position </code>, no external <code> url() </code>), selectors
          that target app or edit chrome are dropped, and it never applies to
          edit-mode chrome.
        </p>
        <textarea
          className="css-editor"
          value={cssDraft}
          onChange={(e) => setCssDraft(e.target.value)}
          placeholder={"/* your custom CSS */\n.profile-header {\n  background: #1a1a2e;\n}"}
          rows={9}
          spellCheck={false}
          aria-label="Custom CSS"
        />
        <div className="css-editor-meta">
          <span className={`css-count${draftRules !== appliedRules ? " warn" : ""}`}>
            {draftRules} rule{draftRules === 1 ? "" : "s"} · {appliedRules} applied
          </span>
          {strippedHints.length > 0 && (
            <span className="css-stripped">
              stripped: {strippedHints.join(", ")}
            </span>
          )}
        </div>
      </div>

      <div className="as-card">
        <h3 className="as-card-title">👁 Live preview</h3>
        <div className="appearance-preview" style={preset.vars}>
          {previewCss && <style>{previewCss}</style>}
          <div className="preview-post">
            <div className="preview-post-header profile-header">
              <span className="preview-avatar">🪪</span>
              <div className="preview-post-meta">
                <span className="preview-name">@you</span>
                <span className="preview-handle">bytescape.social/@you</span>
              </div>
            </div>
            <div className="preview-body">
              <span className="widget-title">📰 Posts</span>
              <p className="preview-text">
                This sample post previews your theme and custom CSS. Pick a
                preset or write CSS above — it updates here live.
              </p>
            </div>
            <div className="preview-footer">
              <span>♥ 12</span><span>↻ 3</span><span>💬 7</span>
            </div>
          </div>
        </div>
      </div>

      <div className="as-card">
        <h3 className="as-card-title">🧩 Per-widget themes</h3>
        <p className="as-card-desc">
          Stored in <code>users.widget_themes</code>. Configure per-widget color,
          font, padding, shadow, and radius from the ⚙ on each widget while
          editing your profile — changes persist with your layout.
        </p>
        <WidgetThemeList themes={settings.widget_themes} />
      </div>

      {error && <div className="as-error">⚠ {error}</div>}

      <div className="as-actions">
        <button className="as-save" onClick={() => void handleSave()} disabled={saving}>
          {saving ? "Saving…" : savedFlash ? "✓ Saved" : "> SAVE APPEARANCE"}
        </button>
      </div>
    </div>
  );
}

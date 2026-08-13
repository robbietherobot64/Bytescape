/**
 * SettingsScreen — the authenticated user's control panel (settings spec,
 * BYTES-54). Appearance (theme + app-wide toggle + sanitized custom CSS) is
 * live; Notifications / Privacy / Accessibility / Data land with their own
 * stories (FR-25, FR-26). Every setting writes to the app DB (AD-01b) —
 * zero PDS write paths.
 */
import { useCallback, useEffect, useState } from "react";
import type { UserSettings, AppearanceInput } from "../lib/settings-api";
import { fetchSettings, saveAppearance } from "../lib/settings-api";
import { AppearanceSettings } from "../components/settings/AppearanceSettings";
import { PrivacySafetySettings } from "../components/settings/PrivacySafetySettings";
import { TabBar } from "../components/feed/TabBar";
import { applyThemeClass, applyCustomCss, clearThemeClass, clearCustomCss } from "../lib/theme";
import { themePreset } from "../components/profile/widgetRegistry";
import { showToast } from "../components/shared/Toast";

type Section = "appearance" | "notifications" | "privacy" | "accessibility" | "data";

const SECTIONS: { id: Section; label: string; icon: string }[] = [
  { id: "appearance", label: "Appearance", icon: "🎨" },
  { id: "notifications", label: "Notifications", icon: "🔔" },
  { id: "privacy", label: "Privacy & Safety", icon: "🛡️" },
  { id: "accessibility", label: "Accessibility", icon: "♿" },
  { id: "data", label: "Data & Privacy", icon: "📦" },
];

function PlaceholderSection({ id }: { id: Section }) {
  const section = SECTIONS.find((s) => s.id === id)!;
  return (
    <div className="settings-placeholder">
      <div className="sp-icon">{section.icon}</div>
      <div className="sp-title">{section.label}</div>
      <div className="sp-desc">
        Ships in a follow-up story. Appearance and Privacy &amp; Safety (FR-26
        mute lists) are live.
      </div>
    </div>
  );
}

export function SettingsScreen() {
  const [settings, setSettings] = useState<UserSettings | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [active, setActive] = useState<Section>("appearance");

  const load = useCallback(() => {
    setLoading(true);
    setError(null);
    fetchSettings()
      .then((s) => {
        setSettings(s);
        // Reflect the saved app-wide appearance immediately.
        if (s.theme_app_wide) {
          const name = s.theme && typeof s.theme.name === "string" ? s.theme.name : null;
          applyThemeClass(themePreset(name)?.id ?? null);
          applyCustomCss(s.custom_css);
        } else {
          clearThemeClass();
          clearCustomCss();
        }
      })
      .catch((err) => setError(err instanceof Error ? err.message : "Failed to load settings"))
      .finally(() => setLoading(false));
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  const handleSaveAppearance = useCallback(
    async (input: AppearanceInput) => {
      const updated = await saveAppearance(input);
      setSettings(updated);
      // App-wide theme + custom CSS apply live; profile-only keeps the app default.
      if (updated.theme_app_wide) {
        const name = updated.theme && typeof updated.theme.name === "string" ? updated.theme.name : null;
        applyThemeClass(themePreset(name)?.id ?? null);
        applyCustomCss(updated.custom_css);
      } else {
        clearThemeClass();
        clearCustomCss();
      }
      showToast("Appearance saved");
      document.dispatchEvent(new CustomEvent("bytescape:profileUpdated"));
    },
    [],
  );

  if (loading) {
    return (
      <div className="settings-screen">
        <div className="settings-skeleton">
          <div className="skeleton settings-skel-nav" />
          <div className="skeleton settings-skel-content" />
        </div>
      </div>
    );
  }

  if (error || !settings) {
    return (
      <div className="settings-screen">
        <div className="feed-empty">
          <div className="fe-icon">⚠️</div>
          <div className="fe-title">Settings unavailable</div>
          <div className="fe-desc">{error ?? "Failed to load settings."}</div>
          <button className="fe-retry" onClick={load}>Retry</button>
        </div>
      </div>
    );
  }

  return (
    <>
      <TabBar activeTab="settings" onTabChange={() => {}} />
      <div className="settings-screen">
        <div className="settings-layout">
          <nav className="settings-nav" aria-label="Settings">
            {SECTIONS.map((s) => (
              <button
                key={s.id}
                className={`settings-nav-item${active === s.id ? " active" : ""}`}
                onClick={() => setActive(s.id)}
              >
                <span className="sn-icon">{s.icon}</span>
                <span className="sn-label">{s.label}</span>
              </button>
            ))}
          </nav>
          <main className="settings-content">
            {active === "appearance" ? (
              <AppearanceSettings settings={settings} onSave={handleSaveAppearance} />
            ) : active === "privacy" ? (
              <PrivacySafetySettings />
            ) : (
              <PlaceholderSection id={active} />
            )}
          </main>
        </div>
      </div>
    </>
  );
}

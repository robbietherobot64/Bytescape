/**
 * ProfileEditForm — identity edit modal (spec 4.5, REWORK from v1).
 * Full identity field set (display name, bio, avatar/header, location,
 * website, pronouns, relationship, birthday, occupation) + theme swatch
 * selector (Terminal / GeoCities 1999 / Windows XP Aero) with the
 * "Apply theme across the app" checkbox (round-3 decision, users.theme_app_wide).
 */
import { useState } from "react";
import type { Profile, ProfileEditInput } from "../../lib/profile-types";
import { THEME_PRESETS } from "./widgetRegistry";

interface Props {
  profile: Profile;
  onSave: (input: ProfileEditInput) => Promise<void>;
  onClose: () => void;
}

const RELATIONSHIP_OPTIONS = [
  "Single",
  "In a relationship",
  "Married",
  "It's complicated",
  "Open relationship",
  "Prefer not to say",
];

export function ProfileEditForm({ profile, onSave, onClose }: Props) {
  const fields = profile.custom_profile_fields ?? [];
  const occupation = fields.find((f) => f.key === "occupation")?.value ?? "";
  const relationship = fields.find((f) => f.key === "relationship")?.value ?? "";

  const [displayName, setDisplayName] = useState(profile.display_name ?? "");
  const [bio, setBio] = useState(profile.bio ?? "");
  const [avatarUrl, setAvatarUrl] = useState(profile.avatar_url ?? "");
  const [headerUrl, setHeaderUrl] = useState(profile.header_url ?? "");
  const [location, setLocation] = useState(profile.location ?? "");
  const [website, setWebsite] = useState(profile.website ?? "");
  const [pronouns, setPronouns] = useState(profile.pronouns ?? "");
  const [birthday, setBirthday] = useState(profile.birthday ?? "");
  const [occupationState, setOccupationState] = useState(occupation);
  const [relationshipState, setRelationshipState] = useState(relationship);
  const [themeId, setThemeId] = useState<string>(
    (profile.theme?.name as string) ?? "terminal",
  );
  const [themeAppWide, setThemeAppWide] = useState(profile.theme_app_wide);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleSubmit = async () => {
    setSaving(true);
    setError(null);
    const preset = THEME_PRESETS.find((t) => t.id === themeId);
    const input: ProfileEditInput = {
      display_name: displayName.trim() || null,
      bio: bio.trim() || null,
      avatar_url: avatarUrl.trim() || null,
      header_url: headerUrl.trim() || null,
      location: location.trim() || null,
      website: website.trim() || null,
      pronouns: pronouns.trim() || null,
      birthday: birthday.trim() || null,
      relationship: relationshipState || null,
      occupation: occupationState || null,
      theme: preset ? { name: preset.id, ...preset.css } : null,
      theme_app_wide: themeAppWide,
    };
    try {
      await onSave(input);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to save");
      setSaving(false);
    }
  };

  return (
    <div className="edit-form-overlay" onClick={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="edit-form" role="dialog" aria-label="Edit profile">
        <div className="ef-header">
          <span className="ef-title">✏️ Edit Profile</span>
          <button className="ef-close" onClick={onClose} aria-label="Close">✕</button>
        </div>

        <div className="ef-body">
          <div className="ef-field">
            <label htmlFor="ef-name">Display name</label>
            <input id="ef-name" value={displayName} onChange={(e) => setDisplayName(e.target.value)} />
          </div>
          <div className="ef-field">
            <label htmlFor="ef-bio">Bio</label>
            <textarea id="ef-bio" value={bio} onChange={(e) => setBio(e.target.value)} rows={3} />
          </div>
          <div className="ef-field">
            <label htmlFor="ef-avatar">Avatar URL</label>
            <input id="ef-avatar" value={avatarUrl} onChange={(e) => setAvatarUrl(e.target.value)} placeholder="https://…" />
          </div>
          <div className="ef-field">
            <label htmlFor="ef-header">Header URL</label>
            <input id="ef-header" value={headerUrl} onChange={(e) => setHeaderUrl(e.target.value)} placeholder="https://…" />
          </div>
          <div className="ef-row">
            <div className="ef-field">
              <label htmlFor="ef-location">Location</label>
              <input id="ef-location" value={location} onChange={(e) => setLocation(e.target.value)} />
            </div>
            <div className="ef-field">
              <label htmlFor="ef-website">Website</label>
              <input id="ef-website" value={website} onChange={(e) => setWebsite(e.target.value)} placeholder="https://…" />
            </div>
          </div>
          <div className="ef-row">
            <div className="ef-field">
              <label htmlFor="ef-pronouns">Pronouns</label>
              <input id="ef-pronouns" value={pronouns} onChange={(e) => setPronouns(e.target.value)} />
            </div>
            <div className="ef-field">
              <label htmlFor="ef-birthday">Birthday</label>
              <input id="ef-birthday" value={birthday} onChange={(e) => setBirthday(e.target.value)} placeholder="YYYY-MM-DD" />
            </div>
          </div>
          <div className="ef-row">
            <div className="ef-field">
              <label htmlFor="ef-occupation">Occupation</label>
              <input id="ef-occupation" value={occupationState} onChange={(e) => setOccupationState(e.target.value)} />
            </div>
            <div className="ef-field">
              <label htmlFor="ef-relationship">Relationship</label>
              <select id="ef-relationship" value={relationshipState} onChange={(e) => setRelationshipState(e.target.value)}>
                <option value="">—</option>
                {RELATIONSHIP_OPTIONS.map((o) => (
                  <option key={o} value={o}>{o}</option>
                ))}
              </select>
            </div>
          </div>

          <div className="ef-field">
            <label>Theme</label>
            <div className="ef-themes">
              {THEME_PRESETS.map((t) => (
                <button
                  key={t.id}
                  className={`ef-theme${themeId === t.id ? " selected" : ""}`}
                  onClick={() => setThemeId(t.id)}
                  aria-pressed={themeId === t.id}
                >
                  <span className="ef-theme-swatch" style={{ background: t.swatch }} />
                  <span className="ef-theme-name">{t.name}</span>
                </button>
              ))}
            </div>
            <label className="ef-checkbox">
              <input
                type="checkbox"
                checked={themeAppWide}
                onChange={(e) => setThemeAppWide(e.target.checked)}
              />
              Apply theme across the app
            </label>
          </div>

          {error && <div className="ef-error">⚠ {error}</div>}
        </div>

        <div className="ef-actions">
          <button className="ef-cancel" onClick={onClose}>Cancel</button>
          <button className="ef-save" onClick={handleSubmit} disabled={saving}>
            {saving ? "Saving..." : "Save"}
          </button>
        </div>
      </div>
    </div>
  );
}

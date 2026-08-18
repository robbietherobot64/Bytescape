import type { UpdateProfileRequest } from '../../utils/api';

interface Props {
  form: UpdateProfileRequest;
  onChange: (form: UpdateProfileRequest) => void;
  onSave: () => void;
  onCancel: () => void;
  saving: boolean;
}

const THEMES = [
  { id: 'terminal', label: 'Terminal', color: '#00ff41' },
  { id: '1999', label: '1999 GeoCities', color: '#ff00ff' },
  { id: 'xp', label: 'Windows XP Aero', color: '#0078d7' },
  { id: 'modern', label: 'Modern/Clean', color: '#4f46e5' },
];

const RELATIONSHIP_OPTIONS = [
  'Single',
  'Married',
  'Dating',
  'Engaged',
  "It's Complicated",
  'Prefer not to say',
];

export default function ProfileEditForm({ form, onChange, onSave, onCancel, saving }: Props) {
  const interests = form.interests ?? [];

  const addInterest = (value: string) => {
    const trimmed = value.trim();
    if (!trimmed) return;
    if (interests.includes(trimmed)) return;
    onChange({ ...form, interests: [...interests, trimmed] });
  };

  const removeInterest = (idx: number) => {
    onChange({ ...form, interests: interests.filter((_, i) => i !== idx) });
  };

  return (
    <div className="profile-edit-form">
      <h2 className="profile-edit-title">Edit Profile</h2>

      <div className="profile-edit-field">
        <label className="profile-edit-label">Display Name</label>
        <input
          className="profile-edit-input"
          value={form.display_name || ''}
          onChange={e => onChange({ ...form, display_name: e.target.value })}
          placeholder="Your name"
        />
      </div>

      <div className="profile-edit-field">
        <label className="profile-edit-label">Bio</label>
        <textarea
          className="profile-edit-textarea"
          value={form.bio || ''}
          onChange={e => onChange({ ...form, bio: e.target.value })}
          placeholder="Tell us about yourself"
          rows={4}
        />
      </div>

      <div className="profile-edit-field">
        <label className="profile-edit-label">Location</label>
        <input
          className="profile-edit-input"
          value={form.location ?? ''}
          onChange={e => onChange({ ...form, location: e.target.value || null })}
          placeholder="City, Country"
        />
      </div>

      <div className="profile-edit-field">
        <label className="profile-edit-label">Website</label>
        <input
          className="profile-edit-input"
          value={form.website ?? ''}
          onChange={e => onChange({ ...form, website: e.target.value || null })}
          placeholder="https://example.com"
        />
      </div>

      <div className="profile-edit-field">
        <label className="profile-edit-label">Pronouns</label>
        <input
          className="profile-edit-input"
          value={form.pronouns ?? ''}
          onChange={e => onChange({ ...form, pronouns: e.target.value || null })}
          placeholder="they/them"
        />
      </div>

      <div className="profile-edit-field">
        <label className="profile-edit-label">Relationship Status</label>
        <select
          className="profile-edit-input"
          value={form.relationship_status ?? ''}
          onChange={e => onChange({ ...form, relationship_status: e.target.value || null })}
        >
          <option value="">-- Select --</option>
          {RELATIONSHIP_OPTIONS.map(opt => (
            <option key={opt} value={opt}>{opt}</option>
          ))}
        </select>
      </div>

      <div className="profile-edit-field">
        <label className="profile-edit-label">Birthday</label>
        <input
          className="profile-edit-input"
          type="date"
          value={form.birthday ?? ''}
          onChange={e => onChange({ ...form, birthday: e.target.value || null })}
        />
      </div>

      <div className="profile-edit-field">
        <label className="profile-edit-label">Occupation</label>
        <input
          className="profile-edit-input"
          value={form.occupation ?? ''}
          onChange={e => onChange({ ...form, occupation: e.target.value || null })}
          placeholder="What do you do?"
        />
      </div>

      <div className="profile-edit-field">
        <label className="profile-edit-label">Interests</label>
        <div className="profile-interests-tags">
          {interests.map((interest, idx) => (
            <span key={idx} className="profile-interest-tag">
              {interest}
              <button type="button" className="profile-interest-remove" onClick={() => removeInterest(idx)}>×</button>
            </span>
          ))}
        </div>
        <input
          className="profile-edit-input"
          placeholder="Type and press Enter to add"
          onKeyDown={e => {
            if (e.key === 'Enter') {
              e.preventDefault();
              addInterest((e.target as HTMLInputElement).value);
              (e.target as HTMLInputElement).value = '';
            }
          }}
        />
      </div>

      <div className="profile-edit-field">
        <label className="profile-edit-label">Theme</label>
        <div className="profile-theme-selector">
          {THEMES.map(t => (
            <label
              key={t.id}
              className={`profile-theme-swatch ${form.theme === t.id ? 'selected' : ''}`}
              style={{ borderColor: t.color }}
            >
              <input
                type="radio"
                name="theme"
                value={t.id}
                checked={form.theme === t.id}
                onChange={() => onChange({ ...form, theme: t.id })}
              />
              <span className="profile-theme-swatch-color" style={{ backgroundColor: t.color }} />
              <span className="profile-theme-swatch-label">{t.label}</span>
            </label>
          ))}
        </div>
      </div>

      <div className="profile-edit-actions">
        <button className="profile-edit-btn-save" onClick={onSave} disabled={saving}>
          {saving ? 'Saving...' : 'Save Profile'}
        </button>
        <button className="profile-edit-btn-cancel" onClick={onCancel} disabled={saving}>
          Cancel
        </button>
      </div>
    </div>
  );
}

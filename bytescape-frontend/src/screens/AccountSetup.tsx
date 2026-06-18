import { useState, useEffect } from 'react';
import { profileApi } from '../utils/api';

export default function AccountSetup({ onComplete, onSkip }: { onComplete: (data: { displayName: string; bio: string; location: string; website: string; theme: string }) => void; onSkip?: () => void }) {
  const [displayName, setDisplayName] = useState('');
  const [bio, setBio] = useState('');
  const [location, setLocation] = useState('');
  const [website, setWebsite] = useState('');
  const [theme, setTheme] = useState('terminal');
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    const el = document.getElementById('setup-display-name');
    if (el) el.focus();
  }, []);

  const handleSubmit = async () => {
    setSaving(true);
    try {
      await profileApi.update({
        display_name: displayName.trim() || undefined,
        bio: bio.trim() || undefined,
        location: location.trim() || null,
        website: website.trim() || null,
        theme,
      });
    } catch (e) {
      console.error('Failed to save profile:', e);
    }
    setSaving(false);
    onComplete({ displayName: displayName.trim(), bio: bio.trim(), location: location.trim(), website: website.trim(), theme });
  };

  return (
    <div className="fullscreen">
      <div className="terminal-title">SETUP YOUR PROFILE</div>
      <p style={{ color: 'var(--text-muted)', fontSize: 13, marginBottom: 16, textAlign: 'center' }}>
        Personalize your profile — or skip and do it later from your settings.
      </p>
      <div className="form-group">
        <label>Display Name</label>
        <input id="setup-display-name" className="input-field" placeholder="Your Name" value={displayName} onChange={e => setDisplayName(e.target.value)} onKeyDown={e => e.key === 'Enter' && handleSubmit()} />

        <label>Bio</label>
        <textarea className="input-field" placeholder="Tell the world about yourself..." value={bio} onChange={e => setBio(e.target.value)} rows={3} style={{ resize: 'vertical' }} />

        <label>Location</label>
        <input className="input-field" placeholder="City, Country" value={location} onChange={e => setLocation(e.target.value)} onKeyDown={e => e.key === 'Enter' && handleSubmit()} />

        <label>Website</label>
        <input className="input-field" placeholder="https://yoursite.com" value={website} onChange={e => setWebsite(e.target.value)} onKeyDown={e => e.key === 'Enter' && handleSubmit()} />

        <label>Theme</label>
        <div style={{ display: 'flex', gap: 8, marginTop: 4, flexWrap: 'wrap' }}>
          {[
            { id: 'terminal', label: 'Terminal', color: '#00ff41' },
            { id: '1999', label: '1999', color: '#ff00ff' },
            { id: 'xp', label: 'Win XP', color: '#0078d7' },
          ].map(t => (
            <button key={t.id} className="btn" style={{ border: theme === t.id ? `2px solid ${t.color}` : '2px solid transparent', textTransform: 'capitalize', padding: '6px 14px', fontSize: 12 }} onClick={() => setTheme(t.id)}>
              {t.label}
            </button>
          ))}
        </div>

        <div style={{ display: 'flex', gap: 8, marginTop: 16 }}>
          <button className="btn btn-block" onClick={handleSubmit} disabled={saving}>
            {saving ? '> SAVING...' : '> CONTINUE'}
          </button>
          {onSkip && (
            <button className="btn-link" onClick={onSkip} style={{ whiteSpace: 'nowrap', alignSelf: 'center' }}>
              Skip for now
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
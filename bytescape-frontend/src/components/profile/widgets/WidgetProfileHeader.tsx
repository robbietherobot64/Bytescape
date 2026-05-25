import { useRef, type ChangeEvent } from 'react';
import type { ProfileData, Widget } from '../../../utils/api';

interface Props {
  widget: Widget;
  profile: ProfileData;
  editing: boolean;
  editForm?: Record<string, unknown>;
  onEditFormChange?: (form: Record<string, unknown>) => void;
}

function ageFromBirthday(birthday: string | null | undefined): number | null {
  if (!birthday) return null;
  const birth = new Date(birthday);
  if (isNaN(birth.getTime())) return null;
  const now = new Date();
  let age = now.getFullYear() - birth.getFullYear();
  const m = now.getMonth() - birth.getMonth();
  if (m < 0 || (m === 0 && now.getDate() < birth.getDate())) age--;
  return age;
}

function fmtBirthday(birthday: string | null | undefined): string {
  if (!birthday) return '';
  const d = new Date(birthday);
  if (isNaN(d.getTime())) return '';
  return d.toLocaleDateString('en-US', { month: 'long', day: 'numeric', year: 'numeric' });
}

export default function WidgetProfileHeader({ widget, profile, editing, editForm, onEditFormChange }: Props) {
  const avatarInputRef = useRef<HTMLInputElement>(null);
  const headerInputRef = useRef<HTMLInputElement>(null);

  const displayName = editing && editForm ? (editForm.display_name as string || '') : profile.display_name;
  const bio = editing && editForm ? (editForm.bio as string || '') : profile.bio;
  const avatarUrl = editing && editForm ? (editForm.avatar_url as string || profile.avatar_url || '') : profile.avatar_url || '';
  const headerUrl = editing && editForm ? (editForm.header_url as string || profile.header_url || '') : profile.header_url || '';
  const age = ageFromBirthday(profile.birthday);

  const handleAvatarUpload = async (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file || !onEditFormChange) return;
    try {
      const { profileApi } = await import('../../../utils/api');
      const data = await profileApi.uploadAvatar(file);
      onEditFormChange({ ...editForm, avatar_url: data.avatar_url });
    } catch {}
  };

  const handleHeaderUpload = async (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file || !onEditFormChange) return;
    try {
      const { profileApi } = await import('../../../utils/api');
      const data = await profileApi.uploadHeader(file);
      onEditFormChange({ ...editForm, header_url: data.header_url });
    } catch {}
  };

  return (
    <div className="widget-profile-header" style={{ position: 'relative', width: '100%', height: '100%', display: 'flex', flexDirection: 'column' }}>
      {/* Banner image fills the entire widget background */}
      <div
        className="profile-header-banner"
        style={{
          position: 'absolute', inset: 0, zIndex: 0,
          backgroundImage: `url(${headerUrl})`,
          backgroundSize: 'cover',
          backgroundPosition: 'center',
          backgroundColor: 'var(--bg-tertiary)',
        }}
      >
        {profile.is_own_profile && editing && (
          <div
            className="profile-banner-edit"
            onClick={() => headerInputRef.current?.click()}
            style={{
              position: 'absolute', inset: 0,
              display: 'flex', alignItems: 'center', justifyContent: 'center',
              background: 'rgba(0,0,0,0.5)', color: '#fff',
              fontFamily: 'var(--font-mono)', fontSize: '13px',
              cursor: 'pointer', opacity: 0, transition: 'opacity 0.15s',
            }}
            onMouseOver={e => (e.currentTarget.style.opacity = '1')}
            onMouseOut={e => (e.currentTarget.style.opacity = '0')}
          >
            Change header
          </div>
        )}
      </div>
      <input ref={headerInputRef} type="file" accept="image/*" style={{ display: 'none' }} onChange={handleHeaderUpload} />

      {/* Content overlaid on bottom of banner */}
      <div
        className="profile-header-content"
        style={{
          position: 'relative', zIndex: 1, marginTop: 'auto',
          padding: '60px 16px 16px',
          background: 'linear-gradient(to top, rgba(0,0,0,0.85) 0%, rgba(0,0,0,0.4) 60%, transparent 100%)',
          color: '#fff',
        }}
      >
        <div className="profile-header-main" style={{ display: 'flex', gap: '20px', alignItems: 'flex-start', marginBottom: '8px' }}>
          {/* Avatar */}
          <div
            className="profile-avatar"
            onClick={() => { if (profile.is_own_profile && editing) avatarInputRef.current?.click(); }}
            style={{ cursor: profile.is_own_profile && editing ? 'pointer' : 'default', width: '120px', height: '120px', flexShrink: 0 }}
          >
            {avatarUrl ? (
              <img src={avatarUrl} alt="" className="profile-avatar-img" />
            ) : (
              <span className="profile-avatar-fallback">{profile.username[0]?.toUpperCase() || '?'}</span>
            )}
            {profile.is_own_profile && editing && <div className="profile-avatar-edit-overlay">Edit</div>}
          </div>
          <input ref={avatarInputRef} type="file" accept="image/*" style={{ display: 'none' }} onChange={handleAvatarUpload} />

          {/* Name, handle, bio */}
          <div className="profile-header-info" style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', gap: '6px' }}>
            {editing && editForm ? (
              <input
                className="profile-edit-input profile-name-input"
                value={editForm.display_name as string || ''}
                onChange={e => onEditFormChange?.({ ...editForm, display_name: e.target.value })}
                placeholder="Display name"
                style={{ color: '#fff', background: 'rgba(0,0,0,0.4)' }}
              />
            ) : (
              <h1 className="profile-display-name" style={{ color: '#fff', textShadow: '0 1px 3px rgba(0,0,0,0.8)' }}>{displayName}</h1>
            )}
            <div className="profile-handle" style={{ color: 'rgba(255,255,255,0.7)' }}>@{profile.username}</div>

            {editing && editForm ? (
              <textarea
                className="profile-edit-textarea profile-bio-input"
                value={editForm.bio as string || ''}
                onChange={e => onEditFormChange?.({ ...editForm, bio: e.target.value })}
                placeholder="Bio"
                rows={3}
                style={{ color: '#fff', background: 'rgba(0,0,0,0.4)' }}
              />
            ) : (
              bio && <div className="profile-bio" style={{ color: 'rgba(255,255,255,0.9)', textShadow: '0 1px 3px rgba(0,0,0,0.8)' }}>{bio}</div>
            )}
          </div>
        </div>

        {/* Detail chips row */}
        {(!editing) && (
          <div className="profile-details" style={{ display: 'flex', flexWrap: 'wrap', gap: '8px', marginTop: '4px' }}>
            {profile.location && <span className="profile-chip" style={{ background: 'rgba(255,255,255,0.15)', border: '1px solid rgba(255,255,255,0.2)', color: '#fff' }}>📍 {profile.location}</span>}
            {profile.birthday && <span className="profile-chip" style={{ background: 'rgba(255,255,255,0.15)', border: '1px solid rgba(255,255,255,0.2)', color: '#fff' }}>🎂 {fmtBirthday(profile.birthday)}{age !== null ? ` (${age})` : ''}</span>}
            {profile.occupation && <span className="profile-chip" style={{ background: 'rgba(255,255,255,0.15)', border: '1px solid rgba(255,255,255,0.2)', color: '#fff' }}>💼 {profile.occupation}</span>}
            {profile.relationship_status && <span className="profile-chip" style={{ background: 'rgba(255,255,255,0.15)', border: '1px solid rgba(255,255,255,0.2)', color: '#fff' }}>❤️ {profile.relationship_status}</span>}
            {profile.pronouns && <span className="profile-chip" style={{ background: 'rgba(255,255,255,0.15)', border: '1px solid rgba(255,255,255,0.2)', color: '#fff' }}>🏷️ {profile.pronouns}</span>}
            {profile.website && <a className="profile-chip profile-chip-link" href={profile.website} target="_blank" rel="noopener noreferrer" style={{ background: 'rgba(255,255,255,0.15)', border: '1px solid rgba(255,255,255,0.2)', color: '#fff' }}>🔗 {profile.website.replace(/^https?:\/\//, '')}</a>}
            {profile.interests.length > 0 && <span className="profile-chip" style={{ background: 'rgba(255,255,255,0.15)', border: '1px solid rgba(255,255,255,0.2)', color: '#fff' }}>⭐ {profile.interests.join(', ')}</span>}
          </div>
        )}

        {/* Stats row */}
        <div className="profile-stats" style={{ display: 'flex', justifyContent: 'center', gap: '24px', padding: '10px 0', borderTop: '1px solid rgba(255,255,255,0.2)', borderBottom: '1px solid rgba(255,255,255,0.2)', marginBottom: '12px' }}>
          <span className="profile-stat" style={{ color: 'rgba(255,255,255,0.7)' }}><strong style={{ color: '#fff', fontFamily: 'var(--font-retro)', fontSize: '16px' }}>{profile.posts_count}</strong> posts</span>
          <span className="profile-stat" style={{ color: 'rgba(255,255,255,0.7)' }}><strong style={{ color: '#fff', fontFamily: 'var(--font-retro)', fontSize: '16px' }}>{profile.followers_count}</strong> followers</span>
          <span className="profile-stat" style={{ color: 'rgba(255,255,255,0.7)' }}><strong style={{ color: '#fff', fontFamily: 'var(--font-retro)', fontSize: '16px' }}>{profile.following_count}</strong> following</span>
        </div>
      </div>
    </div>
  );
}

import { useState, useEffect, useCallback } from 'react';
import {
  profileApi,
  type ProfileData,
  type UpdateProfileRequest,
  type Widget,
  type WidgetTheme,
} from '../utils/api';
import ProfileHeaderBar from '../components/profile/ProfileHeaderBar';
import ProfileFeed from '../components/profile/ProfileFeed';
import ProfileNav, { type NavItem } from '../components/profile/ProfileNav';
import InterestWidget from '../components/profile/InterestWidget';
import ProfileGrid from '../components/profile/ProfileGrid';
import ProfileToolbar from '../components/profile/ProfileToolbar';
import WidgetThemeEditor from '../components/profile/WidgetThemeEditor';
import type { WidgetType } from '../components/profile/widgetTypes';
import OnboardingTour from '../components/OnboardingTour';

interface Props {
  username?: string;
  onViewProfile?: (username: string) => void;
}

const DEFAULT_NAV_ITEMS: NavItem[] = [
  { id: 'profile', label: 'Profile', type: 'default', icon: '👤' },
  { id: 'followers', label: 'Followers', type: 'default', icon: '👥' },
  { id: 'following', label: 'Following', type: 'default', icon: '👤' },
];

const DEFAULT_WIDGET_THEME: WidgetTheme = {
  id: 'default',
  name: 'Default',
  background: 'var(--surface)',
  border_color: 'var(--border-color)',
  border_radius: '6px',
  text_color: 'var(--text-primary)',
  padding: '16px',
};

function BackButton() {
  return (
    <button
      className="profile-back-btn"
      onClick={() => window.dispatchEvent(new CustomEvent('bytescape:viewOwnProfile'))}
      style={{
        background: 'none',
        border: 'none',
        color: 'var(--accent)',
        cursor: 'pointer',
        fontFamily: 'var(--font-mono)',
        fontSize: 13,
        padding: '12px 0',
      }}
    >
      ← Back to my profile
    </button>
  );
}

function FollowButton({ profile, followLoading, handleFollow, isOwn, editMode }: {
  profile: ProfileData;
  followLoading: boolean;
  handleFollow: () => void;
  isOwn: boolean;
  editMode: boolean;
}) {
  if (isOwn || editMode) return null;
  return (
    <button
      className="btn"
      onClick={handleFollow}
      disabled={followLoading}
      style={{
        width: '100%',
        marginBottom: 12,
        background: profile.is_following ? 'transparent' : 'var(--accent)',
        color: profile.is_following ? 'var(--text-muted)' : '#000',
        border: profile.is_following ? '1px solid var(--border-color)' : 'none',
        fontWeight: 600,
        fontSize: 13,
        padding: '10px',
      }}
    >
      {followLoading ? '...' : profile.is_following ? 'Following' : 'Follow'}
    </button>
  );
}

function useBreakpoint() {
  const [bp, setBp] = useState<'desktop' | 'tablet' | 'mobile'>(() => {
    const w = window.innerWidth;
    if (w > 1200) return 'desktop';
    if (w > 900) return 'tablet';
    return 'mobile';
  });
  useEffect(() => {
    const onResize = () => {
      const w = window.innerWidth;
      if (w > 1200) setBp('desktop');
      else if (w > 900) setBp('tablet');
      else setBp('mobile');
    };
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, []);
  return bp;
}

export default function ProfileScreen({ username, onViewProfile }: Props) {
  const [profile, setProfile] = useState<ProfileData | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [activeNav, setActiveNav] = useState('profile');
  const [navItems, setNavItems] = useState<NavItem[]>(DEFAULT_NAV_ITEMS);
  const bp = useBreakpoint();

  // Widget editor state
  const [editMode, setEditMode] = useState(false);
  const [previewMode, setPreviewMode] = useState(false);
  const [layout, setLayout] = useState<Widget[]>([]);
  const [themes, setThemes] = useState<WidgetTheme[]>([]);
  const [editForm, setEditForm] = useState<Record<string, unknown>>({});
  const [saving, setSaving] = useState(false);
  const [savedLayout, setSavedLayout] = useState<Widget[]>([]);
  const [savedThemes, setSavedThemes] = useState<WidgetTheme[]>([]);
  const [themeEditorWidgetId, setThemeEditorWidgetId] = useState<string | null>(null);

  // Simple profile form state (for avatar/name/bio editing)
  const [showInfoForm, setShowInfoForm] = useState(false);
  const [infoForm, setInfoForm] = useState<UpdateProfileRequest>({});
  const [editSaving, setEditSaving] = useState(false);

  const [followLoading, setFollowLoading] = useState(false);
  const [hamburgerOpen, setHamburgerOpen] = useState(false);

  const loadProfile = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const data = username ? await profileApi.get(username) : await profileApi.me();
      setProfile(data);
      // Restore custom nav from localStorage
      const stored = localStorage.getItem('bytescape_nav_items');
      if (stored && !username) {
        try {
          const parsed = JSON.parse(stored);
          if (Array.isArray(parsed)) setNavItems(parsed);
        } catch {}
      }
    } catch (e: any) {
      setError(e.message || 'Failed to load profile');
    } finally {
      setLoading(false);
    }
  }, [username]);

  useEffect(() => {
    loadProfile();
    setEditMode(false);
    setPreviewMode(false);
    setShowInfoForm(false);
    setActiveNav('profile');
  }, [username]);

  const handleAddPage = (name: string, type: string) => {
    const newItem: NavItem = {
      id: `custom_${Date.now()}`,
      label: name,
      type: 'custom',
      icon: type === 'Blog' ? '📝' : type === 'Gallery' ? '🖼️' : '🔗',
    };
    const updated = [...navItems, newItem];
    setNavItems(updated);
    localStorage.setItem('bytescape_nav_items', JSON.stringify(updated));
  };

  const handleRemovePage = (id: string) => {
    const updated = navItems.filter(i => i.id !== id);
    setNavItems(updated);
    localStorage.setItem('bytescape_nav_items', JSON.stringify(updated));
    if (activeNav === id) setActiveNav('profile');
  };

  const handleFollow = async () => {
    if (!profile) return;
    setFollowLoading(true);
    try {
      if (profile.is_following) {
        await profileApi.unfollow(profile.username);
        setProfile(prev => prev ? { ...prev, is_following: false, followers_count: prev.followers_count - 1 } : null);
      } else {
        await profileApi.follow(profile.username);
        setProfile(prev => prev ? { ...prev, is_following: true, followers_count: prev.followers_count + 1 } : null);
      }
    } catch (e: any) {
      setError(e.message || 'Action failed');
    } finally {
      setFollowLoading(false);
    }
  };

  // ── Widget grid editing ──
  const handleEditProfile = () => {
    if (!profile) return;
    setEditMode(true);
    setPreviewMode(false);
    const currentLayout = profile.widget_layout || [];
    const currentThemes = profile.widget_themes || [];
    setLayout([...currentLayout]);
    setThemes([...currentThemes]);
    setSavedLayout([...currentLayout]);
    setSavedThemes([...currentThemes]);
    setThemeEditorWidgetId(null);
  };

  const handleSaveProfile = async () => {
    setSaving(true);
    try {
      const updated = await profileApi.update({
        widget_layout: layout,
        widget_themes: themes,
      });
      setProfile(updated);
      setSavedLayout([...layout]);
      setSavedThemes([...themes]);
      setEditMode(false);
      setPreviewMode(false);
      window.dispatchEvent(new Event('bytescape:refreshFeed'));
      window.dispatchEvent(new Event('bytescape:profileUpdated'));
    } catch (e: any) {
      setError(e.message || 'Save failed');
    } finally {
      setSaving(false);
    }
  };

  const handleCancelEdit = () => {
    setLayout([...savedLayout]);
    setThemes([...savedThemes]);
    setEditMode(false);
    setPreviewMode(false);
    setThemeEditorWidgetId(null);
  };

  const handleAddWidget = (type: WidgetType) => {
    const newWidget: Widget = {
      id: `widget_${Date.now()}_${Math.random().toString(36).slice(2, 7)}`,
      widget_type: type,
      x: 0,
      y: Infinity, // place at bottom
      w: 10,
      h: 6,
      data: {},
      theme_id: 'default',
    };
    setLayout(prev => [...prev, newWidget]);
  };

  const handleDeleteWidget = (widgetId: string) => {
    setLayout(prev => prev.filter(w => w.id !== widgetId));
  };

  const handleResetLayout = () => {
    setLayout([...savedLayout]);
    setThemes([...savedThemes]);
  };

  const handlePreview = () => {
    setPreviewMode(prev => !prev);
  };

  const handleWidgetDataChange = (widgetId: string, data: Record<string, unknown>) => {
    setLayout(prev => prev.map(w => w.id === widgetId ? { ...w, data: { ...w.data, ...data } } : w));
  };

  const handleLayoutChange = (newLayout: Widget[]) => {
    setLayout(newLayout);
  };

  // ── Simple info editing (avatar/name/bio) ──
  const handleOpenInfoForm = () => {
    if (!profile) return;
    setShowInfoForm(true);
    setInfoForm({
      display_name: profile.display_name,
      bio: profile.bio,
      avatar_url: profile.avatar_url || undefined,
      header_url: profile.header_url || undefined,
      location: profile.location,
      website: profile.website,
      pronouns: profile.pronouns,
      relationship_status: profile.relationship_status,
      birthday: profile.birthday,
      occupation: profile.occupation,
      interests: profile.interests,
      custom_profile_fields: profile.custom_profile_fields,
    });
  };

  const handleSaveInfo = async () => {
    setEditSaving(true);
    try {
      const updated = await profileApi.update(infoForm);
      setProfile(updated);
      setShowInfoForm(false);
      setInfoForm({});
      if (updated.interests) {
        localStorage.setItem('bytescape_interests', JSON.stringify(updated.interests));
      }
      window.dispatchEvent(new Event('bytescape:refreshFeed'));
      window.dispatchEvent(new Event('bytescape:profileUpdated'));
    } catch (e: any) {
      setError(e.message || 'Save failed');
    } finally {
      setEditSaving(false);
    }
  };

  const handleCancelInfo = () => {
    setShowInfoForm(false);
    setInfoForm({});
  };

  const handleTourComplete = () => {};

  // Listen for tour events
  useEffect(() => {
    const handleEditProfileEvent = () => handleEditProfile();
    window.addEventListener('bytescape:editProfile', handleEditProfileEvent);
    return () => window.removeEventListener('bytescape:editProfile', handleEditProfileEvent);
  }, [profile]);

  if (loading) return <div className="profile-screen"><div className="profile-loading">Loading...</div></div>;
  if (error) return <div className="profile-screen"><div className="profile-error">{error}</div></div>;
  if (!profile) return <div className="profile-screen"><div className="profile-error">Profile not found</div></div>;

  const isOwn = profile.is_own_profile;
  const isMobile = bp === 'mobile';
  const isTablet = bp === 'tablet';

  // Main content area — edit mode vs view mode
  const renderCenter = () => {
    if (editMode) {
      return (
        <>
          <ProfileToolbar
            isOwn={isOwn}
            editMode={editMode}
            previewMode={previewMode}
            saving={saving}
            onEdit={() => {}}
            onPreview={handlePreview}
            onSave={handleSaveProfile}
            onCancel={handleCancelEdit}
            onAddWidget={handleAddWidget}
            onResetLayout={handleResetLayout}
          />
          <ProfileGrid
            widgets={layout}
            themes={themes}
            profile={profile}
            editing={!previewMode}
            onViewProfile={onViewProfile}
            onDeleteWidget={handleDeleteWidget}
            onOpenThemeEditor={(widgetId) => setThemeEditorWidgetId(widgetId)}
            onWidgetDataChange={handleWidgetDataChange}
            editForm={editForm}
            onEditFormChange={setEditForm}
            onLayoutChange={handleLayoutChange}
          />
          {themeEditorWidgetId && (() => {
            const widget = layout.find(w => w.id === themeEditorWidgetId);
            if (!widget) return null;
            const widgetTheme = themes.find(t => t.id === widget.theme_id);
            return (
              <WidgetThemeEditor
                widget={widget}
                theme={widgetTheme || DEFAULT_WIDGET_THEME}
                themes={themes}
                onSave={(newTheme) => {
                  setThemes(prev => {
                    const idx = prev.findIndex(t => t.id === newTheme.id);
                    if (idx >= 0) {
                      const updated = [...prev];
                      updated[idx] = newTheme;
                      return updated;
                    }
                    return [...prev, newTheme];
                  });
                  setLayout(prev => prev.map(w =>
                    w.id === widget.id ? { ...w, theme_id: newTheme.id } : w
                  ));
                  setThemeEditorWidgetId(null);
                }}
                onClose={() => setThemeEditorWidgetId(null)}
              />
            );
          })()}
        </>
      );
    }

    // View mode
    return (
      <>
        <ProfileHeaderBar profile={profile} isOwnProfile={isOwn} onEditProfile={handleOpenInfoForm} />

        {showInfoForm && isOwn && (
          <div style={{
            background: 'var(--surface)',
            border: '1px solid var(--border-color)',
            borderRadius: 6,
            padding: 16,
            marginBottom: 12,
          }}>
            <h3 style={{ fontFamily: 'var(--font-retro)', fontSize: 15, color: 'var(--accent)', marginBottom: 12 }}>
              ✏️ Edit Profile Info
            </h3>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
              <div>
                <label className="profile-edit-label">Display Name</label>
                <input className="profile-edit-input" value={(infoForm.display_name as string) || ''} onChange={e => setInfoForm(prev => ({ ...prev, display_name: e.target.value }))} />
              </div>
              <div>
                <label className="profile-edit-label">Bio</label>
                <textarea className="profile-edit-input" rows={3} value={(infoForm.bio as string) || ''} onChange={e => setInfoForm(prev => ({ ...prev, bio: e.target.value }))} />
              </div>
              <div>
                <label className="profile-edit-label">Avatar URL</label>
                <input className="profile-edit-input" value={(infoForm.avatar_url as string) || ''} onChange={e => setInfoForm(prev => ({ ...prev, avatar_url: e.target.value }))} />
              </div>
              <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
                <button className="btn" onClick={handleCancelInfo} style={{ fontSize: 12 }}>Cancel</button>
                <button className="btn" onClick={handleSaveInfo} disabled={editSaving} style={{ background: 'var(--accent)', color: '#000', border: 'none', fontWeight: 600, fontSize: 12 }}>
                  {editSaving ? 'Saving...' : '💾 Save'}
                </button>
              </div>
            </div>
          </div>
        )}

        {activeNav === 'profile' ? (
          <ProfileFeed username={profile.username} isOwnProfile={isOwn} />
        ) : activeNav === 'followers' ? (
          <div style={{
            background: 'var(--surface)',
            border: '1px solid var(--border-color)',
            borderRadius: 6,
            padding: 16,
            color: 'var(--text-muted)',
            fontSize: 13,
            textAlign: 'center',
          }}>
            Followers grid — coming soon
          </div>
        ) : activeNav === 'following' ? (
          <div style={{
            background: 'var(--surface)',
            border: '1px solid var(--border-color)',
            borderRadius: 6,
            padding: 16,
            color: 'var(--text-muted)',
            fontSize: 13,
            textAlign: 'center',
          }}>
            Following grid — coming soon
          </div>
        ) : (
          <div
            style={{
              background: 'var(--surface)',
              border: '1px solid var(--border-color)',
              borderRadius: 6,
              padding: 40,
              textAlign: 'center',
            }}
          >
            <div style={{ fontFamily: 'var(--font-retro)', fontSize: 18, color: 'var(--text-primary)', marginBottom: 8 }}>
              {(navItems.find(i => i.id === activeNav) || navItems[0]).icon} {(navItems.find(i => i.id === activeNav) || navItems[0]).label}
            </div>
            <p style={{ color: 'var(--text-muted)', fontSize: 13 }}>
              This page type is coming soon.
            </p>
          </div>
        )}
      </>
    );
  };

  // Mobile layout
  if (isMobile) {
    return (
      <div className="profile-screen" style={{ padding: '0 12px 24px' }}>
        {isOwn && !username && <OnboardingTour onComplete={handleTourComplete} />}

        {username && <BackButton />}

        {/* Hamburger nav */}
        <div style={{ position: 'relative', marginBottom: 12 }}>
          <button
            onClick={() => setHamburgerOpen(prev => !prev)}
            style={{
              background: 'var(--surface)',
              border: '1px solid var(--border-color)',
              borderRadius: 4,
              color: 'var(--text-secondary)',
              padding: '8px 12px',
              width: '100%',
              cursor: 'pointer',
              fontFamily: 'var(--font-mono)',
              fontSize: 13,
              textAlign: 'left',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
            }}
          >
            <span>☰ Navigation</span>
            <span style={{ fontSize: 10 }}>{hamburgerOpen ? '▲' : '▼'}</span>
          </button>
          {hamburgerOpen && (
            <div style={{
              position: 'absolute',
              top: '100%',
              left: 0,
              right: 0,
              zIndex: 40,
              background: 'var(--bg-secondary, #1a1a2e)',
              border: '1px solid var(--border-color)',
              borderRadius: 4,
              marginTop: 4,
              boxShadow: '0 4px 12px rgba(0,0,0,0.3)',
            }}>
              {navItems.map(item => (
                <button
                  key={item.id}
                  onClick={() => { setActiveNav(item.id); setHamburgerOpen(false); }}
                  style={{
                    display: 'block',
                    width: '100%',
                    padding: '10px 14px',
                    background: activeNav === item.id ? 'rgba(0, 255, 65, 0.06)' : 'none',
                    border: 'none',
                    borderBottom: '1px solid var(--border-color)',
                    color: activeNav === item.id ? 'var(--accent)' : 'var(--text-secondary)',
                    textAlign: 'left',
                    cursor: 'pointer',
                    fontFamily: 'var(--font-retro)',
                    fontSize: 15,
                  }}
                >
                  {item.icon && <span style={{ marginRight: 6 }}>{item.icon}</span>}
                  {item.label}
                </button>
              ))}
            </div>
          )}
        </div>

        {/* Follow button for other profiles */}
        <FollowButton profile={profile} followLoading={followLoading} handleFollow={handleFollow} isOwn={isOwn} editMode={editMode} />

        {/* Center content */}
        {renderCenter()}

        {/* Interests widget at bottom */}
        {!editMode && (
          <div style={{ marginTop: 16 }}>
            <InterestWidget interests={profile.interests} isOwnProfile={isOwn} />
          </div>
        )}
      </div>
    );
  }

  // Tablet layout — 2 columns
  if (isTablet) {
    return (
      <div className="profile-screen" style={{ padding: '0 16px 24px' }}>
        {isOwn && !username && <OnboardingTour onComplete={handleTourComplete} />}

        {username && <BackButton />}

        {/* Top nav bar for tablet */}
        <div style={{
          display: 'flex',
          gap: 4,
          marginBottom: 16,
          overflowX: 'auto',
          paddingBottom: 4,
        }}>
          {navItems.map(item => (
            <button
              key={item.id}
              onClick={() => setActiveNav(item.id)}
              style={{
                padding: '6px 12px',
                background: activeNav === item.id ? 'rgba(0, 255, 65, 0.08)' : 'var(--surface)',
                border: `1px solid ${activeNav === item.id ? 'var(--accent)' : 'var(--border-color)'}`,
                borderRadius: 4,
                color: activeNav === item.id ? 'var(--accent)' : 'var(--text-muted)',
                cursor: 'pointer',
                fontFamily: 'var(--font-retro)',
                fontSize: 14,
                whiteSpace: 'nowrap',
              }}
            >
              {item.icon && <span style={{ marginRight: 4 }}>{item.icon}</span>}
              {item.label}
            </button>
          ))}
        </div>

        {/* Follow button */}
        <FollowButton profile={profile} followLoading={followLoading} handleFollow={handleFollow} isOwn={isOwn} editMode={editMode} />

        {/* Two columns: center + right */}
        <div style={{ display: 'flex', gap: 16 }}>
          <div style={{ flex: '0 0 60%', minWidth: 0 }}>
            {renderCenter()}
          </div>
          <div style={{ flex: '0 0 calc(40% - 16px)', minWidth: 0 }}>
            {!editMode && (
              <InterestWidget interests={profile.interests} isOwnProfile={isOwn} />
            )}
          </div>
        </div>
      </div>
    );
  }

  // Desktop — 3 columns
  return (
    <div className="profile-screen" style={{ padding: '0 20px 24px', minHeight: 'calc(100vh - 50px)' }}>
      {isOwn && !username && <OnboardingTour onComplete={handleTourComplete} />}

      {username && <BackButton />}

      <div style={{ display: 'flex', gap: 16, alignItems: 'stretch', minHeight: 'calc(100vh - 50px)' }}>
        {/* Left column — Nav */}
        <div style={{ flex: '0 0 25%', minWidth: 0, position: 'sticky', top: 50, height: 'calc(100vh - 50px)', overflowY: 'auto' }}>
          <ProfileNav
            items={navItems}
            activeItem={activeNav}
            onSelect={setActiveNav}
            onAddPage={handleAddPage}
            onRemovePage={handleRemovePage}
            isOwnProfile={isOwn}
          />

          {/* Follow button for other profiles */}
          <FollowButton profile={profile} followLoading={followLoading} handleFollow={handleFollow} isOwn={isOwn} editMode={editMode} />
        </div>

        {/* Center column — Header + Feed or Widget Grid Editor */}
        <div style={{ flex: '1 1 50%', minWidth: 0, minHeight: '100%' }}>
          {renderCenter()}
        </div>

        {/* Right column — Interests */}
        <div style={{ flex: '0 0 25%', minWidth: 0, position: 'sticky', top: 50, height: 'calc(100vh - 50px)', overflowY: 'auto' }}>
          {!editMode && (
            <InterestWidget interests={profile.interests} isOwnProfile={isOwn} />
          )}
        </div>
      </div>
    </div>
  );
}

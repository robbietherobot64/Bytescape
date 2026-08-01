import { useState, useEffect, useCallback } from 'react';
import {
  profileApi,
  type ProfileData,
  type Widget,
  type WidgetTheme,
  type UpdateProfileRequest,
} from '../utils/api';
import ProfileGrid from '../components/profile/ProfileGrid';
import MobileProfileRender from '../components/profile/MobileProfileRender';
import ProfileToolbar from '../components/profile/ProfileToolbar';
import WidgetThemeEditor from '../components/profile/WidgetThemeEditor';
import OnboardingTour from '../components/OnboardingTour';
import type { WidgetType } from '../components/profile/widgetTypes';

interface Props {
  username?: string;
  onViewProfile?: (username: string) => void;
}

const DEFAULT_LAYOUT: Widget[] = [
  { id: 'header', widget_type: 'profile_header', x: 3, y: 0, w: 8, h: 15, data: {}, theme_id: 'default' },
  { id: 'friends', widget_type: 'friends', x: 0, y: 0, w: 3, h: 40, data: {}, theme_id: 'default' },
  { id: 'following', widget_type: 'following', x: 11, y: 0, w: 3, h: 40, data: {}, theme_id: 'default' },
  { id: 'navigation', widget_type: 'navigation', x: 3, y: 15, w: 8, h: 60, data: {}, theme_id: 'default' },
];

const DEFAULT_THEMES: WidgetTheme[] = [
  { id: 'default', name: 'Default', border_radius: '4px', padding: '16px' },
  { id: 'terminal', name: 'Terminal', background: '#111', border_color: '#1a4a1a', text_color: '#00ff41', font_family: 'var(--font-mono)', border_radius: '0px' },
  { id: 'geocities', name: '1999', background: '#000033', border_color: '#ff00ff', text_color: '#ffffff', font_family: "'Comic Sans MS', 'Chalkboard SE', sans-serif", border_radius: '0px', shadow: '0 0 12px #ff00ff' },
  { id: 'aero', name: 'Aero', background: 'rgba(255,255,255,0.15)', border_color: 'rgba(255,255,255,0.3)', text_color: '#333', border_radius: '8px', shadow: '0 4px 12px rgba(0,0,0,0.1)' },
];

function useMobile() {
  const [isMobile, setIsMobile] = useState(window.innerWidth <= 900);
  useEffect(() => {
    const onResize = () => setIsMobile(window.innerWidth <= 900);
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, []);
  return isMobile;
}

export default function ProfileScreen({ username, onViewProfile }: Props) {
  const [profile, setProfile] = useState<ProfileData | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const [editMode, setEditMode] = useState(false);
  const [previewMode, setPreviewMode] = useState(false);
  const [layout, setLayout] = useState<Widget[]>([]);
  const [themes, setThemes] = useState<WidgetTheme[]>(DEFAULT_THEMES);
  const [editForm, setEditForm] = useState<Record<string, unknown>>({});
  const [saving, setSaving] = useState(false);
  const [followLoading, setFollowLoading] = useState(false);
  const [savedLayout, setSavedLayout] = useState<Widget[]>([]);
  const [savedThemes, setSavedThemes] = useState<WidgetTheme[]>(DEFAULT_THEMES);
  const [themeEditorWidgetId, setThemeEditorWidgetId] = useState<string | null>(null);
  const isMobile = useMobile();

  const loadProfile = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const data = username ? await profileApi.get(username) : await profileApi.me();
      setProfile(data);
      const wl = data.widget_layout && data.widget_layout.length > 0 ? data.widget_layout : DEFAULT_LAYOUT;
      const wt = data.widget_themes && data.widget_themes.length > 0 ? data.widget_themes : DEFAULT_THEMES;
      setLayout(wl);
      setThemes(wt);
      setSavedLayout(wl);
      setSavedThemes(wt);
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
    setEditForm({});
  }, [username]);

  useEffect(() => {
    if (isMobile) {
      setEditMode(false);
      setPreviewMode(false);
    }
  }, [isMobile]);

  const handleEdit = () => {
    setEditMode(true);
    setPreviewMode(false);
    if (profile) {
      setEditForm({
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
    }
  };

  const handlePreview = () => {
    setPreviewMode(!previewMode);
  };

  const handleSave = async () => {
    if (!profile) return;
    setSaving(true);
    try {
      const body: Record<string, unknown> = {
        widget_layout: layout,
        widget_themes: themes,
      };
      const profileKeys: (keyof UpdateProfileRequest)[] = [
        'display_name', 'bio', 'avatar_url', 'header_url',
        'location', 'website', 'pronouns', 'relationship_status',
        'birthday', 'occupation', 'interests',
        'custom_profile_fields',
      ];
      let hasProfileChanges = false;
      for (const key of profileKeys) {
        if (editForm[key] !== undefined) {
          (body as any)[key] = editForm[key];
          hasProfileChanges = true;
        }
      }

      const updated = await profileApi.update(body as any);
      setProfile(updated);
      setSavedLayout(layout);
      setSavedThemes(themes);
      setEditMode(false);
      setPreviewMode(false);
      // Sync interests to localStorage cache so the feed picks them up
      if (updated.interests) {
        localStorage.setItem('bytescape_interests', JSON.stringify(updated.interests));
      }
      window.dispatchEvent(new Event('bytescape:refreshFeed'));
      window.dispatchEvent(new Event('bytescape:profileUpdated'));
    } catch (e: any) {
      setError(e.message || 'Save failed');
    } finally {
      setSaving(false);
    }
  };

  const handleCancel = () => {
    setLayout(savedLayout);
    setThemes(savedThemes);
    setEditMode(false);
    setPreviewMode(false);
    setEditForm({});
  };

  const handleResetLayout = () => {
    setLayout(DEFAULT_LAYOUT.map(w => ({ ...w })));
    setThemes(DEFAULT_THEMES.map(t => ({ ...t })));
  };

  function findNextAvailableY(widgets: Widget[]): number {
    if (widgets.length === 0) return 0;
    let maxBottom = 0;
    for (const w of widgets) {
      const bottom = w.y + w.h;
      if (bottom > maxBottom) maxBottom = bottom;
    }
    return maxBottom;
  }

  const handleAddWidget = (type: WidgetType) => {
    const nextY = findNextAvailableY(layout);
    const newWidget: Widget = {
      id: `${type}_${Date.now()}`,
      widget_type: type,
      x: 0,
      y: nextY,
      w: 4,
      h: 15,
      data: {},
      theme_id: 'default',
    };
    setLayout(prev => [...prev, newWidget]);
  };

  const handleDeleteWidget = (id: string) => {
    setLayout(prev => prev.filter(w => w.id !== id));
  };

  const handleLayoutChange = (newLayout: Widget[]) => {
    setLayout(newLayout);
  };

  const handleWidgetDataChange = (widgetId: string, data: Record<string, unknown>) => {
    setLayout(prev => prev.map(w => w.id === widgetId ? { ...w, data } : w));
  };

  const handleOpenThemeEditor = (widgetId: string) => {
    setThemeEditorWidgetId(widgetId);
  };

  const handleThemeSave = (newTheme: WidgetTheme) => {
    setThemes(prev => {
      const existing = prev.findIndex(t => t.id === newTheme.id);
      if (existing >= 0) {
        const updated = [...prev];
        updated[existing] = newTheme;
        return updated;
      }
      return [...prev, newTheme];
    });
    if (themeEditorWidgetId) {
      setLayout(prev => prev.map(w => w.id === themeEditorWidgetId ? { ...w, theme_id: newTheme.id } : w));
    }
    setThemeEditorWidgetId(null);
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

  const handleImport = () => {
    window.dispatchEvent(new CustomEvent('bytescape:openImport'));
  };

  const handleTourComplete = () => {
    // Tour completed — no action needed, user is on profile page
  };

  // Listen for tour events
  useEffect(() => {
    const handleEditProfile = () => {
      handleEdit();
    };
    const handleOpenImport = () => {
      // Import modal is handled by ImportStep component in OnboardingTour
    };
    window.addEventListener('bytescape:editProfile', handleEditProfile);
    window.addEventListener('bytescape:openImport', handleOpenImport);
    return () => {
      window.removeEventListener('bytescape:editProfile', handleEditProfile);
      window.removeEventListener('bytescape:openImport', handleOpenImport);
    };
  }, [profile]);

  if (loading) return <div className="profile-screen"><div className="profile-loading">Loading...</div></div>;
  if (error) return <div className="profile-screen"><div className="profile-error">{error}</div></div>;
  if (!profile) return <div className="profile-screen"><div className="profile-error">Profile not found</div></div>;

  const isOwn = profile.is_own_profile;
  const isEditing = editMode && !previewMode;

  return (
    <div className="profile-screen profile-screen-widgets">
      {/* Onboarding tour — only for own profile, first visit */}
      {isOwn && !username && <OnboardingTour onComplete={handleTourComplete} />}

      {username && (
        <button className="profile-back-btn" onClick={() => window.dispatchEvent(new CustomEvent('bytescape:viewOwnProfile'))}>
          Back to my profile
        </button>
      )}

      {!isMobile && (
        <div data-tour="edit-profile">
          <ProfileToolbar
            isOwn={isOwn}
            editMode={editMode}
            previewMode={previewMode}
            saving={saving}
            onEdit={handleEdit}
            onPreview={handlePreview}
            onSave={handleSave}
            onCancel={handleCancel}
            onAddWidget={handleAddWidget}
            onResetLayout={handleResetLayout}
          />
        </div>
      )}

      {!isOwn && !editMode && (
        <div className="profile-actions" style={{ padding: '8px 16px' }}>
          <button className="profile-follow-btn" onClick={handleFollow} disabled={followLoading}>
            {followLoading ? '...' : profile.is_following ? 'Following' : 'Follow'}
          </button>
        </div>
      )}

      {/* Interests section — visible for own profile, targets tour step 1 */}
      {isOwn && !editMode && (
        <div data-tour="interests" style={{ padding: '8px 16px' }}>
          <div
            style={{
              border: '1px solid var(--border-color)',
              borderRadius: 6,
              padding: '10px 14px',
              background: 'var(--surface-secondary)',
            }}
          >
            <div style={{ fontFamily: 'var(--font-retro)', fontSize: 14, color: 'var(--text-primary)', marginBottom: 6 }}>
              ⭐ Interests
            </div>
            <p style={{ color: 'var(--text-muted)', fontSize: 12, margin: 0, lineHeight: 1.4 }}>
              Select interests to automatically update your feeds and hashtag subscriptions.
            </p>
            <button
              className="btn"
              onClick={() => window.dispatchEvent(new Event('bytescape:openInterests'))}
              style={{
                marginTop: 8,
                background: 'transparent',
                border: '1px solid var(--accent)',
                color: 'var(--accent)',
                fontSize: 12,
                padding: '6px 12px',
              }}
            >
              Pick interests
            </button>
          </div>
        </div>
      )}

      {/* Import button — visible for own profile, targets tour step 2 */}
      {isOwn && !editMode && (
        <div data-tour="import" style={{ padding: '8px 16px' }}>
          <button
            className="btn"
            onClick={handleImport}
            style={{
              background: 'transparent',
              border: '1px solid var(--border-color)',
              color: 'var(--text-muted)',
              fontSize: 13,
              padding: '8px 14px',
              width: '100%',
              textAlign: 'left',
            }}
          >
            📦 Import archive
          </button>
        </div>
      )}

      {isMobile ? (
        <MobileProfileRender
          widgets={layout}
          themes={themes}
          profile={profile}
          isOwn={isOwn}
          isFollowing={profile.is_following}
          onViewProfile={onViewProfile}
          onWidgetDataChange={handleWidgetDataChange}
          editForm={editForm}
          onEditFormChange={setEditForm}
        />
      ) : (
        <ProfileGrid
          widgets={layout}
          themes={themes}
          profile={profile}
          editing={isEditing}
          onViewProfile={onViewProfile}
          onDeleteWidget={handleDeleteWidget}
          onOpenThemeEditor={handleOpenThemeEditor}
          onLayoutChange={handleLayoutChange}
          onWidgetDataChange={handleWidgetDataChange}
          editForm={editForm}
          onEditFormChange={setEditForm}
        />
      )}

      {themeEditorWidgetId && (
        <WidgetThemeEditor
          widget={layout.find(w => w.id === themeEditorWidgetId)!}
          theme={themes.find(t => t.id === layout.find(w => w.id === themeEditorWidgetId)?.theme_id)}
          themes={themes}
          onSave={handleThemeSave}
          onClose={() => setThemeEditorWidgetId(null)}
        />
      )}
    </div>
  );
}

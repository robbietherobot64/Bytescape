import { useState, useEffect, useCallback } from 'react';
import {
  profileApi,
  type ProfileData,
  type UpdateProfileRequest,
} from '../utils/api';
import ProfileHeaderBar from '../components/profile/ProfileHeaderBar';
import ProfileFeed from '../components/profile/ProfileFeed';
import ProfileNav from '../components/profile/ProfileNav';
import InterestWidget from '../components/profile/InterestWidget';
import ProfileEditForm from '../components/profile/ProfileEditForm';
import OnboardingTour from '../components/OnboardingTour';

interface Props {
  username?: string;
  onViewProfile?: (username: string) => void;
}

interface NavItem {
  id: string;
  label: string;
  type: 'default' | 'custom';
  icon?: string;
}

const DEFAULT_NAV_ITEMS: NavItem[] = [
  { id: 'profile', label: 'Profile', type: 'default', icon: '👤' },
  { id: 'followers', label: 'Followers', type: 'default', icon: '👥' },
  { id: 'following', label: 'Following', type: 'default', icon: '👤' },
];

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
  const [editMode, setEditMode] = useState(false);
  const [editForm, setEditForm] = useState<UpdateProfileRequest>({});
  const [editSaving, setEditSaving] = useState(false);
  const [followLoading, setFollowLoading] = useState(false);
  const [hamburgerOpen, setHamburgerOpen] = useState(false);
  const bp = useBreakpoint();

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

  const handleEditProfile = () => {
    setEditMode(true);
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

  const handleSaveProfile = async () => {
    setEditSaving(true);
    try {
      const updated = await profileApi.update(editForm);
      setProfile(updated);
      setEditMode(false);
      setEditForm({});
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

  const handleCancelEdit = () => {
    setEditMode(false);
    setEditForm({});
  };

  const handleTourComplete = () => {};

  // Listen for tour events
  useEffect(() => {
    const handleEditProfileEvent = () => setEditMode(true);
    window.addEventListener('bytescape:editProfile', handleEditProfileEvent);
    return () => window.removeEventListener('bytescape:editProfile', handleEditProfileEvent);
  }, []);

  if (loading) return <div className="profile-screen"><div className="profile-loading">Loading...</div></div>;
  if (error) return <div className="profile-screen"><div className="profile-error">{error}</div></div>;
  if (!profile) return <div className="profile-screen"><div className="profile-error">Profile not found</div></div>;

  const isOwn = profile.is_own_profile;
  const isMobile = bp === 'mobile';
  const isTablet = bp === 'tablet';

  // Render custom page placeholder
  const renderCustomPage = (item: NavItem) => (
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
        {item.icon} {item.label}
      </div>
      <p style={{ color: 'var(--text-muted)', fontSize: 13 }}>
        This page type is coming soon.
      </p>
    </div>
  );

  // Main content area
  const renderCenter = () => (
    <>
      <ProfileHeaderBar profile={profile} isOwnProfile={isOwn} onEditProfile={handleEditProfile} />

      {editMode ? (
        <ProfileEditForm
          form={editForm}
          onChange={setEditForm}
          onSave={handleSaveProfile}
          onCancel={handleCancelEdit}
          saving={editSaving}
        />
      ) : activeNav === 'profile' ? (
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
        renderCustomPage(navItems.find(i => i.id === activeNav) || navItems[0])
      )}
    </>
  );

  // Mobile layout
  if (isMobile) {
    return (
      <div className="profile-screen" style={{ padding: '0 12px 24px' }}>
        {isOwn && !username && <OnboardingTour onComplete={handleTourComplete} />}

        {username && (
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
        )}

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
        {!isOwn && !editMode && (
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
        )}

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

        {username && (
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
        )}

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
        {!isOwn && !editMode && (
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
        )}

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
    <div className="profile-screen" style={{ padding: '0 20px 24px' }}>
      {isOwn && !username && <OnboardingTour onComplete={handleTourComplete} />}

      {username && (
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
      )}

      <div style={{ display: 'flex', gap: 16, alignItems: 'flex-start' }}>
        {/* Left column — Nav */}
        <div style={{ flex: '0 0 25%', minWidth: 0, position: 'sticky', top: 20 }}>
          <ProfileNav
            items={navItems}
            activeItem={activeNav}
            onSelect={setActiveNav}
            onAddPage={handleAddPage}
            onRemovePage={handleRemovePage}
            isOwnProfile={isOwn}
          />

          {/* Follow button for other profiles */}
          {!isOwn && !editMode && (
            <button
              className="btn"
              onClick={handleFollow}
              disabled={followLoading}
              style={{
                width: '100%',
                marginTop: 12,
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
          )}
        </div>

        {/* Center column — Header + Feed */}
        <div style={{ flex: '1 1 50%', minWidth: 0 }}>
          {renderCenter()}
        </div>

        {/* Right column — Interests */}
        <div style={{ flex: '0 0 25%', minWidth: 0, position: 'sticky', top: 20 }}>
          {!editMode && (
            <InterestWidget interests={profile.interests} isOwnProfile={isOwn} />
          )}
        </div>
      </div>
    </div>
  );
}

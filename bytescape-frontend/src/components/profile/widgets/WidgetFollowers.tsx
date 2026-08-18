import { useState, useEffect } from 'react';
import { profileApi, type FollowingView } from '../../../utils/api';

interface Props {
  username: string;
  onViewProfile?: (username: string) => void;
}

export default function WidgetFollowers({ username, onViewProfile }: Props) {
  const [followers, setFollowers] = useState<FollowingView[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    setLoading(true);
    profileApi.followers(username)
      .then(setFollowers)
      .catch(() => setFollowers([]))
      .finally(() => setLoading(false));
  }, [username]);

  if (loading) return <div className="profile-card-grid-loading">Loading followers…</div>;
  if (followers.length === 0) return <div className="profile-card-grid-empty">No followers yet</div>;

  return (
    <div className="profile-card-grid">
      {followers.map(f => (
        <div
          key={f.handle}
          className="profile-card-grid-item"
          onClick={() => onViewProfile?.(f.username)}
          role="button"
          tabIndex={0}
        >
          {f.avatar ? (
            <img src={f.avatar} alt="" className="profile-card-grid-avatar" />
          ) : (
            <div className="profile-card-grid-avatar-fallback">{f.username[0]?.toUpperCase() || '?'}</div>
          )}
          <div className="profile-card-grid-name">{f.display_name || f.username}</div>
          <div className="profile-card-grid-handle">
            @{f.username}
            {!f.is_local && <span className="profile-card-grid-external"> 🌐</span>}
          </div>
        </div>
      ))}
    </div>
  );
}

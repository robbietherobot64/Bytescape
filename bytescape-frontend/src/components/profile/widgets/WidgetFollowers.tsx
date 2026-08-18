import { useState, useEffect } from 'react';
import { profileApi, type FollowingView } from '../../../utils/api';
import ProfileSidebarRight from '../ProfileSidebarRight';

interface Props {
  username: string;
  onViewProfile?: (username: string) => void;
}

export default function WidgetFollowers({ username, onViewProfile }: Props) {
  const [followers, setFollowers] = useState<FollowingView[]>([]);

  useEffect(() => {
    profileApi.followers(username).then(setFollowers).catch(() => setFollowers([]));
  }, [username]);

  return (
    <ProfileSidebarRight following={followers} onViewProfile={onViewProfile} title="Followers" emptyText="No followers yet" />
  );
}

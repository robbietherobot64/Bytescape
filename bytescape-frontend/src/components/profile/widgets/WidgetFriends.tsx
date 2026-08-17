import { useState, useEffect } from 'react';
import { api, type FriendView } from '../../../utils/api';
import ProfileSidebarLeft from '../ProfileSidebarLeft';

interface Props {
  username: string;
  onViewProfile?: (username: string) => void;
}

export default function WidgetFriends({ username, onViewProfile }: Props) {
  const [friends, setFriends] = useState<FriendView[]>([]);

  useEffect(() => {
    api<{ did: string; handle: string; display_name: string | null; avatar_url: string | null; is_mutual: boolean }[]>('/api/feed/friends')
      .then(entries => setFriends(entries.map(e => ({
        username: e.handle.replace(/^@+/, ''),
        handle: e.handle,
        display_name: e.display_name || undefined,
        avatar: e.avatar_url || undefined,
      }))))
      .catch(() => setFriends([]));
  }, [username]);

  return (
    <ProfileSidebarLeft friends={friends} onViewProfile={onViewProfile} />
  );
}

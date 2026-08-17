export type ProfileTabId = 'posts' | 'replies' | 'likes';

interface Props {
  activeTab: ProfileTabId;
  onChange: (tab: ProfileTabId) => void;
}

const TABS: { id: ProfileTabId; label: string }[] = [
  { id: 'posts', label: 'Posts' },
  { id: 'replies', label: 'Replies' },
  { id: 'likes', label: 'Likes' },
];

export default function ProfileTabs({ activeTab, onChange }: Props) {
  return (
    <div className="profile-tabs" style={{
      display: 'flex',
      gap: 0,
      borderBottom: '1px solid var(--border-color)',
      marginBottom: 8,
    }}>
      {TABS.map(tab => (
        <button
          key={tab.id}
          className={`profile-tab ${activeTab === tab.id ? 'active' : ''}`}
          onClick={() => onChange(tab.id)}
          style={{
            flex: 1,
            padding: '10px 16px',
            background: activeTab === tab.id ? 'rgba(0, 255, 65, 0.08)' : 'transparent',
            border: 'none',
            borderBottom: activeTab === tab.id ? '2px solid var(--accent)' : '2px solid transparent',
            color: activeTab === tab.id ? 'var(--accent)' : 'var(--text-muted)',
            cursor: 'pointer',
            fontFamily: 'var(--font-retro)',
            fontSize: 14,
            fontWeight: activeTab === tab.id ? 600 : 400,
            transition: 'all 0.15s',
          }}
        >
          {tab.label}
        </button>
      ))}
    </div>
  );
}

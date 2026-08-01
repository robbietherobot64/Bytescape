import type { ProfileData } from '../../../utils/api';

interface Props {
  profile: ProfileData;
  isOwnProfile: boolean;
  onEditInterests?: () => void;
}

export default function WidgetInterests({ profile, isOwnProfile, onEditInterests }: Props) {
  const interests = profile.interests || [];

  return (
    <div className="widget-interests" style={{ padding: 16 }}>
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 12 }}>
        <span style={{ fontFamily: 'var(--font-retro)', fontSize: 14, color: 'var(--accent)' }}>Interests</span>
        {isOwnProfile && (
          <button
            className="btn-link"
            onClick={onEditInterests}
            style={{ fontSize: 12, color: 'var(--text-muted)', padding: 0, cursor: 'pointer' }}
            title="Edit interests"
          >
            ⚙
          </button>
        )}
      </div>
      {interests.length === 0 ? (
        <p style={{ color: 'var(--text-muted)', fontSize: 12, margin: 0 }}>
          {isOwnProfile ? 'No interests yet. Click ⚙ to add some.' : 'No interests selected.'}
        </p>
      ) : (
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
          {interests.map((interest, i) => (
            <span
              key={i}
              style={{
                display: 'inline-block',
                padding: '3px 10px',
                background: 'rgba(0, 255, 65, 0.1)',
                border: '1px solid var(--border-dim)',
                borderRadius: 12,
                fontSize: 12,
                color: 'var(--text-primary)',
                fontFamily: 'var(--font-mono)',
              }}
            >
              {interest}
            </span>
          ))}
        </div>
      )}
    </div>
  );
}
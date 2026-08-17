import { useState, useEffect, useCallback } from 'react';
import { api, apiRaw } from '../utils/api';

interface MatchEntry {
  did: string;
  handle: string;
  display_name: string | null;
  avatar_url: string | null;
  user_type: string | null;
  mutual_import: boolean;
  confidence: number;
  confidence_label: 'high' | 'medium' | 'low';
  already_following: boolean;
}

interface MatchesResponse {
  matches: MatchEntry[];
  total_contacts: number;
  matched_count: number;
}

export default function FindFriendsScreen() {
  const [matches, setMatches] = useState<MatchEntry[]>([]);
  const [totalContacts, setTotalContacts] = useState(0);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [followed, setFollowed] = useState<Set<string>>(new Set());
  const [following, setFollowing] = useState<Set<string>>(new Set());
  const [followAllLoading, setFollowAllLoading] = useState(false);
  const [followAllDone, setFollowAllDone] = useState(false);

  const loadMatches = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await api<MatchesResponse>('/api/social-graph/matches');
      setMatches(res.matches || []);
      setTotalContacts(res.total_contacts || 0);
      setFollowed(new Set((res.matches || []).filter(m => m.already_following).map(m => m.did)));
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : 'Failed to load matches');
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    loadMatches();
  }, [loadMatches]);

  const handleFollow = async (m: MatchEntry) => {
    if (followed.has(m.did) || following.has(m.did)) return;
    setFollowing(prev => new Set(prev).add(m.did));
    try {
      await apiRaw('/api/social-graph/follow', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ did: m.did }),
      });
      setFollowed(prev => new Set(prev).add(m.did));
    } catch {
      // silent
    } finally {
      setFollowing(prev => {
        const next = new Set(prev);
        next.delete(m.did);
        return next;
      });
    }
  };

  const handleFollowAll = async () => {
    if (followAllLoading) return;
    setFollowAllLoading(true);
    try {
      await apiRaw('/api/social-graph/follow-all', { method: 'POST' });
      setFollowed(new Set(matches.map(m => m.did)));
      setFollowAllDone(true);
    } catch {
      // silent
    } finally {
      setFollowAllLoading(false);
    }
  };

  const confidenceLabel = (label: 'high' | 'medium' | 'low') => {
    switch (label) {
      case 'high': return 'High confidence';
      case 'medium': return 'Medium confidence';
      case 'low': return 'Low confidence';
    }
  };

  const matchedCount = matches.length;

  return (
    <div className="screen find-friends-screen">
      <div className="find-friends-header">
        <h1 className="find-friends-title">Find Friends</h1>
        <p className="find-friends-subtitle">
          {totalContacts > 0
            ? `${matchedCount} of your ${totalContacts} imported contacts are on the open web. Follow them with one click.`
            : 'Import a Facebook, Instagram, or Threads archive to find your friends here.'}
        </p>
      </div>

      {loading ? (
        <div className="find-friends-loading">Finding your friends...</div>
      ) : error ? (
        <div className="find-friends-error">{error}</div>
      ) : matches.length === 0 ? (
        <div className="find-friends-empty">
          <div className="find-friends-empty-icon">🔍</div>
          <p>No matches yet. When you import an archive, we'll match your contacts against Bytescape and Bluesky users.</p>
        </div>
      ) : (
        <>
          {!followAllDone && (
            <div className="find-friends-actions">
              <button className="btn" onClick={handleFollowAll} disabled={followAllLoading}>
                {followAllLoading ? 'Following...' : `Follow all (${matches.length})`}
              </button>
            </div>
          )}
          {followAllDone && (
            <div className="find-friends-done">✅ Followed all {matches.length} matches!</div>
          )}
          <div className="find-friends-list">
            {matches.map(m => {
              const isFollowed = followed.has(m.did);
              const isFollowing = following.has(m.did);
              return (
                <div key={m.did} className="find-friends-card">
                  <div className="find-friends-avatar">
                    {m.avatar_url ? (
                      <img src={m.avatar_url} alt="" className="find-friends-avatar-img" />
                    ) : (
                      <div className="find-friends-avatar-fallback">
                        {(m.display_name || m.handle || '?')[0].toUpperCase()}
                      </div>
                    )}
                  </div>
                  <div className="find-friends-info">
                    <div className="find-friends-name">{m.display_name || m.handle}</div>
                    <div className="find-friends-handle">@{m.handle}</div>
                    <div className="find-friends-meta">
                      <span className={`find-friends-confidence find-friends-confidence-${m.confidence_label}`}>
                        {confidenceLabel(m.confidence_label)}
                      </span>
                      {m.mutual_import && <span className="find-friends-mutual">🤝 Mutual import</span>}
                    </div>
                  </div>
                  <button
                    className="btn"
                    onClick={() => handleFollow(m)}
                    disabled={isFollowed || isFollowing}
                  >
                    {isFollowed ? '✓ Following' : isFollowing ? '...' : 'Follow'}
                  </button>
                </div>
              );
            })}
          </div>
        </>
      )}
    </div>
  );
}

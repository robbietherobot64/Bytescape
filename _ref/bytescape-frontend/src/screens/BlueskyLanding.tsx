import { useState } from 'react';
import { oauthApi, apiErrorDisplay } from '../utils/api';

interface Props {
  loading?: boolean;
}

export default function BlueskyLanding({ loading: externalLoading }: Props) {
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');

  const handleSignIn = async () => {
    setLoading(true);
    setError('');
    try {
      sessionStorage.setItem('oauth_signup_pending', 'true');
      sessionStorage.setItem('oauth_method', 'bluesky');
      // Use the signup flow (not the linking flow) — this is the sole auth method
      const result = await oauthApi.blueskySignup();
      window.location.href = result.url;
    } catch (e: any) {
      setError(apiErrorDisplay(e));
      setLoading(false);
    }
  };

  const busy = loading || externalLoading;

  return (
    <div className="fullscreen" style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', flexDirection: 'column' }}>
      <div className="terminal-title" style={{ marginBottom: 4 }}>BYTESCAPE</div>
      <p style={{
        color: 'var(--text-muted)',
        fontSize: 14,
        marginBottom: 32,
        fontFamily: 'var(--font-mono)',
      }}>
        your home on the open web
      </p>

      <button
        className="btn"
        onClick={handleSignIn}
        disabled={busy}
        style={{
          background: 'var(--accent)',
          color: '#000',
          border: 'none',
          fontWeight: 600,
          fontSize: 16,
          padding: '14px 32px',
          fontFamily: 'var(--font-retro)',
          letterSpacing: 1,
        }}
      >
        {busy ? '> CONNECTING...' : '🦋  Sign in with Bluesky'}
      </button>

      {error && (
        <div className="error-text" style={{ marginTop: 12 }}>
          {'>'} {error}
        </div>
      )}

      <a
        href="https://bsky.social"
        target="_blank"
        rel="noopener noreferrer"
        className="btn-link"
        style={{ marginTop: 20, fontSize: 13, color: 'var(--text-muted)' }}
      >
        no account? get one at bsky.social
      </a>
    </div>
  );
}

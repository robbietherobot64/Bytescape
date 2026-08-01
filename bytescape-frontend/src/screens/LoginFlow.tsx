import { useState, useCallback, useEffect } from 'react';
import TerminalBoot from '../components/TerminalBoot';
import BlueskyLanding from './BlueskyLanding';
import { userFromToken, apiErrorDisplay, setTokens } from '../utils/api';

// Error boundary to catch TerminalBoot crash and log the real error
import { Component } from 'react';

class BootErrorBoundary extends Component<{ children: React.ReactNode }, { error: Error | null }> {
  constructor(props: any) { super(props); this.state = { error: null }; }
  static getDerivedStateFromError(error: Error) { return { error }; }
  render() {
    if (this.state.error) {
      console.error('[BootErrorBoundary]', this.state.error);
      return <div className="fullscreen"><div className="terminal-title">BOOT ERROR</div><pre style={{ color: '#f33' }}>{this.state.error.message}</pre></div>;
    }
    return this.props.children;
  }
}

type Phase = 'landing' | 'oauth-callback' | 'boot' | 'done';

interface Props {
  onComplete: (username: string) => void;
}

export default function LoginFlow({ onComplete }: Props) {
  const [phase, setPhase] = useState<Phase>('landing');
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(false);

  // Handle OAuth callback — when Bluesky redirects back
  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    console.log('[LoginFlow] URL params:', Object.fromEntries(params.entries()));

    // New user auto-complete: backend issued JWT tokens directly
    if (params.get('oauth_complete') === 'true') {
      console.log('[LoginFlow] oauth_complete=true — setting tokens + onboarding flag');
      window.history.replaceState({}, '', '/app');
      const accessToken = params.get('access_token');
      const refreshToken = params.get('refresh_token');
      if (accessToken && refreshToken) {
        setTokens(accessToken, refreshToken);
        localStorage.setItem('onboarding_complete', 'false');
        localStorage.setItem('bytescape_redirect_tab', 'Profile');
        console.log('[LoginFlow] onboarding_complete set to false, redirect_tab set to Profile, starting boot');
        setPhase('boot');
      } else {
        setError('OAuth callback missing tokens');
        setPhase('landing');
      }
      return;
    }

    // Existing user returning: provider=bluesky&success=true
    if (params.get('provider') === 'bluesky' && params.get('success') === 'true') {
      window.history.replaceState({}, '', '/app');
      // Existing user — tokens should already be in localStorage from prior session
      const token = localStorage.getItem('bytescape_token');
      if (token) {
        setPhase('boot');
      } else {
        // No existing token — need to re-authenticate
        setError('Session expired. Please sign in again.');
        setPhase('landing');
      }
      return;
    }

    // OAuth error
    const oauthError = params.get('oauth_error');
    if (oauthError) {
      window.history.replaceState({}, '', '/app');
      setError(decodeURIComponent(oauthError));
      setPhase('landing');
      return;
    }

    // Legacy oauth_signup callback (should not happen with new flow, but handle gracefully)
    if (params.get('oauth_signup') === 'true') {
      window.history.replaceState({}, '', '/app');
      const tt = params.get('temp_token');
      if (tt) {
        // Old flow — would need username completion. Redirect to landing for re-auth.
        setError('Please sign in again to complete signup.');
        setPhase('landing');
      }
      return;
    }
  }, []);

  // Google OAuth popup callback — legacy, kept for compatibility
  useEffect(() => {
    const hash = window.location.hash;
    if (hash && window.opener) {
      const fragment = hash.replace('#', '');
      const hashParams = new URLSearchParams(fragment);
      const idToken = hashParams.get('id_token');
      if (idToken) {
        window.opener.postMessage({ type: 'google_oauth', id_token: idToken }, window.location.origin);
        window.close();
      }
    }
  }, []);

  // After boot animation finishes → enter the app
  const handleBootDone = useCallback(() => {
    const u = userFromToken();
    onComplete(u?.username || 'user');
  }, [onComplete]);

  // Phase: Boot animation
  if (phase === 'boot') {
    return <BootErrorBoundary><TerminalBoot onComplete={handleBootDone} /></BootErrorBoundary>;
  }

  // Phase: Landing — single Bluesky OAuth button
  return <BlueskyLanding loading={loading} />;
}

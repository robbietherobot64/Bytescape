import { useState, useCallback, useEffect } from 'react';
import TerminalBoot from '../components/TerminalBoot';
import LoginScreen from './LoginScreen';
import UsernameComplete from './UsernameComplete';
import { userFromToken, apiErrorDisplay, postAddAccount } from '../utils/api';
import { useDocumentTitle } from '../utils/useDocumentTitle';

/** True when this window is the add-account OAuth child opened by the account
 *  switcher (task 6.2). `window.name` survives the redirect chain through the
 *  provider; the opener check keeps a stray named window from adopting the
 *  mode. Shared by App.getInitialPhase (which must run LoginFlow here) and
 *  this component's popup branches. */
export function isAddAccountPopup(): boolean {
  try {
    return window.name === 'bytescape_add_account' && !!window.opener && !window.opener.closed;
  } catch {
    // Cross-origin opener access can throw in some cases — treat as not-a-popup.
    return false;
  }
}

// Error boundary to catch TerminalBoot crash and log the real error
import { Component } from 'react';

class BootErrorBoundary extends Component<{ children: React.ReactNode }, { error: Error | null }> {
  constructor(props: any) { super(props); this.state = { error: null }; }
  static getDerivedStateFromError(error: Error) { return { error }; }
  render() {
    if (this.state.error) {
      console.error('[BootErrorBoundary]', this.state.error);
      return (
        <div className="fullscreen" style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center', gap: 14 }}>
          <div className="terminal-title">BOOT ERROR</div>
          <div style={{ color: '#f33', fontSize: 14, maxWidth: 420, textAlign: 'center' }}>{apiErrorDisplay(this.state.error)}</div>
          <button className="btn" onClick={() => window.location.reload()}>Reload</button>
        </div>
      );
    }
    return this.props.children;
  }
}

type Phase =
  | 'landing' | 'oauth-callback' | 'complete' | 'boot' | 'done'
  // Add-account popup child (task 6.2): waiting on / reporting an OAuth
  // result posted to the opener — never boots into the shared app session.
  | 'popup-wait' | 'popup-done' | 'popup-error';

interface Props {
  onComplete: (username: string) => void;
}

export default function LoginFlow({ onComplete }: Props) {
  const popupMode = isAddAccountPopup();
  const [phase, setPhase] = useState<Phase>(popupMode ? 'popup-wait' : 'landing');
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(false);
  const [pendingTempToken, setPendingTempToken] = useState('');
  const [pendingProvider, setPendingProvider] = useState('');
  // Invite code persists across reloads / OAuth redirects (sessionStorage) so a
  // page reload mid-flow never forces re-entering it.
  const [invite, setInvite] = useState(() => sessionStorage.getItem('bytescape_invite') || '');
  useEffect(() => {
    if (invite) sessionStorage.setItem('bytescape_invite', invite);
  }, [invite]);
  useDocumentTitle('Sign in');

  // Handle OAuth callback — when Bluesky redirects back
  useEffect(() => {
    // Session tokens arrive in the URL FRAGMENT (SEC-1: fragments never reach
    // servers, history or Referer). Query first is kept as the tolerant
    // fallback so redirects issued by a pre-deploy server (which put the
    // tokens in ?access_token=…) survive the deploy window.
    const search = new URLSearchParams(window.location.search);
    const hash = window.location.hash
      ? new URLSearchParams(window.location.hash.replace(/^#/, ''))
      : null;
    const params = new URLSearchParams();
    for (const [k, v] of search) params.set(k, v);
    if (hash) for (const [k, v] of hash) params.set(k, v);

    // Add-account popup child (task 6.2): report the result to the opener and
    // RETURN — never setTokens, never touch history, never share this window's
    // session with the opener's active one.
    if (popupMode) {
      const failPopup = (message: string): void => {
        postAddAccount({ result: 'error', message });
        setError(message);
        setPhase('popup-error');
      };

      if (params.get('oauth_complete') === 'true') {
        const accessToken = params.get('access_token');
        const refreshToken = params.get('refresh_token');
        if (accessToken && refreshToken) {
          postAddAccount({
            result: 'complete',
            access_token: accessToken,
            refresh_token: refreshToken,
            username: params.get('username') ?? undefined,
            enc_privkey: params.get('enc_privkey') ?? undefined,
            returning: params.get('returning') ?? undefined,
          });
          setPhase('popup-done');
          try { window.close(); } catch { /* browser may refuse close() — the done screen tells the user */ }
          return;
        }
        failPopup('OAuth callback missing tokens');
        return;
      }

      const oauthError = params.get('oauth_error');
      if (oauthError) {
        // URLSearchParams already percent-decodes — do not decode again.
        failPopup(oauthError);
        return;
      }

      if (params.get('provider') === 'bluesky' && params.get('success') === 'true') {
        // Returning-identity redirect carries no tokens, so the child cannot
        // activate anything — tell the opener to keep its session.
        failPopup('Sign-in returned no session — try again.');
        return;
      }

      if (params.get('oauth_signup') === 'true') {
        const tt = params.get('temp_token');
        if (tt) {
          setPendingTempToken(tt);
          setPendingProvider(params.get('provider') || '');
          setPhase('complete');
          return;
        }
        // Duplicate-state redirect: the first window already completed it.
        failPopup('This sign-in already completed in another window.');
        return;
      }

      failPopup('Sign-in did not return a result — you can close this window.');
      return;
    }

    // New user auto-complete: backend issued JWT tokens directly
    if (params.get('oauth_complete') === 'true') {
      window.history.replaceState({}, '', '/app');
      const accessToken = params.get('access_token');
      const refreshToken = params.get('refresh_token');
      if (accessToken && refreshToken) {
        import('../utils/api').then(({ setTokens }) => {
          setTokens(accessToken, refreshToken);
          if (params.get('returning') === 'true') {
            // Returning user login: keep their cached interests. Onboarding
            // state is decided by the server `onboarded` flag — never reset it
            // here, or every logout+login re-prompts onboarding.
            sessionStorage.removeItem('onboarding_route_done');
          } else {
            // Fresh account session: drop any account-scoped cached state from
            // a previous account so onboarding runs and interests aren't inherited.
            localStorage.setItem('onboarding_complete', 'false');
            localStorage.removeItem('bytescape_interests');
            localStorage.removeItem('bytescape_interests_configured');
            sessionStorage.removeItem('onboarding_route_done');
          }
          setPhase('boot');
        });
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

    // Legacy oauth_signup callback (Mastodon/Bluesky new signup) — complete with a chosen username.
    if (params.get('oauth_signup') === 'true') {
      window.history.replaceState({}, '', '/app');
      const tt = params.get('temp_token');
      if (tt) {
        setPendingTempToken(tt);
        setPendingProvider(params.get('provider') || '');
        setPhase('complete');
      } else {
        setError('Missing signup token. Please sign in again.');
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
    // The invite code is consumed once the user is authenticated — drop it so it
    // doesn't linger (e.g. on a shared machine) or leak into a later signup.
    sessionStorage.removeItem('bytescape_invite');
    const u = userFromToken();
    onComplete(u?.username || 'user');
  }, [onComplete]);

  // Popup child result screens (task 6.2) — plain messages, no boot, no app.
  if (phase === 'popup-wait') {
    return <div className="fullscreen popup-oauth-msg">Completing sign-in…</div>;
  }
  if (phase === 'popup-done') {
    return <div className="fullscreen popup-oauth-msg">Account added — you can close this window.</div>;
  }
  if (phase === 'popup-error') {
    return (
      <div className="fullscreen popup-oauth-msg">
        {error || 'Sign-in failed.'}
        <div>You can close this window.</div>
      </div>
    );
  }

  // Phase: Boot animation
  if (phase === 'boot') {
    return <BootErrorBoundary><TerminalBoot onComplete={handleBootDone} /></BootErrorBoundary>;
  }

  // Phase: Complete — pick a username to finish a Mastodon/Bluesky new signup.
  if (phase === 'complete') {
    return (
      <UsernameComplete
        tempToken={pendingTempToken}
        provider={pendingProvider}
        error={error}
        loading={loading}
        popupMode={popupMode}
        onDone={() => {
          if (popupMode) {
            // The child posted its result and closed itself; this is the
            // fallback screen if the browser refused close().
            setPhase('popup-done');
            return;
          }
          // oauth_signup is always a FRESH account — reset onboarding state so
          // the Import onboarding screen is shown (mirrors the oauth_complete
          // fresh-account path + email finishFreshSignup).
          localStorage.setItem('onboarding_complete', 'false');
          localStorage.removeItem('bytescape_interests');
          localStorage.removeItem('bytescape_interests_configured');
          sessionStorage.removeItem('onboarding_route_done');
          setPhase('boot');
        }}
        onError={(m) => {
          setError(m);
          setPhase(popupMode ? 'popup-error' : 'landing');
          if (popupMode) postAddAccount({ result: 'error', message: m });
        }}
        setLoading={setLoading}
      />
    );
  }

  // Phase: Landing — multi-provider login (email-first, Bluesky + fediverse secondary)
  return <LoginScreen loading={loading} invite={invite} onInviteChange={setInvite} />;
}

import { useState, useCallback, useEffect, Component } from 'react';
import TerminalBoot from '../components/TerminalBoot';
import TerminalMenu, { MenuOption } from '../components/TerminalMenu';
import AccountSetup from './AccountSetup';
import { api, setTokens, userFromToken, oauthApi, accountApi } from '../utils/api';
import { generateSigningKey } from '../utils/crypto';
import { INTEREST_CATEGORIES, getTotalInterestCount } from '../utils/interests';

// Error boundary to catch TerminalBoot crash and log the real error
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

type Phase = 'boot' | 'welcome' | 'method' | 'email-login' | 'email-signup' | 'bluesky' | 'mastodon' | 'other-fediverse' | 'google' | 'setup' | 'onboarding' | 'done';

interface Props {
  onComplete: (username: string) => void;
}

const TOTAL_INTERESTS = getTotalInterestCount();

export default function LoginFlow({ onComplete }: Props) {
  const [phase, setPhase] = useState<Phase>('welcome');
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [username, setUsername] = useState('');
  const [instanceUrl, setInstanceUrl] = useState('');
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(false);
  const [isNewUser, setIsNewUser] = useState(false);
  const [selectedInterests, setSelectedInterests] = useState<string[]>([]);
  const [expandedCat, setExpandedCat] = useState<string | null>(INTEREST_CATEGORIES[0]?.id || null);
  const [fedPlatform, setFedPlatform] = useState('');
  const [fedPlatformDetected, setFedPlatformDetected] = useState(false);

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    if (params.get('provider') && params.get('success') === 'true') {
      window.history.replaceState({}, '', '/app');
      setPhase('setup');
    }
  }, []);

  // Google OAuth popup callback — when popup redirects back with id_token in hash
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

  const handleWelcomeSelect = (id: string) => {
    setIsNewUser(id === 'signup');
    setPhase('method');
  };

  // After boot animation finishes → enter the app
  const handleBootDone = useCallback(() => {
    const u = userFromToken();
    onComplete(u?.username || 'user');
  }, [onComplete]);

  const welcomeOptions: MenuOption[] = [
    { id: 'login', label: '1. Login', hint: 'Sign in to an existing account' },
    { id: 'signup', label: '2. Create Account', hint: 'Start fresh on Bytescape' },
  ];

  const methodOptions: MenuOption[] = [
    { id: 'email', label: '✉️ Email', hint: 'Sign in with email and password' },
    { id: 'bluesky', label: '🦋 Bluesky', hint: 'Connect your Bluesky account' },
    { id: 'mastodon', label: '🐘 Mastodon', hint: 'Connect your Mastodon account' },
    { id: 'other', label: '🌐 Other Fediverse', hint: 'Lemmy, Pixelfed, PeerTube, etc.' },
    { id: 'google', label: '🔴 Google', hint: 'Sign in with your Google account' },
  ];

  const handleMethodSelect = (id: string) => {
    if (id === 'email') setPhase(isNewUser ? 'email-signup' : 'email-login');
    else if (id === 'bluesky') setPhase('bluesky');
    else if (id === 'mastodon') setPhase('mastodon');
    else if (id === 'other') setPhase('other-fediverse');
    else if (id === 'google') setPhase('google');
  };

  // ── Email Login succeeds → show boot → then feed ──
  const handleEmailLogin = async () => {
    if (!email.trim() || !password.trim()) { setError('Email and password required.'); return; }
    setLoading(true); setError('');
    try {
      const r = await api<{ access_token: string; refresh_token: string }>('/api/auth/login', {
        method: 'POST',
        body: JSON.stringify({ email: email.trim(), password: password.trim() }),
      });
      setTokens(r.access_token, r.refresh_token);
      setIsNewUser(false);
      setPhase('boot');
    } catch (e: any) {
      setError(typeof e === 'string' ? e : e.message || 'Login failed');
    } finally { setLoading(false); }
  };

  // ── Email Signup succeeds → boot ──
  const handleEmailSignup = async () => {
    if (!email.trim() || !password.trim()) { setError('Email and password required.'); return; }
    if (!username.trim()) { setError('Username is required.'); return; }
    if (username.length < 2 || username.length > 32) { setError('Username must be 2-32 characters.'); return; }
    if (!/^[a-z0-9_-]+$/.test(username)) { setError('Username may only contain lowercase letters, numbers, hyphens, underscores.'); return; }
    if (password.length < 8) { setError('Password must be at least 8 characters.'); return; }
    setLoading(true); setError('');
    try {
      const { publicKeyHex } = await generateSigningKey(password);
      const r = await api<{ access_token: string; refresh_token: string }>('/api/auth/signup', {
        method: 'POST',
        body: JSON.stringify({ username: username.trim(), email: email.trim(), password: password.trim(), public_key: publicKeyHex }),
      });
      setTokens(r.access_token, r.refresh_token);
      setIsNewUser(true);
      setPhase('setup');
    } catch (e: any) {
      setError(typeof e === 'string' ? e : e.message || 'Signup failed');
    } finally { setLoading(false); }
  };

  // ── Google OAuth — popup-based implicit flow ──
  const GOOGLE_CLIENT_ID = localStorage.getItem('bytescape_google_client_id') || 'YOUR_GOOGLE_CLIENT_ID';

  const handleGoogleOAuth = () => {
    setLoading(true);
    setError('');

    const redirectUri = window.location.origin;
    const nonce = Math.random().toString(36).substring(2, 15);
    const authUrl = `https://accounts.google.com/o/oauth2/v2/auth?response_type=id_token&client_id=${encodeURIComponent(GOOGLE_CLIENT_ID)}&redirect_uri=${encodeURIComponent(redirectUri)}&scope=openid%20email%20profile&nonce=${nonce}`;

    const messageHandler = (event: MessageEvent) => {
      if (event.origin !== window.location.origin) return;
      if (event.data?.type === 'google_oauth' && event.data?.id_token) {
        window.removeEventListener('message', messageHandler);
        handleGoogleCredential(event.data.id_token);
      }
    };
    window.addEventListener('message', messageHandler);

    window.open(authUrl, 'google-oauth', 'width=600,height=700');
  };

  const handleGoogleCredential = async (idToken: string) => {
    setLoading(true);
    setError('');
    try {
      const r = await api<{ access_token: string; refresh_token: string }>('/api/auth/google', {
        method: 'POST',
        body: JSON.stringify({ id_token: idToken }),
      });
      setTokens(r.access_token, r.refresh_token);
      setIsNewUser(true);
      setPhase('setup');
    } catch (e: any) {
      setError(typeof e === 'string' ? e : e.message || 'Google sign-in failed');
    } finally {
      setLoading(false);
    }
  };

  // ── Bluesky OAuth ──
  const handleBlueskyOAuth = async () => {
    setLoading(true); setError('');
    try {
      sessionStorage.setItem('oauth_pending', 'true');
      sessionStorage.setItem('oauth_method', 'bluesky');

      const result = await oauthApi.blueskyAuthorize();
      // Redirect the user to Bluesky's authorization page
      window.location.href = result.url;
    } catch (e: any) {
      setError(typeof e === 'string' ? e : e.message || 'Bluesky OAuth failed');
      setLoading(false);
    }
  };

  // ── Mastodon OAuth ──
  const handleMastodonStart = async () => {
    if (!instanceUrl.trim()) { setError('Enter your Mastodon instance URL.'); return; }
    setLoading(true); setError('');
    try {
      sessionStorage.setItem('oauth_pending', 'true');
      sessionStorage.setItem('oauth_method', 'mastodon');
      sessionStorage.setItem('oauth_instance', instanceUrl.trim());

      const result = await oauthApi.mastodonAuthorize(instanceUrl.trim());
      window.location.href = result.url;
    } catch (e: any) {
      setError(typeof e === 'string' ? e : e.message || 'Mastodon OAuth failed');
      setLoading(false);
    }
  };

  // ── Generic Fediverse detection (two-step) ──
  const handleFediverseDetect = async () => {
    if (!instanceUrl.trim()) { setError('Enter your instance URL.'); return; }
    setLoading(true); setError('');
    try {
      const result = await accountApi.fediverseAuthorize(instanceUrl.trim());
      if (result.auth_url) {
        sessionStorage.setItem('oauth_pending', 'true');
        sessionStorage.setItem('oauth_method', 'fediverse');
        sessionStorage.setItem('oauth_instance', instanceUrl.trim());
        window.location.href = result.auth_url;
      } else if (result.requires_credentials) {
        setFedPlatform(result.platform);
        setFedPlatformDetected(true);
      } else {
        setError('Unsupported platform. Try a different instance.');
      }
    } catch (e: any) {
      setError(e.message || 'Failed to detect platform');
    } finally {
      setLoading(false);
    }
  };

  // ── Generic Fediverse credential linking (Lemmy only) ──
  const handleOtherFediverse = async () => {
    if (!instanceUrl.trim()) { setError('Enter your instance URL.'); return; }
    if (!email.trim() || !password.trim()) { setError('Email and password are required.'); return; }
    setLoading(true);
    setError('');
    try {
      await accountApi.linkWithCredentials({
        provider: 'fediverse',
        identifier: email.trim(),
        password,
        instance: instanceUrl.trim(),
      });
      setPhase('setup');
    } catch (e: any) {
      setError(e.message || 'Failed to link account');
    } finally {
      setLoading(false);
    }
  };

  // ── Account Setup Complete → if new user → onboarding, else → done ──
  const handleSetupComplete = async (data: { displayName: string; bio: string; location: string; website: string; theme: string }) => {
    try {
      await api('/api/profile/me', {
        method: 'PUT',
        body: JSON.stringify({
          display_name: data.displayName || username,
          bio: data.bio || '',
          location: data.location || null,
          website: data.website || null,
          theme: data.theme || 'terminal',
        }),
      });
    } catch (e: any) {
      console.error('Failed to save profile:', e);
    }
    if (isNewUser) {
      setPhase('onboarding');
    } else {
      onComplete(username);
    }
  };

  // ── Onboarding Complete → boot, then feed ──
  const handleOnboardingDone = () => {
    console.log('Selected interests:', selectedInterests);
    localStorage.setItem('bytescape_interests', JSON.stringify(selectedInterests));
    setPhase('boot');
  };

  // ── Phase: Boot ──
  if (phase === 'boot') return <BootErrorBoundary><TerminalBoot onComplete={handleBootDone} /></BootErrorBoundary>;

  // ── Phase: Welcome ──
  if (phase === 'welcome') return <TerminalMenu title="Welcome to Bytescape" options={welcomeOptions} onSelect={handleWelcomeSelect} />;

  // ── Phase: Method Selection ──
  if (phase === 'method') return <TerminalMenu title="Select login method" options={methodOptions} onSelect={handleMethodSelect} onBack={() => setPhase('welcome')} />;

  // ── Phase: Email Login ──
  if (phase === 'email-login') return (
    <div className="fullscreen">
      <div className="terminal-title">SIGN IN</div>
      <div className="form-group">
        <label>Email</label>
        <input className="input-field" type="email" placeholder="you@example.com" value={email} onChange={e => setEmail(e.target.value)} onKeyDown={e => e.key === 'Enter' && handleEmailLogin()} />
        <label>Password</label>
        <input className="input-field" type="password" placeholder="Your password" value={password} onChange={e => setPassword(e.target.value)} onKeyDown={e => e.key === 'Enter' && handleEmailLogin()} />
        {error && <div className="error-text">{'>'} {error}</div>}
        <button className="btn btn-block" onClick={handleEmailLogin} disabled={loading} style={{ marginTop: 8 }}>{loading ? '> SIGNING IN...' : '> SIGN IN'}</button>
        <button className="btn-link" onClick={() => { setPhase('welcome'); setError(''); }} style={{ marginTop: 8 }}>← Back</button>
      </div>
    </div>
  );

  // ── Phase: Email Signup ──
  if (phase === 'email-signup') return (
    <div className="fullscreen">
      <div className="terminal-title">CREATE ACCOUNT</div>
      <div className="form-group">
        <label>Username</label>
        <input className="input-field" placeholder="your_handle" value={username} onChange={e => setUsername(e.target.value.toLowerCase().replace(/[^a-z0-9_-]/g, ''))} onKeyDown={e => e.key === 'Enter' && handleEmailSignup()} />
        <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>Letters, numbers, hyphens, underscores only. This is your public identity on Bytescape.</div>
        <label>Email</label>
        <input className="input-field" type="email" placeholder="you@example.com" value={email} onChange={e => setEmail(e.target.value)} onKeyDown={e => e.key === 'Enter' && handleEmailSignup()} />
        <label>Password (min 8 chars)</label>
        <input className="input-field" type="password" placeholder="Choose a strong password" value={password} onChange={e => setPassword(e.target.value)} onKeyDown={e => e.key === 'Enter' && handleEmailSignup()} />
        <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>Your keypair is generated in-browser. Server never sees your private key.</div>
        {error && <div className="error-text">{'>'} {error}</div>}
        <button className="btn btn-block" onClick={handleEmailSignup} disabled={loading} style={{ marginTop: 8 }}>{loading ? '> CREATING...' : '> CREATE ACCOUNT'}</button>
        <button className="btn-link" onClick={() => { setPhase('welcome'); setError(''); }} style={{ marginTop: 8 }}>← Back</button>
      </div>
    </div>
  );

  // ── Phase: Bluesky OAuth ──
  if (phase === 'bluesky') return (
    <div className="fullscreen">
      <div className="terminal-title">CONNECT BLUESKY</div>
      <div className="form-group">
        <p style={{ color: 'var(--text-muted)', marginBottom: 12 }}>You'll be redirected to Bluesky to authorize Bytescape.</p>
        {error && <div className="error-text">{'>'} {error}</div>}
        <button className="btn btn-block" onClick={handleBlueskyOAuth} disabled={loading}>{loading ? '> CONNECTING...' : '> CONTINUE TO BLUESKY'}</button>
        <button className="btn-link" onClick={() => { setPhase('method'); setError(''); }} style={{ marginTop: 8 }}>← Back</button>
      </div>
    </div>
  );

  // ── Phase: Mastodon OAuth ──
  if (phase === 'mastodon') return (
    <div className="fullscreen">
      <div className="terminal-title">CONNECT MASTODON</div>
      <div className="form-group">
        <label>Instance URL</label>
        <input className="input-field" placeholder="mastodon.social" value={instanceUrl} onChange={e => setInstanceUrl(e.target.value)} onKeyDown={e => e.key === 'Enter' && handleMastodonStart()} />
        {error && <div className="error-text">{'>'} {error}</div>}
        <button className="btn btn-block" onClick={handleMastodonStart} disabled={loading}>{loading ? '> CONNECTING...' : '> CONTINUE TO INSTANCE'}</button>
        <button className="btn-link" onClick={() => { setPhase('method'); setError(''); }} style={{ marginTop: 8 }}>← Back</button>
      </div>
    </div>
  );

  // ── Phase: Other Fediverse (Step 1: Detect) ──
  if (phase === 'other-fediverse' && !fedPlatformDetected) return (
    <div className="fullscreen">
      <div className="terminal-title">CONNECT FEDIVERSE</div>
      <div className="form-group">
        <label>Instance URL</label>
        <input className="input-field" placeholder="mastodon.social / lemmy.world / pixelfed.social" value={instanceUrl} onChange={e => setInstanceUrl(e.target.value)} onKeyDown={e => e.key === 'Enter' && handleFediverseDetect()} />
        <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>We'll detect your platform and show the right login method.</div>
        {error && <div className="error-text">{'>'} {error}</div>}
        <button className="btn btn-block" onClick={handleFediverseDetect} disabled={loading}>{loading ? 'DETECTING...' : '> CONTINUE'}</button>
        <button className="btn-link" onClick={() => { setPhase('method'); setError(''); setInstanceUrl(''); }} style={{ marginTop: 8 }}>← Back</button>
      </div>
    </div>
  );

  // ── Phase: Other Fediverse (Step 2b: Lemmy credentials) ──
  if (phase === 'other-fediverse' && fedPlatformDetected && fedPlatform === 'lemmy') return (
    <div className="fullscreen">
      <div className="terminal-title">CONNECT LEMMY</div>
      <div className="form-group">
        <label>Username or Email</label>
        <input className="input-field" placeholder="your_username or you@example.com" value={email} onChange={e => setEmail(e.target.value)} />
        <label>Password</label>
        <input className="input-field" type="password" placeholder="Your Lemmy password" value={password} onChange={e => setPassword(e.target.value)} onKeyDown={e => e.key === 'Enter' && handleOtherFediverse()} />
        {error && <div className="error-text">{'>'} {error}</div>}
        <button className="btn btn-block" onClick={handleOtherFediverse} disabled={loading}>{loading ? 'LINKING...' : '> LINK ACCOUNT'}</button>
        <button className="btn-link" onClick={() => { setFedPlatformDetected(false); setEmail(''); setPassword(''); setError(''); }} style={{ marginTop: 8 }}>← Back</button>
      </div>
    </div>
  );

  // ── Phase: Google OAuth ──
  if (phase === 'google') return (
    <div className="fullscreen">
      <div className="terminal-title">SIGN IN WITH GOOGLE</div>
      <div className="form-group">
        <p style={{ color: 'var(--text-muted)', marginBottom: 12 }}>Sign in with your Google account to create or access your Bytescape account.</p>
        {error && <div className="error-text">{'>'} {error}</div>}
        <button className="btn btn-block" onClick={handleGoogleOAuth} disabled={loading}>{loading ? '> SIGNING IN...' : '> SIGN IN WITH GOOGLE'}</button>
        <button className="btn-link" onClick={() => { setPhase('method'); setError(''); }} style={{ marginTop: 8 }}>← Back</button>
      </div>
    </div>
  );

  // ── Phase: Account Setup ──
  if (phase === 'setup') return <AccountSetup onComplete={handleSetupComplete} />;

  // ── Phase: Onboarding (categorized interest picker) ──
  if (phase === 'onboarding') return (
    <div className="fullscreen" style={{ overflow: 'hidden' }}>
      <div className="terminal-title">PICK YOUR INTERESTS</div>
      <p style={{ color: 'var(--text-muted)', marginBottom: 12, fontSize: 13, textAlign: 'center' }}>
        Your feed will be populated with content matching your selections. Pick any that interest you.
      </p>
      <div className="onboarding-container">
        <div className="onboarding-categories">
          {INTEREST_CATEGORIES.map(cat => (
            <div key={cat.id} className="onboarding-cat">
              <div
                className={`onboarding-cat-header ${expandedCat === cat.id ? 'expanded' : ''}`}
                onClick={() => setExpandedCat(expandedCat === cat.id ? null : cat.id)}
              >
                <span className="onboarding-cat-label">{cat.label}</span>
                <span className="onboarding-cat-count">
                  {selectedInterests.filter(id => cat.interests.some(i => i.id === id)).length}/{cat.interests.length}
                </span>
                <span className={`onboarding-cat-arrow ${expandedCat === cat.id ? 'expanded' : ''}`}>▶</span>
              </div>
              {expandedCat === cat.id && (
                <div className="onboarding-cat-interests">
                  {cat.interests.map(interest => {
                    const isSelected = selectedInterests.includes(interest.id);
                    return (
                      <span
                        key={interest.id}
                        className={`chip ${isSelected ? 'selected' : ''}`}
                        onClick={() => setSelectedInterests(prev =>
                          isSelected ? prev.filter(id => id !== interest.id) : [...prev, interest.id]
                        )}
                      >
                        {interest.emoji} {interest.label}
                      </span>
                    );
                  })}
                </div>
              )}
            </div>
          ))}
        </div>
      </div>
      <div className="onboarding-footer">
        <span style={{ color: 'var(--text-muted)', fontSize: 12 }}>
          {selectedInterests.length} of {TOTAL_INTERESTS} selected
        </span>
        <button className="btn" onClick={handleOnboardingDone} style={{ marginLeft: 16 }}>
          {selectedInterests.length > 0 ? `> FOLLOW ${selectedInterests.length} INTERESTS` : '> SKIP'}
        </button>
      </div>
    </div>
  );

  // ── Phase: Done (should be handled by parent) ──
  return null;
}

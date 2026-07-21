import { useState, useCallback, useEffect, Component, useRef } from 'react';
import HCaptcha from '@hcaptcha/react-hcaptcha';
import TerminalBoot from '../components/TerminalBoot';
import TerminalMenu, { MenuOption } from '../components/TerminalMenu';
import AccountSetup from './AccountSetup';
import ImportResults from '../components/ImportResults';
import { api, setTokens, userFromToken, oauthApi, accountApi, apiErrorDisplay, importApi } from '../utils/api';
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

type Phase = 'boot' | 'welcome' | 'method' | 'email-login' | 'email-signup' | 'verify-email' | 'oauth-signup' | 'oauth-choose-username' | 'bluesky' | 'mastodon' | 'other-fediverse' | 'google' | 'setup' | 'first-session' | 'connect-walkthrough' | 'import-walkthrough' | 'import-results' | 'onboarding' | 'done';

type OAuthPlatform = 'bluesky' | 'mastodon';

interface Props {
  onComplete: (username: string) => void;
}

const TOTAL_INTERESTS = getTotalInterestCount();
const LOCALHOST_MODE = import.meta.env.VITE_LOCALHOST_MODE === 'true';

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

  const [captchaToken, setCaptchaToken] = useState('');
  const [inviteCode, setInviteCode] = useState('');
  const captchaRef = useRef<any>(null);
  const [verificationCode, setVerificationCode] = useState('');
  const [devVerificationCode, setDevVerificationCode] = useState('');
  const [oauthPlatform, setOauthPlatform] = useState<OAuthPlatform>('bluesky');
  const [tempToken, setTempToken] = useState('');
  const [deletedEmail, setDeletedEmail] = useState('');

  // Import walkthrough state (top-level to avoid hooks rule violation)
  const [importing, setImporting] = useState(false);
  const [importResult, setImportResult] = useState<{ imported: number; errors: string[]; session_id?: string; source?: string } | null>(null);
  const [importFile, setImportFile] = useState<File | null>(null);
  const [importStep, setImportStep] = useState<'entry' | 'upload' | 'guide' | 'guide-platform' | 'waiting' | 'processing'>('entry');
  const [guidePlatform, setGuidePlatform] = useState<'facebook' | 'instagram' | 'threads' | null>(null);
  const [guideStep, setGuideStep] = useState(0);
  const [dragOver, setDragOver] = useState(false);

  // Import processing terminal state
  const [importPhase, setImportPhase] = useState('');
  const [terminalPosts, setTerminalPosts] = useState<string[]>([]);
  const [terminalImages, setTerminalImages] = useState<string[]>([]);
  const [terminalVideos, setTerminalVideos] = useState<string[]>([]);
  const [terminalTrackers, setTerminalTrackers] = useState<string[]>([]);
  const [postCount, setPostCount] = useState(0);
  const [imageCount, setImageCount] = useState(0);
  const [videoCount, setVideoCount] = useState(0);
  const [trackerCount, setTrackerCount] = useState(0);

  // Connect walkthrough state
  const [connectStep, setConnectStep] = useState<'choose' | 'mastodon' | 'fediverse'>('choose');
  const [linkHandle, setLinkHandle] = useState('');
  const [linkPassword, setLinkPassword] = useState('');
  const [linkInstance, setLinkInstance] = useState('');
  const [linkError, setLinkError] = useState('');
  const [linkSuccess, setLinkSuccess] = useState('');

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    if (params.get('oauth_signup') === 'callback') {
      window.history.replaceState({}, '', '/app');
      // Backend returned JSON with requires_username and temp_token
      // The actual callback is handled via the route redirect which returns query params
      const error = params.get('error');
      const errorMessage = params.get('message');
      if (error) {
        setError(apiErrorDisplay(error) || errorMessage || error);
      }
      const requiresUsername = params.get('requires_username');
      const tt = params.get('temp_token');
      if (requiresUsername === 'true' && tt) {
        setTempToken(tt);
        setPhase('oauth-choose-username');
      }
      return;
    }

    if (params.get('provider') && params.get('success') === 'true') {
      window.history.replaceState({}, '', '/app');
      setPhase('first-session');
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

  const methodOptions: MenuOption[] = isNewUser
    ? [
      { id: 'email', label: '✉️ Email', hint: 'Create account with email and password' },
      { id: 'bluesky', label: '🦋 Bluesky', hint: 'Create account using your Bluesky account' },
      { id: 'mastodon', label: '🐘 Mastodon', hint: 'Create account using your Mastodon account' },
      { id: 'google', label: '🔴 Google', hint: 'Create account with your Google account' },
    ]
    : [
      { id: 'email', label: '✉️ Email', hint: 'Sign in with email and password' },
      { id: 'bluesky', label: '🦋 Bluesky', hint: 'Connect your Bluesky account' },
      { id: 'mastodon', label: '🐘 Mastodon', hint: 'Connect your Mastodon account' },
      { id: 'other', label: '🌐 Other Fediverse', hint: 'Lemmy, Pixelfed, PeerTube, etc.' },
      { id: 'google', label: '🔴 Google', hint: 'Sign in with your Google account' },
    ];

  const handleMethodSelect = (id: string) => {
    if (id === 'email') setPhase(isNewUser ? 'email-signup' : 'email-login');
    else if (id === 'bluesky' && isNewUser) setPhase('oauth-signup');
    else if (id === 'bluesky') setPhase('bluesky');
    else if (id === 'mastodon' && isNewUser) setPhase('oauth-signup');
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
      const msg = typeof e === 'string' ? e : e.message || 'Login failed';
      if (msg.includes('ACCOUNT_DELETED')) {
        setError('This account has been deleted. Would you like to restore it?');
        setDeletedEmail(email.trim());
      } else if (msg.includes('ACCOUNT_PENDING')) {
        setError('This account hasn\'t been verified yet. Enter your verification code.');
        setPhase('verify-email');
      } else {
        setError(apiErrorDisplay(e));
      }
    } finally { setLoading(false); }
  };

  // ── Restore deleted account from login ──
  const handleRestoreFromLogin = async () => {
    setLoading(true); setError('');
    try {
      await accountApi.restoreAccount();
      setError('Account restored. Please log in again.');
      setDeletedEmail('');
    } catch (e: any) {
      setError(apiErrorDisplay(e));
    } finally { setLoading(false); }
  };

  // ── OAuth Choose Username (complete signup) ──
  const handleOauthChooseUsername = async () => {
    if (!username.trim()) { setError('Username is required.'); return; }
    if (username.length < 2 || username.length > 32) { setError('Username must be 2-32 characters.'); return; }
    if (!/^[a-z0-9_-]+$/.test(username)) { setError('Username may only contain lowercase letters, numbers, hyphens, underscores.'); return; }
    setLoading(true); setError('');
    try {
      const r = await oauthApi.completeSignup(tempToken, username.trim());
      setTokens(r.access_token, r.refresh_token);
      setIsNewUser(true);
      setPhase('first-session');
    } catch (e: any) {
      setError(apiErrorDisplay(e));
    } finally { setLoading(false); }
  };

  // ── Email Signup — now expects { status: "pending" or "active" } ──
  const handleEmailSignup = async () => {
    if (!email.trim() || !password.trim()) { setError('Email and password required.'); return; }
    if (!username.trim()) { setError('Username is required.'); return; }
    if (username.length < 2 || username.length > 32) { setError('Username must be 2-32 characters.'); return; }
    if (!/^[a-z0-9_-]+$/.test(username)) { setError('Username may only contain lowercase letters, numbers, hyphens, underscores.'); return; }
    if (password.length < 8) { setError('Password must be at least 8 characters.'); return; }
    if (!inviteCode.trim()) { setError('Invite code is required.'); return; }
    setLoading(true); setError('');
    try {
      const { publicKeyHex } = await generateSigningKey(password);
      const r = await api<{ status: string; code?: string; access_token?: string; refresh_token?: string }>('/api/auth/signup', {
        method: 'POST',
        body: JSON.stringify({
          username: username.trim(),
          email: email.trim(),
          password: password.trim(),
          public_key: publicKeyHex,
          captcha_token: captchaToken,
          invite_code: inviteCode.trim(),
        }),
      });
      if (r.status === 'pending') {
        if (r.code) {
          setDevVerificationCode(r.code);
        }
        setPhase('verify-email');
      } else if (r.access_token && r.refresh_token) {
        setTokens(r.access_token, r.refresh_token);
        setIsNewUser(true);
        setPhase('first-session');
      }
    } catch (e: any) {
      setError(apiErrorDisplay(e));
    } finally { setLoading(false); }
  };

  // ── Email Verification ──
  const handleVerifyEmail = async () => {
    if (!verificationCode.trim()) { setError('Enter your 6-digit verification code.'); return; }
    if (verificationCode.trim().length !== 6) { setError('Code must be 6 digits.'); return; }
    setLoading(true); setError('');
    try {
      const r = await api<{ access_token: string; refresh_token: string }>('/api/auth/verify-email', {
        method: 'POST',
        body: JSON.stringify({ email: email.trim(), code: verificationCode.trim() }),
      });
      setTokens(r.access_token, r.refresh_token);
      setIsNewUser(true);
      setPhase('first-session');
    } catch (e: any) {
      const msg = typeof e === 'string' ? e : e.message || '';
      if (msg.includes('TOO_MANY_ATTEMPTS')) {
        setError('Too many attempts. Request a new code.');
      } else if (msg.includes('ACCOUNT_ALREADY_EXISTS')) {
        setError('An account with this email already exists.');
        setPhase('email-login');
      } else {
        setError(apiErrorDisplay(e));
      }
    } finally { setLoading(false); }
  };

  // ── Resend verification code ──
  const handleResendCode = async () => {
    if (!captchaToken) { setError('Please complete the captcha to resend.'); return; }
    setLoading(true); setError('');
    try {
      const { publicKeyHex } = await generateSigningKey(password);
      const r = await api<{ status: string; code?: string }>('/api/auth/signup', {
        method: 'POST',
        body: JSON.stringify({
          username: username.trim(),
          email: email.trim(),
          password: password.trim(),
          public_key: publicKeyHex,
          captcha_token: captchaToken,
        }),
      });
      setVerificationCode('');
      if (r.code) {
        setDevVerificationCode(r.code);
        setError('New code generated (shown above)');
      } else {
        setError('A new code has been sent to your email.');
      }
    } catch (e: any) {
      setError(apiErrorDisplay(e));
    } finally { setLoading(false); }
  };

  // ── OAuth Signup ──
  const handleOauthSignup = async (platform: OAuthPlatform, instance?: string) => {
    setLoading(true); setError('');
    setOauthPlatform(platform);
    try {
      sessionStorage.setItem('oauth_signup_pending', 'true');
      sessionStorage.setItem('oauth_method', platform);
      if (instance) sessionStorage.setItem('oauth_instance', instance);

      const result = platform === 'bluesky'
        ? await oauthApi.blueskySignup()
        : await oauthApi.mastodonSignup(instance || '');
      window.location.href = result.url;
    } catch (e: any) {
      setError(apiErrorDisplay(e));
      setLoading(false);
    }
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
      setPhase('first-session');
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
      setError(apiErrorDisplay(e));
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
      setError(apiErrorDisplay(e));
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
      const result = await accountApi.linkWithCredentials({
        provider: 'fediverse',
        identifier: email.trim(),
        password,
        instance: instanceUrl.trim(),
      });
      if (result.access_token && result.refresh_token) {
        setTokens(result.access_token, result.refresh_token);
        setIsNewUser(true);
      }
      setPhase('first-session');
    } catch (e: any) {
      setError(e.message || 'Failed to link account');
    } finally {
      setLoading(false);
    }
  };

  // ── Account Setup Complete → boot, then feed ──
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
    setPhase('boot');
  };

  // ── Onboarding Complete → profile setup, then boot ──
  const handleOnboardingDone = () => {
    if (selectedInterests.length < 3) return;
    console.log('Selected interests:', selectedInterests);
    localStorage.setItem('bytescape_interests', JSON.stringify(selectedInterests));
    setPhase('setup');
  };

  // ── First Session: Connect / Import / Interests ──
  const handleFirstSessionChoice = (choice: 'connect' | 'import' | 'interests') => {
    if (choice === 'connect') {
      setPhase('connect-walkthrough');
    } else if (choice === 'import') {
      setPhase('import-walkthrough');
    } else {
      setPhase('onboarding');
    }
  };

  // ── Phase: Boot ──
  if (phase === 'boot') return <BootErrorBoundary><TerminalBoot onComplete={handleBootDone} /></BootErrorBoundary>;

  // ── Phase: Welcome ──
  if (phase === 'welcome') return <TerminalMenu title="Welcome to Bytescape" options={welcomeOptions} onSelect={handleWelcomeSelect} />;

  // ── Phase: First Session (3-path choice) ──
  if (phase === 'first-session') {
    const connectedPlatform = localStorage.getItem('last_linked_provider') || '';
    return (
      <div className="fullscreen" style={{ overflowY: 'auto', padding: '20px 16px' }}>
        <div className="terminal-title" style={{ marginBottom: 8 }}>Welcome to Bytescape</div>
        <p style={{ color: 'var(--text-muted)', fontSize: 14, marginBottom: 24, textAlign: 'center' }}>
          Let's set up your feed. Choose how you'd like to start.
        </p>

        <div style={{ display: 'flex', flexDirection: 'column', gap: 16, maxWidth: 480, margin: '0 auto' }}>
          {/* Card A: Connect accounts */}
          <div style={{ border: '2px solid var(--accent)', borderRadius: 8, padding: 20, background: 'var(--surface-secondary)' }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
              <span style={{ fontSize: 24 }}>🔗</span>
              <span style={{ fontFamily: 'var(--font-retro)', fontSize: 16, color: 'var(--text-primary)' }}>Connect your fediverse accounts</span>
              <span style={{ background: 'var(--accent)', color: '#000', fontSize: 11, padding: '2px 8px', borderRadius: 4, fontWeight: 600, marginLeft: 'auto' }}>INSTANT</span>
            </div>
            <p style={{ color: 'var(--text-muted)', fontSize: 13, marginBottom: 12 }}>
              {connectedPlatform
                ? `${connectedPlatform} connected ✓ Link more accounts to populate your feed instantly.`
                : 'Link your Mastodon, Bluesky, Lemmy, or Reddit account. Your feed is populated instantly.'}
            </p>
            <div style={{ display: 'flex', gap: 8, marginBottom: 12 }}>
              <span style={{ fontSize: 18, opacity: 0.7 }} title="Mastodon">🐘</span>
              <span style={{ fontSize: 18, opacity: 0.7 }} title="Bluesky">🦋</span>
              <span style={{ fontSize: 18, opacity: 0.7 }} title="Lemmy">🦊</span>
              <span style={{ fontSize: 18, opacity: 0.7 }} title="Reddit">🟠</span>
            </div>
            <button className="btn" style={{ background: 'var(--accent)', color: '#000', border: 'none', fontWeight: 600 }} onClick={() => handleFirstSessionChoice('connect')}>
              {connectedPlatform ? 'Connect another account' : 'Connect account'}
            </button>
          </div>

          {/* Card B: Import archive */}
          <div style={{ border: '1px solid var(--text-muted)', borderRadius: 8, padding: 20, background: 'var(--surface-secondary)' }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
              <span style={{ fontSize: 24 }}>📦</span>
              <span style={{ fontFamily: 'var(--font-retro)', fontSize: 16, color: 'var(--text-primary)' }}>Bring your Facebook and Instagram history</span>
              <span style={{ background: '#333', color: 'var(--text-muted)', fontSize: 11, padding: '2px 8px', borderRadius: 4, fontWeight: 600, marginLeft: 'auto' }}>2 MIN</span>
            </div>
            <p style={{ color: 'var(--text-muted)', fontSize: 13, marginBottom: 12 }}>
              Upload your data archive. Your posts, photos, and connections become part of your Bytescape feed.
            </p>
            <div style={{ display: 'flex', gap: 8, marginBottom: 12 }}>
              <span style={{ fontSize: 18, opacity: 0.7 }} title="Facebook">📘</span>
              <span style={{ fontSize: 18, opacity: 0.7 }} title="Instagram">📷</span>
            </div>
            <button className="btn" onClick={() => handleFirstSessionChoice('import')}>
              Import archive
            </button>
            <p style={{ color: 'var(--text-muted)', fontSize: 11, marginTop: 8, fontStyle: 'italic' }}>
              Takes 2 minutes to start. Facebook/Instagram archives take 1–2 days to prepare — we'll notify you when ready.
            </p>
          </div>

          {/* Card C: Pick interests */}
          <div style={{ border: '1px solid var(--border-color)', borderRadius: 8, padding: 20, background: 'var(--surface-secondary)' }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
              <span style={{ fontSize: 24 }}>⭐</span>
              <span style={{ fontFamily: 'var(--font-retro)', fontSize: 16, color: 'var(--text-primary)' }}>Discover something new</span>
              <span style={{ background: '#333', color: 'var(--text-muted)', fontSize: 11, padding: '2px 8px', borderRadius: 4, fontWeight: 600, marginLeft: 'auto' }}>30 SEC</span>
            </div>
            <p style={{ color: 'var(--text-muted)', fontSize: 13, marginBottom: 12 }}>
              Choose topics you're interested in and we'll fill your feed with relevant posts.
            </p>
            <button className="btn" style={{ background: 'transparent', border: '1px solid var(--text-muted)', color: 'var(--text-muted)' }} onClick={() => handleFirstSessionChoice('interests')}>
              Pick interests
            </button>
          </div>
        </div>

        <div style={{ textAlign: 'center', marginTop: 24 }}>
          <button className="btn-link" onClick={() => handleFirstSessionChoice('interests')} style={{ color: 'var(--text-muted)', fontSize: 13 }}>
            Skip for now
          </button>
        </div>
      </div>
    );
  }

  // ── Phase: Connect Walkthrough ──
  if (phase === 'connect-walkthrough') {
    const handleLinkMastodon = async () => {
      if (!linkInstance.trim()) { setLinkError('Instance URL is required.'); return; }
      setLoading(true); setLinkError('');
      try {
        sessionStorage.setItem('oauth_pending', 'true');
        sessionStorage.setItem('oauth_method', 'mastodon');
        sessionStorage.setItem('oauth_instance', linkInstance.trim());
        const result = await oauthApi.mastodonAuthorize(linkInstance.trim());
        window.location.href = result.url;
      } catch (e: any) { setLinkError(e.message || 'Failed to connect'); setLoading(false); }
    };

    const handleLinkFediverse = async () => {
      if (!linkInstance.trim() || !linkHandle.trim() || !linkPassword.trim()) {
        setLinkError('Instance, username, and password are required.');
        return;
      }
      setLoading(true); setLinkError('');
      try {
        const result = await accountApi.linkWithCredentials({
          provider: 'fediverse', identifier: linkHandle.trim(), password: linkPassword, instance: linkInstance.trim(),
        });
        if (result.access_token && result.refresh_token) { setTokens(result.access_token, result.refresh_token); }
        setLinkSuccess(`Linked ${linkHandle.trim()}!`);
        setLinkHandle(''); setLinkPassword(''); setLinkInstance('');
      } catch (e: any) { setLinkError(e.message || 'Failed to link account'); }
      finally { setLoading(false); }
    };

    return (
      <div className="fullscreen" style={{ overflowY: 'auto', padding: '20px 16px' }}>
        <div className="terminal-title" style={{ marginBottom: 8 }}>Connect your accounts</div>
        <p style={{ color: 'var(--text-muted)', fontSize: 14, marginBottom: 20, textAlign: 'center' }}>
          Link your accounts to instantly populate your feed.
        </p>

        {linkSuccess && (
          <div style={{ maxWidth: 480, margin: '0 auto 12px', padding: '10px 14px', background: 'rgba(76,175,80,0.1)', borderRadius: 6, color: '#4caf50', fontSize: 14 }}>
            ✅ {linkSuccess}
          </div>
        )}

        <div style={{ maxWidth: 480, margin: '0 auto' }}>
          {connectStep === 'choose' && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
              <button className="btn" style={{ background: 'var(--accent)', color: '#000', border: 'none', fontWeight: 600, textAlign: 'left', padding: '12px 16px' }} onClick={() => { setLinkError(''); handleBlueskyOAuth(); }}>
                🦋 Bluesky — OAuth login
              </button>
              <button className="btn" style={{ background: '#6364ff', color: '#fff', border: 'none', fontWeight: 600, textAlign: 'left', padding: '12px 16px' }} onClick={() => { setLinkError(''); setConnectStep('mastodon'); }}>
                🐘 Mastodon — OAuth login
              </button>
              <button className="btn" style={{ textAlign: 'left', padding: '12px 16px' }} onClick={() => { setLinkError(''); setConnectStep('fediverse'); }}>
                🌐 Lemmy / Pixelfed / other — enter credentials
              </button>
            </div>
          )}

          {connectStep === 'mastodon' && (
            <div className="link-form">
              <h3 className="link-form-title">🐘 Link Mastodon</h3>
              <p className="link-form-help">Enter your Mastodon instance URL. You'll be redirected to log in and authorize.</p>
              <div className="form-group">
                <label>Instance URL</label>
                <input className="input-field" placeholder="mastodon.social" value={linkInstance} onChange={e => setLinkInstance(e.target.value)} onKeyDown={e => e.key === 'Enter' && handleLinkMastodon()} />
              </div>
              {linkError && <div className="error-text">{'>'} {linkError}</div>}
              <div style={{ display: 'flex', gap: 8, marginTop: 12 }}>
                <button className="btn" onClick={handleLinkMastodon} disabled={loading}>{loading ? 'Connecting...' : 'Continue'}</button>
                <button className="btn" onClick={() => { setConnectStep('choose'); setLinkError(''); setLinkInstance(''); }}>Back</button>
              </div>
            </div>
          )}

          {connectStep === 'fediverse' && (
            <div className="link-form">
              <h3 className="link-form-title">🌐 Link Fediverse Account</h3>
              <p className="link-form-help">Enter your instance URL, username, and password to link your account.</p>
              <div className="form-group">
                <label>Instance URL</label>
                <input className="input-field" placeholder="lemmy.world" value={linkInstance} onChange={e => setLinkInstance(e.target.value)} />
              </div>
              <div className="form-group">
                <label>Username or Email</label>
                <input className="input-field" placeholder="your_username" value={linkHandle} onChange={e => setLinkHandle(e.target.value)} />
              </div>
              <div className="form-group">
                <label>Password</label>
                <input className="input-field" type="password" placeholder="Your password" value={linkPassword} onChange={e => setLinkPassword(e.target.value)} />
              </div>
              {linkError && <div className="error-text">{'>'} {linkError}</div>}
              <div style={{ display: 'flex', gap: 8, marginTop: 12 }}>
                <button className="btn" onClick={handleLinkFediverse} disabled={loading}>{loading ? 'Linking...' : 'Link Account'}</button>
                <button className="btn" onClick={() => { setConnectStep('choose'); setLinkError(''); setLinkHandle(''); setLinkPassword(''); setLinkInstance(''); }}>Back</button>
              </div>
            </div>
          )}
        </div>

        <div style={{ textAlign: 'center', marginTop: 16 }}>
          <button className="btn-link" onClick={() => setPhase('first-session')} style={{ color: 'var(--text-muted)', fontSize: 13 }}>
            ← Back
          </button>
          <span style={{ color: 'var(--text-muted)', fontSize: 13, margin: '0 12px' }}>|</span>
          <button className="btn-link" onClick={() => setPhase('onboarding')} style={{ color: 'var(--text-muted)', fontSize: 13 }}>
            Continue without linking more →
          </button>
        </div>
      </div>
    );
  }

  // ── Phase: Import Walkthrough ──
  if (phase === 'import-walkthrough') {
    const handleImportUpload = async () => {
      if (!importFile) return;
      setImportStep('processing');
      setImportPhase('Starting...');
      setTerminalPosts([]);
      setTerminalImages([]);
      setTerminalVideos([]);
      setTerminalTrackers([]);
      setPostCount(0);
      setImageCount(0);
      setVideoCount(0);
      setTrackerCount(0);
      setImportResult(null);

      try {
        const result = await importApi.uploadStream(importFile, (event) => {
          if (event.type === 'phase') {
            const labels: Record<string, string> = {
              scanning_archive: event.progress ? `Scanning archive... ${event.progress}/${event.total || 0}` : 'Scanning archive...',
              archive_scanned: `Archive scanned: ${event.media_count || 0} media, ${event.html_files || 0} HTML, ${event.json_files || 0} JSON`,
              extracting_media: 'Extracting referenced media...',
              parsing_posts: `Parsing posts... ${event.total || 0} files`,
              deduplicating: 'Removing duplicates...',
              inserting: 'Inserting into database...',
            };
            setImportPhase(labels[event.phase] || event.phase);
          } else if (event.type === 'media') {
            if (event.category === 'video') {
              setTerminalVideos(prev => [...prev.slice(-50), `  ${event.filename}`]);
              setVideoCount(c => c + 1);
            } else {
              setTerminalImages(prev => [...prev.slice(-50), `  ${event.filename}`]);
              setImageCount(c => c + 1);
            }
          } else if (event.type === 'post') {
            const title = event.title || '(no text)';
            const date = event.timestamp ? new Date(event.timestamp).toLocaleDateString() : '';
            setTerminalPosts(prev => [...prev.slice(-50), `  [${date}] ${title}${event.media_count > 0 ? ` (${event.media_count} media)` : ''}`]);
            setPostCount(c => c + 1);
          } else if (event.type === 'tracker') {
            setTerminalTrackers(prev => [...prev.slice(-50), `  ${event.category}: ${event.filename}`]);
            setTrackerCount(c => c + 1);
          } else if (event.type === 'error') {
            setTerminalPosts(prev => [...prev.slice(-20), `  [ERROR] ${event.message}`]);
          }
        });
        setImportResult({ imported: result.imported, errors: result.errors, session_id: result.session_id, source: result.source });
        setImportPhase('Complete');
        if (result.imported > 0 && result.session_id) {
          setPhase('import-results');
          return;
        }
      } catch (e: any) {
        setImportResult({ imported: 0, errors: [e.message || 'Upload failed'] });
        setImportPhase('Failed');
      }
    };

    const TerminalWindow = ({ title, items, count, color }: { title: string; items: string[]; count: number; color: string }) => (
      <div style={{
        border: '1px solid var(--border-color)',
        borderRadius: 4,
        background: 'rgba(0,0,0,0.4)',
        overflow: 'hidden',
        flex: 1,
        minWidth: 0,
        display: 'flex',
        flexDirection: 'column',
        minHeight: 200,
      }}>
        <div style={{
          padding: '8px 12px',
          borderBottom: '1px solid var(--border-color)',
          fontSize: 12,
          fontFamily: 'var(--font-mono, monospace)',
          color,
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          background: 'rgba(0,0,0,0.3)',
        }}>
          <span>{title}</span>
          <span style={{ color: 'var(--text-muted)' }}>{count}</span>
        </div>
        <div style={{
          padding: '10px 12px',
          fontSize: 12,
          fontFamily: 'var(--font-mono, monospace)',
          color: 'var(--text-muted)',
          overflowY: 'auto',
          flex: 1,
          maxHeight: 300,
          lineHeight: 1.5,
        }}>
          {items.length === 0 ? (
            <span className="terminal-spinner">▋</span>
          ) : (
            items.map((item, i) => <div key={i} style={{ color: i === items.length - 1 ? color : undefined }}>{item}</div>)
          )}
        </div>
      </div>
    );

    const handleDrop = (e: React.DragEvent) => {
      e.preventDefault();
      setDragOver(false);
      const file = e.dataTransfer.files?.[0];
      if (file && file.name.endsWith('.zip')) {
        setImportFile(file);
      }
    };

    // All Meta platforms use the same DYI flow
    const metaDyiLink = 'https://accountscenter.facebook.com/info_and_permissions/dyi';

    const platformGuides: Record<string, { name: string; icon: string; steps: string[] }> = {
      facebook: {
        name: 'Facebook',
        icon: '📘',
        steps: [
          'Click "Create export" on the Meta Accounts Center page.',
          'Choose the Facebook profile you want to export.',
          'Click "Export to device".',
          'Set Date Range to "All time".',
          'Set Format to "JSON" (recommended for best import fidelity — HTML also works but JSON is more reliable).',
          'Set Media quality to "High".',
          'Click "Start export". You\'ll get an email when your archive is ready to download.',
        ],
      },
      instagram: {
        name: 'Instagram',
        icon: '📷',
        steps: [
          'Click "Create export" on the Meta Accounts Center page.',
          'Choose the Instagram profile you want to export.',
          'Click "Export to device".',
          'Set Date Range to "All time".',
          'Set Format to "JSON" (recommended for best import fidelity — HTML also works but JSON is more reliable).',
          'Set Media quality to "High".',
          'Click "Start export". You\'ll get an email when your archive is ready to download.',
        ],
      },
      threads: {
        name: 'Threads',
        icon: '🧵',
        steps: [
          'Click "Create export" on the Meta Accounts Center page.',
          'Choose the Threads profile you want to export.',
          'Click "Export to device".',
          'Set Date Range to "All time".',
          'Set Format to "JSON" (recommended for best import fidelity — HTML also works but JSON is more reliable).',
          'Set Media quality to "High".',
          'Click "Start export". You\'ll get an email when your archive is ready to download.',
        ],
      },
    };

    const uploadArea = (
      <div
        style={{
          border: dragOver ? '2px solid var(--accent)' : '2px dashed var(--border-color)',
          borderRadius: 8,
          padding: 24,
          textAlign: 'center',
          marginBottom: 16,
          transition: 'border-color 0.2s',
          background: dragOver ? 'rgba(0,255,65,0.05)' : 'transparent',
        }}
        onDragOver={(e) => { e.preventDefault(); setDragOver(true); }}
        onDragLeave={() => setDragOver(false)}
        onDrop={handleDrop}
      >
        <p style={{ color: 'var(--text-muted)', fontSize: 13, marginBottom: 12 }}>
          Drag your ZIP file here, or browse:
        </p>
        <input type="file" accept=".zip" style={{ fontSize: 14, marginBottom: 12 }} onChange={e => setImportFile(e.target.files?.[0] || null)} disabled={importing} />
        <br />
        <button className="btn" onClick={handleImportUpload} disabled={!importFile || importing} style={{ background: 'var(--accent)', color: '#000', border: 'none', fontWeight: 600 }}>
          {importing ? 'Importing...' : 'Upload Archive'}
        </button>
      </div>
    );

    const resultArea = importResult && (
      <div style={{ border: '1px solid var(--accent)', borderRadius: 8, padding: 16, marginBottom: 16, background: 'var(--surface-secondary)' }}>
        {importResult.imported > 0
          ? <p style={{ color: '#4caf50', fontSize: 14, margin: 0 }}>✅ Imported {importResult.imported} items!</p>
          : <p style={{ color: 'var(--danger)', fontSize: 14, margin: 0 }}>❌ Import failed</p>
        }
        {importResult.errors.length > 0 && (
          <ul style={{ color: 'var(--danger)', fontSize: 12, paddingLeft: 16, margin: '8px 0 0' }}>
            {importResult.errors.slice(0, 3).map((err, i) => <li key={i}>{err}</li>)}
          </ul>
        )}
      </div>
    );

    const continueButtons = (
      <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        {importResult && importResult.imported > 0 && (
          <button className="btn" style={{ background: 'var(--accent)', color: '#000', border: 'none', fontWeight: 600 }} onClick={() => setPhase('onboarding')}>
            Continue to interests →
          </button>
        )}
        {importResult && importResult.imported === 0 && (
          <button className="btn" onClick={() => setPhase('onboarding')}>
            Continue without importing →
          </button>
        )}
      </div>
    );

    return (
      <div className="fullscreen" style={{ overflowY: 'auto', padding: '20px 16px' }}>
        <div className="terminal-title" style={{ marginBottom: 8 }}>Bring your history with you</div>
        <p style={{ color: 'var(--text-muted)', fontSize: 14, marginBottom: 20, textAlign: 'center' }}>
          Import your data archive from Meta platforms.
        </p>

        <div style={{ maxWidth: 1200, margin: '0 auto', width: '100%' }}>
          {/* ── Entry: 3 options ── */}
          {importStep === 'entry' && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
              <button className="btn" style={{ background: 'var(--accent)', color: '#000', border: 'none', fontWeight: 600, textAlign: 'left', padding: '12px 16px' }} onClick={() => setImportStep('upload')}>
                📦 I have my archive — upload it now
              </button>
              <button className="btn" style={{ textAlign: 'left', padding: '12px 16px' }} onClick={() => setImportStep('guide')}>
                🧭 Guide me through requesting my data
              </button>
              <button className="btn" style={{ textAlign: 'left', padding: '12px 16px' }} onClick={() => setPhase('connect-walkthrough')}>
                🔗 Connect an account instead (instant)
              </button>
            </div>
          )}

          {/* ── Upload step ── */}
          {importStep === 'upload' && (
            <>
              {uploadArea}
              {resultArea}
              {continueButtons}
              {!importResult && (
                <button className="btn-link" onClick={() => setImportStep('entry')} style={{ color: 'var(--text-muted)', fontSize: 13, textAlign: 'center', marginTop: 8 }}>
                  ← Back
                </button>
              )}
            </>
          )}

          {/* ── Guide: platform picker ── */}
          {importStep === 'guide' && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
              <p style={{ color: 'var(--text-muted)', fontSize: 13, marginBottom: 4 }}>Which platform do you want to import from?</p>
              <button className="btn" style={{ textAlign: 'left', padding: '12px 16px' }} onClick={() => { setGuidePlatform('facebook'); setGuideStep(0); setImportStep('guide-platform'); }}>
                📘 Facebook
              </button>
              <button className="btn" style={{ textAlign: 'left', padding: '12px 16px' }} onClick={() => { setGuidePlatform('instagram'); setGuideStep(0); setImportStep('guide-platform'); }}>
                📷 Instagram
              </button>
              <button className="btn" style={{ textAlign: 'left', padding: '12px 16px' }} onClick={() => { setGuidePlatform('threads'); setGuideStep(0); setImportStep('guide-platform'); }}>
                🧵 Threads
              </button>
              <button className="btn-link" onClick={() => setImportStep('entry')} style={{ color: 'var(--text-muted)', fontSize: 13, textAlign: 'center' }}>
                ← Back
              </button>
            </div>
          )}

          {/* ── Guide: step-by-step walkthrough ── */}
          {importStep === 'guide-platform' && guidePlatform && platformGuides[guidePlatform] && (
            <div>
              {guideStep === 0 && (
                <div style={{ textAlign: 'center', marginBottom: 16 }}>
                  <a
                    href={metaDyiLink}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="btn"
                    style={{ background: 'var(--accent)', color: '#000', border: 'none', fontWeight: 600, display: 'inline-block', textDecoration: 'none', padding: '12px 24px' }}
                  >
                    Open Meta Accounts Center →
                  </a>
                  <p style={{ color: 'var(--text-muted)', fontSize: 12, marginTop: 8 }}>
                    Opens in a new tab. Follow the steps below.
                  </p>
                </div>
              )}

              <div style={{ border: '1px solid var(--border-color)', borderRadius: 8, padding: 16, marginBottom: 16, background: 'var(--surface-secondary)' }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 12 }}>
                  <span style={{ fontSize: 20 }}>{platformGuides[guidePlatform].icon}</span>
                  <span style={{ fontFamily: 'var(--font-retro)', fontSize: 14 }}>{platformGuides[guidePlatform].name} — Step {guideStep + 1} of {platformGuides[guidePlatform].steps.length}</span>
                </div>
                <p style={{ color: 'var(--text)', fontSize: 14, margin: 0, lineHeight: 1.5 }}>
                  {platformGuides[guidePlatform].steps[guideStep]}
                </p>
              </div>

              {/* Progress dots */}
              <div style={{ display: 'flex', gap: 6, justifyContent: 'center', marginBottom: 16 }}>
                {platformGuides[guidePlatform].steps.map((_, i) => (
                  <div key={i} style={{
                    width: 8, height: 8, borderRadius: '50%',
                    background: i === guideStep ? 'var(--accent)' : i < guideStep ? 'var(--accent)' : 'var(--border-color)',
                    opacity: i < guideStep ? 0.5 : 1,
                  }} />
                ))}
              </div>

              <div style={{ display: 'flex', gap: 8, justifyContent: 'center' }}>
                {guideStep < platformGuides[guidePlatform].steps.length - 1 ? (
                  <>
                    <button className="btn" onClick={() => setGuideStep(guideStep + 1)}>Done — Next →</button>
                    <button className="btn-link" onClick={() => guideStep > 0 ? setGuideStep(guideStep - 1) : setImportStep('guide')} style={{ color: 'var(--text-muted)', fontSize: 13 }}>
                      ← Back
                    </button>
                  </>
                ) : (
                  <>
                    <button className="btn" style={{ background: 'var(--accent)', color: '#000', border: 'none', fontWeight: 600 }} onClick={() => { setImportStep('waiting'); setGuidePlatform(null); }}>
                      I've started my export — wait for archive →
                    </button>
                    <button className="btn-link" onClick={() => { setImportStep('upload'); setGuidePlatform(null); }} style={{ color: 'var(--text-muted)', fontSize: 13 }}>
                      I already have my file →
                    </button>
                  </>
                )}
              </div>
            </div>
          )}

          {/* ── Waiting for archive ── */}
          {importStep === 'waiting' && (
            <>
              <div style={{ border: '1px solid var(--border-color)', borderRadius: 8, padding: 16, marginBottom: 16, background: 'var(--surface-secondary)', textAlign: 'center' }}>
                <p style={{ fontSize: 14, margin: '0 0 8px' }}>⏳ Your archive is being prepared</p>
                <p style={{ color: 'var(--text-muted)', fontSize: 13, margin: 0 }}>
                  Meta will email you when your archive is ready to download. This usually takes 1–2 days.
                </p>
              </div>
              <p style={{ color: 'var(--text-muted)', fontSize: 13, textAlign: 'center', marginBottom: 12 }}>
                When you have the ZIP file, upload it here:
              </p>
              {uploadArea}
              {resultArea}
              {continueButtons}
              <button className="btn-link" onClick={() => setPhase('onboarding')} style={{ color: 'var(--text-muted)', fontSize: 13, textAlign: 'center', marginTop: 8 }}>
                Continue without importing for now →
              </button>
            </>
          )}

          {/* ── Processing: real-time terminal display ── */}
          {importStep === 'processing' && (
            <div style={{ width: '100%' }}>
              <div style={{ textAlign: 'center', marginBottom: 16 }}>
                <div style={{
                  fontFamily: 'var(--font-mono, monospace)',
                  fontSize: 14,
                  color: importPhase === 'Complete' ? '#4caf50' : importPhase === 'Failed' ? 'var(--danger)' : 'var(--accent)',
                }}>
                  {importPhase === 'Complete' ? '✅ ' : importPhase === 'Failed' ? '❌ ' : '> '}{importPhase}
                </div>
                {(importPhase !== 'Complete' && importPhase !== 'Failed') && (
                  <div style={{ marginTop: 8, height: 3, background: 'var(--border-color)', borderRadius: 2, overflow: 'hidden' }}>
                    <div style={{
                      height: '100%',
                      background: 'var(--accent)',
                      width: '30%',
                      animation: 'pulse 1.5s ease-in-out infinite',
                    }} />
                  </div>
                )}
              </div>

              <div style={{ display: 'flex', flexDirection: 'column', gap: 12, marginBottom: 16, width: '100%' }}>
                <div style={{ display: 'flex', gap: 12, width: '100%' }}>
                  <TerminalWindow title="POSTS" items={terminalPosts} count={postCount} color="var(--accent)" />
                  <TerminalWindow title="IMAGES" items={terminalImages} count={imageCount} color="#4fc3f7" />
                </div>
                <div style={{ display: 'flex', gap: 12, width: '100%' }}>
                  <TerminalWindow title="VIDEOS" items={terminalVideos} count={videoCount} color="#ff9800" />
                  <TerminalWindow title="TRACKERS" items={terminalTrackers} count={trackerCount} color="#e91e63" />
                </div>
              </div>

              {importResult && (
                <>
                  {resultArea}
                  {continueButtons}
                  <button className="btn-link" onClick={() => setImportStep('entry')} style={{ color: 'var(--text-muted)', fontSize: 13, textAlign: 'center', marginTop: 8 }}>
                    ← Upload another archive
                  </button>
                </>
              )}
            </div>
          )}
        </div>

        <div style={{ textAlign: 'center', marginTop: 16 }}>
          <button className="btn-link" onClick={() => setPhase('first-session')} style={{ color: 'var(--text-muted)', fontSize: 13 }}>
            ← Back to start
          </button>
        </div>
      </div>
    );
  }

  // ── Phase: Import Results ──
  if (phase === 'import-results') {
    if (!importResult || !importResult.session_id) {
      return (
        <div className="fullscreen" style={{ padding: '20px 16px', textAlign: 'center' }}>
          <div className="terminal-title" style={{ marginBottom: 8 }}>Import Results</div>
          <p style={{ color: 'var(--text-muted)', fontSize: 13 }}>
            No import data available. Please import your archive first.
          </p>
          <button className="btn" onClick={() => setPhase('import-walkthrough')} style={{ marginTop: 16 }}>
            Try importing again
          </button>
        </div>
      );
    }
    return (
      <ImportResults
        sessionId={importResult.session_id}
        importedCount={importResult.imported}
        source={importResult.source || ''}
        onContinue={() => setPhase('onboarding')}
      />
    );
  }

  // ── Phase: Method Selection ──
  if (phase === 'method') {
    const filteredOptions = LOCALHOST_MODE
      ? methodOptions.filter(o => o.id === 'email')
      : methodOptions;
    return (
      <div className="fullscreen">
        <TerminalMenu title="Select login method" options={filteredOptions} onSelect={handleMethodSelect} onBack={() => setPhase('welcome')} />
      </div>
    );
  }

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
        {deletedEmail && (
          <button className="btn btn-block" onClick={handleRestoreFromLogin} disabled={loading} style={{ marginTop: 8, background: 'var(--danger)', color: '#fff', border: 'none' }}>
            {loading ? '> RESTORING...' : '> RESTORE ACCOUNT'}
          </button>
        )}
        <button className="btn btn-block" onClick={handleEmailLogin} disabled={loading} style={{ marginTop: 8 }}>{loading ? '> SIGNING IN...' : '> SIGN IN'}</button>
        <button className="btn-link" onClick={() => { setPhase('welcome'); setError(''); setDeletedEmail(''); }} style={{ marginTop: 8 }}>← Back</button>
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
        <label>Invite Code</label>
        <input className="input-field" placeholder="XXXX-XXXX" value={inviteCode} onChange={e => setInviteCode(e.target.value.toUpperCase())} onKeyDown={e => e.key === 'Enter' && handleEmailSignup()} />
        <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>Signup requires an invite code. Get one from the admin.</div>
        {error && <div className="error-text">{'>'} {error}</div>}
        <button className="btn btn-block" onClick={handleEmailSignup} disabled={loading} style={{ marginTop: 8 }}>{loading ? '> CREATING...' : '> CREATE ACCOUNT'}</button>
        <button className="btn-link" onClick={() => { setPhase('welcome'); setError(''); setCaptchaToken(''); captchaRef.current?.resetCaptcha(); }} style={{ marginTop: 8 }}>← Back</button>
      </div>
    </div>
  );

  // ── Phase: Verify Email ──
  if (phase === 'verify-email') return (
    <div className="fullscreen">
      <div className="terminal-title">VERIFY EMAIL</div>
      <div className="form-group" style={{ textAlign: 'center' }}>
        <p style={{ color: 'var(--text-muted)', marginBottom: 16 }}>
          {devVerificationCode ? (
            <>
              <strong style={{ color: 'var(--accent)' }}>Dev mode:</strong> your code is{' '}
              <strong style={{ color: 'var(--accent)', fontSize: 28, letterSpacing: 6 }}>{devVerificationCode}</strong>
            </>
          ) : (
            <>Check your email — we sent a 6-digit code to <strong style={{ color: 'var(--text-primary)' }}>{email}</strong></>
          )}
        </p>
        <label>Verification Code</label>
        <input
          className="input-field"
          type="text"
          inputMode="numeric"
          placeholder="000000"
          maxLength={6}
          value={verificationCode}
          onChange={e => setVerificationCode(e.target.value.replace(/[^0-9]/g, '').slice(0, 6))}
          onKeyDown={e => e.key === 'Enter' && handleVerifyEmail()}
          style={{ textAlign: 'center', fontSize: 24, letterSpacing: 8, fontFamily: 'var(--font-mono)', maxWidth: 200, margin: '0 auto' }}
        />
        <div style={{ fontSize: 12, color: 'var(--text-muted)', marginTop: 8 }}>Enter the 6-digit code {devVerificationCode ? 'above' : 'from your email'}</div>
        {error && <div className="error-text" style={{ marginTop: 12 }}>{'>'} {error}</div>}
        <button className="btn btn-block" onClick={handleVerifyEmail} disabled={loading || verificationCode.length !== 6} style={{ marginTop: 16 }}>
          {loading ? '> VERIFYING...' : '> VERIFY EMAIL'}
        </button>
        <button className="btn-link" onClick={handleResendCode} disabled={loading} style={{ marginTop: 8 }}>
          {loading ? 'Sending...' : 'Resend code'}
        </button>
        <button className="btn-link" onClick={() => { setPhase('welcome'); setError(''); }} style={{ marginTop: 4 }}>← Back</button>
      </div>
    </div>
  );

  // ── Phase: OAuth Signup (create account with Bluesky/Mastodon) ──
  if (phase === 'oauth-signup') return (
    <div className="fullscreen">
      <div className="terminal-title">CREATE WITH OAUTH</div>
      <div className="form-group">
        <p style={{ color: 'var(--text-muted)', marginBottom: 16 }}>
          Choose a platform to create your Bytescape account.
        </p>
        <button className="btn btn-block" onClick={() => handleOauthSignup('bluesky')} disabled={loading} style={{ marginBottom: 8 }}>
          {loading && oauthPlatform === 'bluesky' ? '> CONNECTING...' : '> CREATE WITH BLUESKY'}
        </button>
        <div style={{ marginBottom: 8 }}>
          <label style={{ fontSize: 12, color: 'var(--text-muted)' }}>Mastodon Instance (optional)</label>
          <input className="input-field" placeholder="mastodon.social" value={instanceUrl} onChange={e => setInstanceUrl(e.target.value)} />
        </div>
        <button className="btn btn-block" onClick={() => handleOauthSignup('mastodon', instanceUrl || undefined)} disabled={loading} style={{ marginBottom: 8 }}>
          {loading && oauthPlatform === 'mastodon' ? '> CONNECTING...' : '> CREATE WITH MASTODON'}
        </button>
        {error && <div className="error-text">{'>'} {error}</div>}
        <button className="btn-link" onClick={() => { setPhase('welcome'); setError(''); }} style={{ marginTop: 8 }}>← Back</button>
      </div>
    </div>
  );

  // ── Phase: OAuth Choose Username ──
  if (phase === 'oauth-choose-username') return (
    <div className="fullscreen">
      <div className="terminal-title">CHOOSE USERNAME</div>
      <div className="form-group">
        <p style={{ color: 'var(--text-muted)', marginBottom: 16 }}>
          Your Bytescape account is almost ready. Pick a username.
        </p>
        <label>Username</label>
        <input
          className="input-field"
          placeholder="your_handle"
          value={username}
          onChange={e => setUsername(e.target.value.toLowerCase().replace(/[^a-z0-9_-]/g, ''))}
          onKeyDown={e => e.key === 'Enter' && handleOauthChooseUsername()}
        />
        <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>Letters, numbers, hyphens, underscores only. 2-32 characters.</div>
        {error && <div className="error-text" style={{ marginTop: 12 }}>{'>'} {error}</div>}
        <button className="btn btn-block" onClick={handleOauthChooseUsername} disabled={loading || !username.trim()} style={{ marginTop: 16 }}>
          {loading ? '> CREATING...' : '> COMPLETE SIGNUP'}
        </button>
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
  if (phase === 'setup') return <AccountSetup onComplete={handleSetupComplete} onSkip={() => setPhase('boot')} />;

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
                        key={`${interest.id}-${isSelected ? 'on' : 'off'}`}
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
          {selectedInterests.length < 3
            ? `Pick at least 3 interests (${selectedInterests.length}/3)`
            : `${selectedInterests.length} of ${TOTAL_INTERESTS} selected`}
        </span>
        {selectedInterests.length < 3 ? (
          <button className="btn" disabled style={{ marginLeft: 16, opacity: 0.4, cursor: 'not-allowed' }}>
            Pick at least 3
          </button>
        ) : (
          <button className="btn" onClick={handleOnboardingDone} style={{ marginLeft: 16 }}>
            {`> FOLLOW ${selectedInterests.length} INTERESTS`}
          </button>
        )}
      </div>
    </div>
  );

  // ── Phase: Done (should be handled by parent) ──
  return null;
}

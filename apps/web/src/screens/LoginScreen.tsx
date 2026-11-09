import { useState } from 'react';
import { authApi, oauthApi, apiErrorDisplay, setTokens } from '../utils/api';
import { generateSigningKey } from '../utils/crypto';

interface Props {
  loading?: boolean;
}

type Mode = 'login' | 'signup';

/**
 * Multi-provider login — layout B (email-first for the migration crowd).
 *
 * Primary path: email + password (login / signup toggle) — the universal entry
 * for Facebook/Instagram refugees who have no Bluesky or Mastodon account.
 * Secondary paths: "or continue with" Bluesky (OAuth) and Mastodon/fediverse
 * (instance-agnostic OAuth). All three converge on the same account end-state.
 * A single shared invite-code field gates all paths.
 */
export default function LoginScreen({ loading: externalLoading }: Props) {
  const [invite, setInvite] = useState('');
  const [mode, setMode] = useState<Mode>('signup');
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);

  // Email fields
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [username, setUsername] = useState('');

  // Mastodon / fediverse
  const [instance, setInstance] = useState('');

  const ebusy = busy || externalLoading;

  const finish = (access: string, refresh: string, user?: string) => {
    setTokens(access, refresh);
    // Hand control back to the app shell (it re-checks session + onboarding).
    window.location.href = user ? `/?welcome=${encodeURIComponent(user)}` : '/';
  };

  const handleEmail = async (e: React.FormEvent) => {
    e.preventDefault();
    setError('');
    if (!invite.trim()) {
      setError('Invite code required');
      return;
    }
    setBusy(true);
    try {
      if (mode === 'login') {
        const res = await authApi.login(email.trim(), password);
        finish(res.access_token, res.refresh_token, res.username);
      } else {
        // Generate an Ed25519 signing key (public_key + encrypted private key).
        const { publicKeyHex, encryptedPrivateKey } = await generateSigningKey(password);
        const res = await authApi.signup({
          username: username.trim(),
          email: email.trim(),
          password,
          public_key: publicKeyHex,
          invite_code: invite.trim(),
        });
        if (res.status === 'active' && res.access_token && res.refresh_token) {
          // Stash the encrypted private key for the account (client-side custody).
          localStorage.setItem('bytescape_enc_privkey', encryptedPrivateKey);
          finish(res.access_token, res.refresh_token, res.username);
        } else {
          // Pending email verification — surface the code if SMTP is off.
          setBusy(false);
          setError(
            res.code
              ? `Verification code (SMTP not configured): ${res.code}`
              : 'Check your email for the verification code, then log in.',
          );
          setMode('login');
        }
      }
    } catch (err: any) {
      setError(apiErrorDisplay(err));
      setBusy(false);
    }
  };

  const handleBluesky = async () => {
    setError('');
    if (!invite.trim()) {
      setError('Invite code required');
      return;
    }
    setBusy(true);
    try {
      sessionStorage.setItem('oauth_signup_pending', 'true');
      sessionStorage.setItem('oauth_method', 'bluesky');
      const result = await oauthApi.blueskySignup(invite.trim());
      window.location.href = result.url;
    } catch (err: any) {
      setError(apiErrorDisplay(err));
      setBusy(false);
    }
  };

  const handleMastodon = async () => {
    setError('');
    if (!invite.trim()) {
      setError('Invite code required');
      return;
    }
    const raw = instance.trim();
    if (!raw) {
      setError('Enter your Mastodon instance (e.g. mastodon.social)');
      return;
    }
    setBusy(true);
    try {
      sessionStorage.setItem('oauth_signup_pending', 'true');
      sessionStorage.setItem('oauth_method', 'mastodon');
      // Accept a full @user@instance handle or a bare instance host.
      const host = raw.includes('@') ? raw.split('@').filter(Boolean).pop()! : raw;
      const result = await oauthApi.mastodonStart(host, invite.trim());
      window.location.href = result.url;
    } catch (err: any) {
      setError(apiErrorDisplay(err));
      setBusy(false);
    }
  };

  return (
    <div
      className="fullscreen"
      style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', flexDirection: 'column', padding: 24 }}
    >
      <div className="terminal-title" style={{ marginBottom: 4 }}>BYTESCAPE</div>
      <p style={{ color: 'var(--text-muted)', fontSize: 14, marginBottom: 24, fontFamily: 'var(--font-mono)' }}>
        your home on the open web
      </p>

      <div style={{ width: 300, maxWidth: '100%' }}>
        <input
          value={invite}
          onChange={(e) => setInvite(e.target.value)}
          placeholder="invite code"
          aria-label="Invite code"
          style={inputStyle}
        />

        <form onSubmit={handleEmail} style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
          {mode === 'signup' && (
            <input
              value={username}
              onChange={(e) => setUsername(e.target.value)}
              placeholder="username"
              aria-label="Username"
              autoComplete="username"
              style={inputStyle}
            />
          )}
          <input
            value={email}
            onChange={(e) => setEmail(e.target.value)}
            type="email"
            placeholder="email"
            aria-label="Email"
            autoComplete="email"
            style={inputStyle}
          />
          <input
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            type="password"
            placeholder="password"
            aria-label="Password"
            autoComplete={mode === 'signup' ? 'new-password' : 'current-password'}
            style={inputStyle}
          />
          <button type="submit" className="btn" disabled={ebusy} style={primaryBtnStyle}>
            {ebusy ? '> CONNECTING...' : mode === 'signup' ? 'Create account' : 'Log in'}
          </button>
        </form>

        <div style={{ textAlign: 'center', marginTop: 10, fontFamily: 'var(--font-mono)', fontSize: 13, color: 'var(--text-muted)' }}>
          {mode === 'signup' ? 'already have an account? ' : "don't have an account? "}
          <button
            type="button"
            onClick={() => { setMode(mode === 'signup' ? 'login' : 'signup'); setError(''); }}
            style={{ background: 'none', border: 'none', color: 'var(--accent)', cursor: 'pointer', fontFamily: 'inherit', fontSize: 13, textDecoration: 'underline' }}
          >
            {mode === 'signup' ? 'log in' : 'sign up'}
          </button>
        </div>

        {/* Secondary paths — the same end, for fediverse / Bluesky users. */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, margin: '22px 0 14px' }}>
          <div style={{ flex: 1, height: 1, background: 'var(--accent)', opacity: 0.35 }} />
          <span style={{ fontFamily: 'var(--font-mono)', fontSize: 11, color: 'var(--text-muted)' }}>or continue with</span>
          <div style={{ flex: 1, height: 1, background: 'var(--accent)', opacity: 0.35 }} />
        </div>

        <button type="button" className="btn" onClick={handleBluesky} disabled={ebusy} style={secondaryBtnStyle}>
          🦋  Bluesky
        </button>

        <div style={{ display: 'flex', gap: 8, marginTop: 10 }}>
          <input
            value={instance}
            onChange={(e) => setInstance(e.target.value)}
            placeholder="@you@instance or instance"
            aria-label="Fediverse instance"
            style={{ ...inputStyle, flex: 1, marginBottom: 0, textAlign: 'left' }}
          />
          <button type="button" className="btn" onClick={handleMastodon} disabled={ebusy} style={{ ...secondaryBtnStyle, marginTop: 0, whiteSpace: 'nowrap' }}>
            🐘  Fediverse
          </button>
        </div>
      </div>

      {error && (
        <div className="error-text" style={{ marginTop: 14, maxWidth: 320, textAlign: 'center' }}>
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
        no account? get one at bsky.social — or just sign up with email
      </a>
    </div>
  );
}

const inputStyle: React.CSSProperties = {
  background: 'rgba(0,0,0,0.4)',
  border: '1px solid var(--accent)',
  color: 'var(--text)',
  padding: '12px 16px',
  marginBottom: 10,
  fontFamily: 'var(--font-mono)',
  fontSize: 15,
  width: '100%',
  textAlign: 'center',
  boxSizing: 'border-box',
};

const primaryBtnStyle: React.CSSProperties = {
  background: 'var(--accent)',
  color: '#000',
  border: 'none',
  fontWeight: 600,
  fontSize: 16,
  padding: '13px 24px',
  fontFamily: 'var(--font-retro)',
  letterSpacing: 1,
  cursor: 'pointer',
};

const secondaryBtnStyle: React.CSSProperties = {
  ...primaryBtnStyle,
  background: 'transparent',
  color: 'var(--accent)',
  border: '1px solid var(--accent)',
  width: '100%',
  padding: '11px 16px',
  fontSize: 15,
};

import { useState, useCallback } from 'react';
import TerminalBoot from '../components/TerminalBoot';
import { api, setTokens, userFromToken } from '../utils/api';
import { generateSigningKey } from '../utils/crypto';

interface Props {
  onLogin: () => void;
}

export default function LoginScreen({ onLogin }: Props) {
  const [phase, setPhase] = useState<'boot' | 'form'>('boot');
  const [mode, setMode] = useState<'login' | 'signup'>('login');
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(false);

  const handleBootComplete = useCallback(() => {
    setPhase('form');
  }, []);

  const handleLogin = async () => {
    if (!email.trim() || !password.trim()) { setError('Email and password required.'); return; }
    setLoading(true); setError('');
    try {
      const r = await api<{ access_token: string; refresh_token: string }>('/api/auth/login', {
        method: 'POST',
        body: JSON.stringify({ email: email.trim(), password: password.trim() }),
      });
      setTokens(r.access_token, r.refresh_token);
      onLogin();
    } catch (e: any) {
      setError(typeof e === 'string' ? e : e.message || 'Login failed');
    } finally { setLoading(false); }
  };

  const handleSignup = async () => {
    if (!email.trim() || !password.trim()) { setError('Email and password required.'); return; }
    if (password.length < 8) { setError('Password must be at least 8 characters.'); return; }
    setLoading(true); setError('');
    try {
      const { publicKeyHex } = await generateSigningKey(password);
      const username = email.split('@')[0].toLowerCase().replace(/[^a-z0-9_-]/g, '') || 'user';
      const r = await api<{ access_token: string; refresh_token: string }>('/api/auth/signup', {
        method: 'POST',
        body: JSON.stringify({
          username: username + Math.floor(Math.random() * 1000),
          email: email.trim(),
          password: password.trim(),
          public_key: publicKeyHex,
        }),
      });
      setTokens(r.access_token, r.refresh_token);
      onLogin();
    } catch (e: any) {
      setError(typeof e === 'string' ? e : e.message || 'Signup failed');
    } finally { setLoading(false); }
  };

  if (phase === 'boot') {
    return <TerminalBoot onComplete={handleBootComplete} />;
  }

  return (
    <div className="terminal-boot">
      <div style={{ marginBottom: 24, fontSize: 28, fontFamily: 'var(--font-retro)', color: 'var(--accent)', letterSpacing: 2 }}>
        BYTESCAPE
      </div>
      <div className="login-form">
        <div style={{ fontSize: 14, color: 'var(--text-muted)', marginBottom: 8, fontFamily: 'var(--font-mono)' }}>
          {mode === 'login' ? 'SIGN IN' : 'CREATE ACCOUNT'}
        </div>
        <input
          className="input-field"
          type="email"
          placeholder="Email"
          value={email}
          onChange={e => setEmail(e.target.value)}
          onKeyDown={e => e.key === 'Enter' && (mode === 'login' ? handleLogin() : handleSignup())}
        />
        <input
          className="input-field"
          type="password"
          placeholder={mode === 'login' ? 'Password' : 'Password (min 8 chars)'}
          value={password}
          onChange={e => setPassword(e.target.value)}
          onKeyDown={e => e.key === 'Enter' && (mode === 'login' ? handleLogin() : handleSignup())}
        />
        {error && <div className="error-text">{'>'} {error}</div>}
        <button
          className="btn btn-block"
          onClick={mode === 'login' ? handleLogin : handleSignup}
          disabled={loading}
          style={{ marginTop: 8 }}
        >
          {loading ? '> PROCESSING...' : mode === 'login' ? '> SIGN IN' : '> CREATE ACCOUNT'}
        </button>
        <button className="btn-link" onClick={() => { setMode(mode === 'login' ? 'signup' : 'login'); setError(''); }}>
          {mode === 'login' ? 'No account? Create one' : 'Already have an account? Sign in'}
        </button>
      </div>
    </div>
  );
}

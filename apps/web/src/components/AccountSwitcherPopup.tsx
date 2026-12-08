import { useEffect, useRef, useState } from 'react';
import type { SavedAccount, AddAccountMessage } from '../utils/api';
import {
  getSavedAccounts,
  saveSavedAccounts,
  logoutRemote,
  switchToAccount,
  activateNewAccount,
  authApi,
  oauthApi,
  apiErrorDisplay,
  userFromToken,
} from '../utils/api';

interface Props {
  onClose: () => void;
}

function toastError(message: string): void {
  window.dispatchEvent(new CustomEvent('bytescape:toast', { detail: { message, type: 'error' } }));
}

function isAddAccountMessage(v: unknown): v is AddAccountMessage {
  if (typeof v !== 'object' || v === null) return false;
  const m = v as Record<string, unknown>;
  return m.type === 'bytescape:addAccount' && (m.result === 'complete' || m.result === 'error');
}

/**
 * Bottom-right account switcher popup (OQ-3). Lists this device's saved
 * sessions; Switch runs the shared switchToAccount sequence, Remove revokes
 * remotely first (per-device sessions — design.md decision 8). Add account
 * opens a compact inline view (task 6.2): native email+password completes
 * inline; Bluesky/Mastodon OAuth runs in a child window that signals back via
 * origin+source-restricted postMessage, then activateNewAccount lands the new
 * session atomically — no full-page navigation away from the app shell.
 */
export default function AccountSwitcherPopup({ onClose }: Props) {
  const [accounts, setAccounts] = useState<SavedAccount[]>(() => getSavedAccounts());
  const [busyUser, setBusyUser] = useState<string | null>(null);
  const [view, setView] = useState<'list' | 'add'>('list');
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [mastoInstance, setMastoInstance] = useState('');
  const [formError, setFormError] = useState('');
  const [busy, setBusy] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const childRef = useRef<Window | null>(null);
  const current = userFromToken()?.username ?? null;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') onClose(); };
    const onDown = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) onClose();
    };
    document.addEventListener('keydown', onKey);
    // Arm outside-click on the next tick so the opening click cannot close it.
    const timer = window.setTimeout(() => document.addEventListener('mousedown', onDown), 0);
    return () => {
      document.removeEventListener('keydown', onKey);
      document.removeEventListener('mousedown', onDown);
      window.clearTimeout(timer);
    };
  }, [onClose]);

  // Child-window OAuth result (task 6.2b): origin AND source restricted — only
  // this origin and the exact window we opened may complete or fail the attempt.
  useEffect(() => {
    const onMessage = (e: MessageEvent) => {
      const child = childRef.current;
      if (!child || e.origin !== window.location.origin || e.source !== child) return;
      if (!isAddAccountMessage(e.data)) return;
      const msg = e.data;
      if (msg.result === 'complete' && typeof msg.access_token === 'string' && typeof msg.refresh_token === 'string') {
        // Scenario (c): the identity is already linked to THIS account — the
        // server's returning branch re-issued this session's own tokens. There
        // is nothing to switch to: say so and leave the active account alone
        // (activating would re-run login/onboarding for zero change).
        if (msg.returning === 'true' && msg.username && msg.username === userFromToken()?.username) {
          childRef.current = null;
          setBusy(false);
          window.dispatchEvent(new CustomEvent('bytescape:toast', {
            detail: { message: `Already signed in as @${msg.username}`, type: 'success' },
          }));
          return;
        }
        // Requirement c: everything up to setTokens is synchronous — no await
        // can interleave the key landing with the activation below.
        if (typeof msg.enc_privkey === 'string') {
          localStorage.setItem('bytescape_enc_privkey', msg.enc_privkey);
        }
        if (msg.returning !== 'true') {
          // Freshly added OAuth account: drop account-scoped state so the
          // Import onboarding runs and interests aren't inherited — mirrors
          // LoginFlow's fresh-account branch (oauth_signup is always fresh).
          localStorage.setItem('onboarding_complete', 'false');
          localStorage.removeItem('bytescape_interests');
          localStorage.removeItem('bytescape_interests_configured');
          sessionStorage.removeItem('onboarding_route_done');
        }
        childRef.current = null;
        activateNewAccount(msg.access_token, msg.refresh_token).catch((err: unknown) => {
          toastError(err instanceof Error ? err.message : 'Could not activate the new account.');
        });
      } else if (msg.result === 'error') {
        childRef.current = null;
        toastError(msg.message || 'OAuth sign-in failed.');
      }
    };
    window.addEventListener('message', onMessage);
    return () => window.removeEventListener('message', onMessage);
  }, []);

  const runSwitch = (entry: SavedAccount): void => {
    setBusyUser(entry.username);
    // On success the page reloads, so this promise effectively never settles.
    switchToAccount(entry).catch((err: unknown) => {
      // A 401 during refresh prunes the dead entry — resync from storage.
      setAccounts(getSavedAccounts());
      setBusyUser(null);
      toastError(err instanceof Error ? err.message : 'Switch failed.');
    });
  };

  const remove = (entry: SavedAccount): void => {
    setBusyUser(entry.username);
    // logoutRemote counts ok AND 401 (family already gone) as success;
    // only a confirmed revoke deletes the local entry.
    logoutRemote(entry.refresh_token).then((ok) => {
      if (ok) {
        const next = getSavedAccounts().filter((e) => e.username !== entry.username);
        saveSavedAccounts(next);
        setAccounts(next);
      } else {
        toastError('Could not revoke that session remotely — entry kept.');
      }
      setBusyUser(null);
    });
  };

  const submitNative = (e: React.FormEvent): void => {
    e.preventDefault();
    setFormError('');
    setBusy(true);
    // Anonymous login: never presents, refreshes, or latches the active session.
    authApi.loginAnon(email.trim(), password).then((res) => {
      // On success the page reloads into the new account.
      return activateNewAccount(res.access_token, res.refresh_token);
    }).catch((err: unknown) => {
      setFormError(apiErrorDisplay(err));
      setBusy(false);
    });
  };

  const openOAuth = async (kind: 'bluesky' | 'mastodon'): Promise<void> => {
    // window.open MUST run synchronously inside the click handler (requirement
    // d) — before any await — or popup blockers swallow it.
    const child = window.open('about:blank', 'bytescape_add_account', 'popup,width=520,height=640');
    if (!child) {
      toastError('Pop-up blocked — allow pop-ups for this site.');
      return;
    }
    childRef.current = child;
    setFormError('');
    setBusy(true);
    try {
      const url = kind === 'bluesky'
        ? (await oauthApi.blueskyAuthorizeAddAccount()).url
        : (await oauthApi.mastodonStart(mastoInstance.trim(), undefined, undefined, true)).url;
      child.location.href = url;
    } catch (err) {
      childRef.current = null;
      setBusy(false);
      toastError(apiErrorDisplay(err));
      try { child.close(); } catch { /* already gone */ }
    }
  };

  return (
    <div className="account-switcher-popup" ref={ref} role="dialog" aria-label="Switch account">
      <div className="account-switcher-head">
        <span>{view === 'add' ? 'Add account' : 'Switch account'}</span>
        <button className="account-switcher-x" onClick={onClose} aria-label="Close">×</button>
      </div>
      {view === 'add' ? (
        <form className="account-switcher-form" onSubmit={submitNative}>
          {formError && <div className="error-text" style={{ marginTop: 0 }}>{formError}</div>}
          <input
            className="input-field"
            type="email"
            placeholder="email"
            aria-label="Email"
            autoComplete="email"
            value={email}
            onChange={(e) => setEmail(e.target.value)}
            required
          />
          <input
            className="input-field"
            type="password"
            placeholder="password"
            aria-label="Password"
            autoComplete="current-password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            required
          />
          <button className="account-switcher-add" type="submit" disabled={busy}>
            {busy ? 'Connecting…' : 'Sign in'}
          </button>
          <div className="account-switcher-oauth">
            <button className="account-switcher-oauth-btn" type="button" disabled={busy} onClick={() => openOAuth('bluesky')}>
              Bluesky
            </button>
          </div>
          <input
            className="input-field"
            type="text"
            placeholder="mastodon.social"
            aria-label="Mastodon instance"
            value={mastoInstance}
            onChange={(e) => setMastoInstance(e.target.value)}
          />
          <button
            className="account-switcher-oauth-btn"
            type="button"
            disabled={busy || !mastoInstance.trim()}
            onClick={() => openOAuth('mastodon')}
          >
            Connect Mastodon
          </button>
          <button className="account-switcher-back" type="button" onClick={() => { setView('list'); setFormError(''); }}>
            ← Back
          </button>
        </form>
      ) : (
        <>
          <ul className="account-switcher-list">
            {accounts.map((entry) => (
              <li
                key={entry.username}
                className={`account-switcher-row${entry.username === current ? ' current' : ''}`}
              >
                <span className="account-switcher-user">@{entry.username}</span>
                <span className="account-switcher-actions">
                  <button
                    disabled={busyUser !== null || entry.username === current}
                    onClick={() => runSwitch(entry)}
                  >
                    {entry.username === current ? 'Active' : 'Switch'}
                  </button>
                  <button
                    disabled={busyUser !== null}
                    onClick={() => remove(entry)}
                    aria-label={`Remove ${entry.username}`}
                  >
                    ✕
                  </button>
                </span>
              </li>
            ))}
          </ul>
          <button
            className="account-switcher-add"
            aria-label="Add account"
            onClick={() => { setFormError(''); setView('add'); }}
          >
            + Add account
          </button>
        </>
      )}
    </div>
  );
}

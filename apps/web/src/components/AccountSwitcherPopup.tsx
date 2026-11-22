import { useEffect, useRef, useState } from 'react';
import type { SavedAccount } from '../utils/api';
import { getSavedAccounts, saveSavedAccounts, logoutRemote, switchToAccount, clearSessionState, userFromToken } from '../utils/api';

interface Props {
  onClose: () => void;
}

function toastError(message: string): void {
  window.dispatchEvent(new CustomEvent('bytescape:toast', { detail: { message, type: 'error' } }));
}

/**
 * Bottom-right account switcher popup (OQ-3). Lists this device's saved
 * sessions; Switch runs the shared switchToAccount sequence, Remove revokes
 * remotely first (per-device sessions — design.md decision 8), Add account
 * clears session-scoped keys only and reloads into the login flow.
 */
export default function AccountSwitcherPopup({ onClose }: Props) {
  const [accounts, setAccounts] = useState<SavedAccount[]>(() => getSavedAccounts());
  const [busyUser, setBusyUser] = useState<string | null>(null);
  const ref = useRef<HTMLDivElement>(null);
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

  const addAccount = (): void => {
    // Keep the saved list (device-level); clear only session-scoped keys so
    // no token, invite or OAuth marker survives into the new login. The
    // current entry is NOT revoked — returning to it is one click here.
    clearSessionState();
    window.location.reload();
  };

  return (
    <div className="account-switcher-popup" ref={ref} role="dialog" aria-label="Switch account">
      <div className="account-switcher-head">
        <span>Switch account</span>
        <button className="account-switcher-x" onClick={onClose} aria-label="Close">×</button>
      </div>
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
      <button className="account-switcher-add" disabled={busyUser !== null} onClick={addAccount}>
        + Add account
      </button>
    </div>
  );
}
